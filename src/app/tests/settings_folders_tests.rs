//! Settings › Konten › an account › "Durchsuchbare Ordner": the grid opens by keyboard and by
//! click, a folder is switched by Space and by click, and the account in the config follows.

use crate::app::tests::settings_pages_tests::{app_with_file, settings, settle, written};
use crate::app::*;
use crate::messages::SettingsFeature;
use ncrs_settings::accounts::AccountsMessage;
use ncrs_settings::facts::{MailAccountFacts, MailFolderFact};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::setting_rows::RowKey;

const SOURCE: &str = "\
[[mail.account]]
id = \"privat\"
name = \"Privat\"
address = \"privat@example.test\"
kind = \"imap\"

[mail.account.imap]
host = \"imap.example.test\"
";

const FOLDERS: [&str; 3] = ["INBOX", "Archiv", "Rechnungen"];

fn folder(name: &str, mails: u64) -> MailFolderFact {
    MailFolderFact {
        name: name.to_owned(),
        label: name.to_owned(),
        mails,
    }
}

async fn app_on_the_account(dir: &tempfile::TempDir) -> App {
    let mut app = app_with_file(SettingsFeature::Servers, SOURCE, dir).expect("the app");
    app.mail_accounts = crate::config::from_text(SOURCE).unwrap().mail_accounts;
    let facts = vec![MailAccountFacts {
        id: "privat".to_owned(),
        mails: 6,
        folders_total: 3,
        folders: FOLDERS
            .iter()
            .zip([3, 2, 1])
            .map(|(name, mails)| folder(name, mails))
            .collect(),
        ..MailAccountFacts::default()
    }];
    drop(app.update(settings(SettingsMessage::MailFactsLoaded(facts))));
    settle(
        &mut app,
        settings(SettingsMessage::Accounts(AccountsMessage::Select(
            "privat".to_owned(),
        ))),
    )
    .await;
    app
}

fn folders_of_account(app: &App) -> Vec<String> {
    let state = app.settings.page.as_ref().unwrap();
    ncrs_settings::accounts::saved_accounts(state)[0]
        .folders
        .clone()
}

/// The keys the page draws, as the keyboard walks them.
fn row_keys(app: &App) -> Vec<RowKey<SettingsMessage>> {
    let state = app.settings.page.as_ref().unwrap();
    let view = app.settings_view(state);
    crate::ui::settings::focus_facts(&view).1
}

fn folders_to_leave(app: &App) -> Option<ncrs_settings::settings::FolderLeave> {
    match &app.settings.page.as_ref()?.question.as_ref()?.asking {
        ncrs_settings::question::Asking::LeaveFolders(leave) => Some(leave.clone()),
        _ => None,
    }
}

fn folders_row(app: &App) -> usize {
    row_keys(app)
        .iter()
        .position(|key| {
            matches!(
                key,
                RowKey::Press(SettingsMessage::Accounts(AccountsMessage::ToggleFolders))
            )
        })
        .expect("the folder row has a key")
}

async fn key(app: &mut App, pressed: PageKey) {
    let task = app.settings_focus_key(ncrs_settings::focus::FocusKey::Page(pressed));
    settle_task(app, task).await;
}

async fn settle_task(app: &mut App, task: Task<Message>) {
    use iced_test::futures::futures::StreamExt as _;
    use iced_test::runtime::{task, Action};
    let mut queue = vec![task];
    while let Some(next) = queue.pop() {
        let Some(mut stream) = task::into_stream(next) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let Action::Output(reported) = action {
                if !matches!(reported, Message::NoticeExpired(_)) {
                    queue.push(app.update(reported));
                }
            }
        }
    }
}

#[tokio::test]
async fn enter_on_the_folder_row_opens_the_grid_and_space_switches_a_folder() {
    use ncrs_settings::focus::Focus;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on_the_account(&dir).await;
    let row = folders_row(&app);
    drop(app.update(settings(SettingsMessage::SetFocus(Focus::in_rows(row)))));

    key(&mut app, PageKey::Enter).await;
    assert!(
        app.settings.page.as_ref().unwrap().account_folders_open,
        "Enter opens the grid"
    );
    let keys = row_keys(&app);
    assert!(matches!(keys.get(row), Some(RowKey::Grid { cells, .. }) if cells.len() == 3));

    let right = PageKey::Side {
        right: true,
        coarse: false,
    };
    key(&mut app, right).await;
    key(&mut app, PageKey::Space).await;
    assert_eq!(
        folders_to_leave(&app).map(|leave| leave.mails),
        Some(2),
        "Archiv holds 2 mails of the index"
    );
    assert!(app.page_dialog_is_open());
    assert!(
        folders_of_account(&app).is_empty(),
        "nothing changes before the answer"
    );
    settle(&mut app, settings(SettingsMessage::Answer(true))).await;
    assert_eq!(
        folders_of_account(&app),
        ["INBOX", "Rechnungen"],
        "Archiv is switched off"
    );
    assert!(written(&dir).unwrap().contains("Rechnungen"));
    assert!(
        !written(&dir).unwrap().contains("Archiv"),
        "the config follows"
    );
    assert!(
        app.settings.page.as_ref().unwrap().account_folders_open,
        "the grid stays open"
    );

    key(&mut app, PageKey::Space).await;
    assert!(
        folders_of_account(&app).is_empty(),
        "all three again reads everything"
    );
}

#[tokio::test]
async fn cancelling_the_question_keeps_the_folder_and_the_buttons_set_every_folder_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on_the_account(&dir).await;
    drop(app.update(settings(SettingsMessage::Accounts(
        AccountsMessage::ToggleFolders,
    ))));
    settle(
        &mut app,
        settings(SettingsMessage::Accounts(AccountsMessage::SetFolders(
            "privat".to_owned(),
            vec!["INBOX".to_owned(), "Archiv".to_owned()],
        ))),
    )
    .await;
    assert_eq!(folders_of_account(&app), ["INBOX", "Archiv"]);
    settle(
        &mut app,
        settings(SettingsMessage::Accounts(AccountsMessage::AskFolders(
            "privat".to_owned(),
            vec!["INBOX".to_owned()],
        ))),
    )
    .await;
    assert!(folders_to_leave(&app).is_some());
    settle(&mut app, settings(SettingsMessage::Answer(false))).await;
    assert!(folders_to_leave(&app).is_none());
    assert!(!app.page_dialog_is_open());
    assert_eq!(folders_of_account(&app), ["INBOX", "Archiv"], "cancelled");
    settle(
        &mut app,
        settings(SettingsMessage::Accounts(AccountsMessage::AskFolders(
            "privat".to_owned(),
            Vec::new(),
        ))),
    )
    .await;
    assert!(folders_of_account(&app).is_empty(), "all");
}
