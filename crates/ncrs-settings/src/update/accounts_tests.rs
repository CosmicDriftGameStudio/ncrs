//! The mailbox dialog: the check, the sign-in and the keychain, with a keychain
//! in memory and no network. The answers of the check and of the browser are
//! handed to `update` as the tasks would deliver them.

use std::path::Path;
use std::sync::Arc;

use ncrs_ai::Secret;
use ncrs_config::config::{self, MailKind};
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::keymap::Keymap;
use ncrs_i18n::Language;
use ncrs_mail::{FolderName, InMemoryMailSecrets, MailError, MailSecrets, SecretKind};

use super::update;
use crate::accounts::{error_text, AccountField, AccountsMessage, OutlookTokens, Phase};
use crate::ctx::{Ctx, Services};
use crate::message::{Message, SettingChange, SettingsMessage};
use crate::settings::SettingsState;
use crate::state::Settings;

const ADDRESS: &str = "me@example.com";

fn services() -> Services {
    Services {
        fetch_extension: |_| panic!("no download in this test"),
        install_theme: |_, _| panic!("no download in this test"),
        download_ocr_models: |_, _| panic!("no download in this test"),
        download_ai_model: |_| panic!("no download in this test"),
        check_ai_server: |_| panic!("no request in this test"),
        store_ai_key: |_, _, _| panic!("no keychain in this test"),
        check_mail: |_| Ok(Vec::new()),
        sign_in_outlook: |_| Err(MailError::NotConfigured),
        open_link: |_| Ok(()),
    }
}

struct World {
    _folder: tempfile::TempDir,
    keymap: Arc<Keymap>,
    tags: FileListTags,
    config_path: std::path::PathBuf,
    secrets: Arc<InMemoryMailSecrets>,
    settings: Settings,
}

impl World {
    fn saved(source: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let config_path = folder.path().join("config.toml");
        std::fs::write(&config_path, source).unwrap();
        let file = config::load(&config_path).unwrap();
        Self {
            _folder: folder,
            keymap: Arc::default(),
            tags: FileListTags::default(),
            config_path,
            secrets: Arc::new(InMemoryMailSecrets::new()),
            settings: Settings {
                page: Some(SettingsState::new(false, Ok(Box::new(file)), false)),
                ..Settings::default()
            },
        }
    }

    fn send(&mut self, message: AccountsMessage) {
        self.send_settings(SettingsMessage::Accounts(message));
    }

    fn send_settings(&mut self, change: SettingsMessage) {
        let secrets: Arc<dyn MailSecrets> = Arc::clone(&self.secrets) as Arc<dyn MailSecrets>;
        let ctx = Ctx {
            lang: Language::English,
            keymap: &self.keymap,
            config_path: Some(&self.config_path),
            home: Path::new("/home"),
            sandbox_active: false,
            blocking_overlay_open: false,
            dialog_open: false,
            ocr_models_dir: None,
            ai_models_dir: None,
            file_list_tags: &self.tags,
            hermes_on: true,
            usage_log: None,
            git_shortcuts: Vec::new(),
            mail_secrets: secrets,
            services: services(),
        };
        let message = Message::Settings(change);
        let _outcome = update(&mut self.settings, message, &ctx);
    }

    fn type_into(&mut self, field: AccountField, text: &str) {
        self.send(AccountsMessage::Typed(field, text.to_owned()));
    }

    fn card(&self) -> &crate::accounts::AccountCard {
        self.settings
            .page
            .as_ref()
            .and_then(|state| state.account.as_ref())
            .unwrap()
    }

    fn folders() -> Vec<FolderName> {
        vec![FolderName::from_raw("INBOX"), FolderName::from_raw("Sent")]
    }

    /// A Gmail card with address and password typed and the check passed.
    fn checked_gmail(&mut self) {
        self.send(AccountsMessage::Add(MailKind::Gmail));
        self.type_into(AccountField::Address, ADDRESS);
        self.type_into(AccountField::Password, "abcd efgh ijkl mnop");
        self.send(AccountsMessage::Check);
        assert_eq!(self.card().phase, Phase::Checking);
        let generation = self.card().generation;
        self.send(AccountsMessage::Checked {
            generation,
            result: Ok(Self::folders()),
        });
    }
}

#[tokio::test]
async fn a_passed_check_lists_the_folders_and_save_keeps_the_password_in_the_keychain() {
    let mut world = World::saved("");
    world.checked_gmail();
    assert_eq!(world.card().phase, Phase::Idle);
    assert_eq!(world.card().folders.as_ref().map(Vec::len), Some(2));
    assert!(world.card().can_save());
    world.send(AccountsMessage::Save);
    let kept = world
        .secrets
        .get(ADDRESS, SecretKind::AppPassword)
        .unwrap()
        .expect("the password is in the keychain");
    assert_eq!(kept.as_str(), "abcd efgh ijkl mnop");
}

#[tokio::test]
async fn an_unticked_folder_is_left_out_of_the_account() {
    let mut world = World::saved("");
    world.checked_gmail();
    world.send(AccountsMessage::ToggleFolder(1));
    let account = world.card().account(ADDRESS).unwrap();
    assert_eq!(account.folders, vec!["INBOX".to_owned()]);
}

#[tokio::test]
async fn nothing_is_saved_before_the_connection_was_checked() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Gmail));
    world.type_into(AccountField::Address, ADDRESS);
    world.type_into(AccountField::Password, "secret");
    assert!(!world.card().can_save());
    world.send(AccountsMessage::Save);
    assert!(world
        .secrets
        .get(ADDRESS, SecretKind::AppPassword)
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn a_rejected_password_is_worded_with_the_server() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Gmail));
    world.type_into(AccountField::Address, ADDRESS);
    world.type_into(AccountField::Password, "wrong");
    world.send(AccountsMessage::Check);
    let generation = world.card().generation;
    world.send(AccountsMessage::Checked {
        generation,
        result: Err(MailError::PasswordRejected),
    });
    let error = world.card().error.clone().expect("the failure is shown");
    let words = error_text(&error, "imap.gmail.com", Language::English);
    assert!(words.contains("imap.gmail.com"), "{words}");
    assert!(!world.card().can_save());
}

#[tokio::test]
async fn outlook_without_a_client_id_says_it_is_not_enabled() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Outlook));
    world.type_into(AccountField::Address, ADDRESS);
    world.send(AccountsMessage::SignIn);
    assert_eq!(world.card().phase, Phase::SigningIn);
    let generation = world.card().generation;
    world.send(AccountsMessage::SignedIn {
        generation,
        result: Err(MailError::NotConfigured),
    });
    let error = world.card().error.clone().expect("the failure is shown");
    assert_eq!(world.card().phase, Phase::Idle);
    assert!(error_text(&error, "", Language::English).contains("not enabled"));
}

#[tokio::test]
async fn cancelling_the_wait_ends_it_and_drops_a_late_answer() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Outlook));
    world.type_into(AccountField::Address, ADDRESS);
    world.send(AccountsMessage::SignIn);
    let generation = world.card().generation;
    world.send(AccountsMessage::CancelWait);
    assert_eq!(world.card().phase, Phase::Idle);
    world.send(AccountsMessage::SignedIn {
        generation,
        result: Ok(OutlookTokens {
            access: Secret::new("access".to_owned()),
            refresh: Secret::new("refresh".to_owned()),
        }),
    });
    assert!(world.card().refresh_token.is_none());
}

#[tokio::test]
async fn removing_a_mailbox_deletes_its_secrets_after_the_file_is_written() {
    let mut world = World::saved(&format!(
        "[[mail.account]]\nid = \"{ADDRESS}\"\naddress = \"{ADDRESS}\"\nkind = \"gmail\"\n"
    ));
    world
        .secrets
        .set(ADDRESS, SecretKind::AppPassword, "pw")
        .unwrap();
    world.send(AccountsMessage::AskRemove(ADDRESS.to_owned()));
    assert!(world.settings.page.as_ref().unwrap().dialog_is_open());
    world.send(AccountsMessage::ConfirmRemove);
    assert!(
        world
            .secrets
            .get(ADDRESS, SecretKind::AppPassword)
            .unwrap()
            .is_some(),
        "the secret stays until the file is written"
    );
    let change = SettingChange::MailAccounts(Vec::new());
    let result = crate::write::write_setting_change(&world.config_path, change.clone());
    world.send_settings(SettingsMessage::Written { change, result });
    assert!(world
        .secrets
        .get(ADDRESS, SecretKind::AppPassword)
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn closing_the_dialog_with_a_wait_running_cancels_it() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Outlook));
    world.type_into(AccountField::Address, ADDRESS);
    world.send(AccountsMessage::SignIn);
    world.send(AccountsMessage::Close);
    assert!(world.settings.page.as_ref().unwrap().account.is_none());
}
