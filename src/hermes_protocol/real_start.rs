//! The real start path of the app, from a config file and a data folder of its
//! own. An in-memory key store stands in for the keychain.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use iced_test::futures::futures::StreamExt as _;
use ncrs_index::{InMemoryKeyStore, KeyStore};

use crate::app::{App, Environment};
use crate::e2e_tests::{Outcome, Session};
use crate::messages::Message;

pub type Store = Arc<dyn KeyStore + Send + Sync>;

fn picker(_start_in: &Path) -> Task<Option<PathBuf>> {
    Task::done(None)
}

pub fn empty_store() -> Store {
    Arc::new(InMemoryKeyStore::empty())
}

/// Like [`boot`], with the saved session the panels start from.
pub fn boot_with(
    data: &Path,
    store: Store,
    saved: crate::session_state::SessionState,
) -> Session<impl iced::Program<State = App, Message = Message> + 'static> {
    let boot_data = data.to_path_buf();
    // iced boots inside its runtime; `Session::boot` does not.
    let boot_runtime = tokio::runtime::Runtime::new().unwrap();
    let trash_folder = data.join("trash");
    std::fs::create_dir_all(&trash_folder).unwrap();
    // A config that says nothing about Hermes is a first start: the setup
    // dialog opens and takes the keys. A case that is not about it starts with
    // Hermes off, unless its config speaks of Hermes or filing itself.
    let config = data.join("config.toml");
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    if !text.contains("hermes") && !text.contains("filing") {
        std::fs::write(&config, format!("{text}\n[hermes]\nenabled = false\n")).unwrap();
    }
    // The gentle default runs in the background class, which macOS starves while
    // the other tests keep every core busy.
    if text.contains("[modules.filing]\n") && !text.contains("load =") {
        let brisk = "[modules.filing]\nload = \"balanced\"\n";
        std::fs::write(&config, text.replacen("[modules.filing]\n", brisk, 1)).unwrap();
    }
    let trash: Arc<dyn crate::fs::Trash> = Arc::new(crate::fs::JournaledTrash::new(
        data.join("journal.toml"),
        crate::fs::FolderBackend(trash_folder),
    ));
    Session::boot(crate::program(
        crate::ui::layout::INITIAL_WINDOW_SIZE,
        move || {
            let _inside = boot_runtime.enter();
            let environment = Environment {
                config_path: Some(boot_data.join("config.toml")),
                index_path: Some(boot_data.join("index.db")),
                state_path: None,
                journal_path: None,
                view_copies_dir: None,
                key_store: Arc::clone(&store),
                passwords: Arc::new(crate::fs::remote::credentials::InMemoryPasswords::default()),
                ssh_known_hosts: None,
                own_known_hosts: None,
                second_instance: false,
            };
            let (app, task) = App::restored(environment, saved.clone());
            (
                app.with_trash(Arc::clone(&trash))
                    .with_folder_picker(picker)
                    .without_delays(),
                task,
            )
        },
    ))
}

pub fn pump_for<P>(session: &mut Session<P>, span: Duration, until: fn(&App) -> bool)
where
    P: iced::Program<State = App, Message = Message> + 'static,
{
    let end = Instant::now() + span;
    while Instant::now() < end && !until(&session.app) {
        let actions = &mut session.actions;
        let got = session.runtime.block_on(async {
            tokio::time::timeout(Duration::from_millis(100), actions.next()).await
        });
        match got {
            Ok(Some(Outcome::Message(message))) => {
                let task = session.send_held(*message);
                session.drive(task);
            }
            Ok(Some(Outcome::Finished)) => session.in_flight -= 1,
            Ok(Some(_) | None) | Err(_) => {}
        }
    }
}
