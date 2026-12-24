//! The mailbox dialog: the check, the sign-in and the keychain, with a keychain
//! in memory and no network. The answers of the check and of the browser are
//! handed to `update` as the tasks would deliver them.

use std::path::Path;
use std::sync::Arc;

use ncrs_ai::Secret;
use ncrs_config::config::{self, MailKind, MailProvider, MailSecurity};
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::keymap::Keymap;
use ncrs_i18n::Language;
use ncrs_mail::{Detail, FolderName, InMemoryMailSecrets, MailError, MailSecrets, SecretKind};

use super::accounts::{with_account_changed, with_pause_toggled};
use super::update;
use crate::accounts::view::{
    remove_note_text, remove_question_text, signed_in_address, signed_in_text,
};
use crate::accounts::{
    error_text, saved_accounts, AccountField, AccountsMessage, OutlookTokens, Phase,
};
use crate::ctx::{Ctx, Services};
use crate::facts::{MailAccountFacts, MailFacts};
use crate::message::{Message, SettingChange, SettingsMessage};
use crate::question::Asking;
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
            window_width: 1200.0,
            nav_width: None,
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
        result: Err(MailError::PasswordRejected(Detail::default())),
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
            address: None,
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
    world.send_settings(SettingsMessage::Answer(true));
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

const GMAIL_ACCOUNT: &str =
    "[[mail.account]]\nid = \"me@example.com\"\naddress = \"me@example.com\"\nkind = \"gmail\"\n";

#[tokio::test]
async fn a_new_imap_account_carries_an_outgoing_server() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Imap));
    world.type_into(AccountField::Address, ADDRESS);
    world.type_into(AccountField::Host, "mail.firm.example");
    let smtp = world
        .card()
        .account(ADDRESS)
        .unwrap()
        .smtp
        .expect("an IMAP account needs an outgoing server to send");
    assert_eq!((smtp.host.as_str(), smtp.port), ("mail.firm.example", 465));

    world.type_into(AccountField::SmtpHost, "smtp.firm.example");
    world.type_into(AccountField::SmtpPort, "587");
    world.send(AccountsMessage::SmtpSecurity(MailSecurity::StartTls));
    let changed = world.card().account(ADDRESS).unwrap().smtp.unwrap();
    assert_eq!(
        (changed.host.as_str(), changed.port, changed.security),
        ("smtp.firm.example", 587, MailSecurity::StartTls)
    );
}

#[tokio::test]
async fn a_new_gmail_account_carries_the_gmail_outgoing_server() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Gmail));
    world.type_into(AccountField::Address, ADDRESS);
    let smtp = world.card().account(ADDRESS).unwrap().smtp.unwrap();
    assert_eq!((smtp.host.as_str(), smtp.port), ("smtp.gmail.com", 465));
}

#[tokio::test]
async fn pausing_an_account_sets_its_flag_in_the_file() {
    let world = World::saved(GMAIL_ACCOUNT);
    let state = world.settings.page.as_ref().unwrap();
    let paused = with_pause_toggled(saved_accounts(state), ADDRESS).unwrap();
    assert!(paused[0].paused);
    let written =
        crate::write::write_setting_change(&world.config_path, SettingChange::MailAccounts(paused))
            .unwrap();
    assert!(written.mail_accounts[0].paused);
    let resumed = with_pause_toggled(written.mail_accounts.clone(), ADDRESS).unwrap();
    assert!(!resumed[0].paused);
    assert!(with_pause_toggled(resumed, "nobody").is_none());
}

#[tokio::test]
async fn the_period_the_folders_and_the_attachments_are_set_from_the_row() {
    let world = World::saved(GMAIL_ACCOUNT);
    let state = world.settings.page.as_ref().unwrap();
    let changed = with_account_changed(saved_accounts(state), ADDRESS, |account| {
        account.since = config::MailSince::Months(6);
        account.folders = vec!["INBOX".to_owned()];
        account.skip_attachments = true;
        account.learn = false;
    })
    .unwrap();
    let written = crate::write::write_setting_change(
        &world.config_path,
        SettingChange::MailAccounts(changed),
    )
    .unwrap();
    let account = &written.mail_accounts[0];
    assert_eq!(account.since, config::MailSince::Months(6));
    assert_eq!(account.folders, vec!["INBOX".to_owned()]);
    assert!(account.skip_attachments);
    assert!(!account.learn);
    assert!(with_account_changed(written.mail_accounts, "nobody", |_| {}).is_none());
}

#[tokio::test]
async fn typing_into_the_repair_row_keeps_the_account_in_its_details() {
    let mut world = World::saved(GMAIL_ACCOUNT);
    world.send(AccountsMessage::RepairTyped(
        ADDRESS.to_owned(),
        "new-app-password".to_owned(),
    ));
    let card = world.card();
    assert!(card.inline);
    assert!(card.password_typed());
    assert_eq!(
        card.editing.as_ref().map(|saved| saved.id.as_str()),
        Some(ADDRESS)
    );
    assert!(!world.settings.page.as_ref().unwrap().dialog_is_open());
}

#[tokio::test]
async fn the_remove_question_carries_the_counts() {
    let mut world = World::saved(GMAIL_ACCOUNT);
    world.send(AccountsMessage::AskRemove(ADDRESS.to_owned()));
    let question = &world.settings.page.as_ref().unwrap().question;
    assert_eq!(
        question.as_ref().map(|open| &open.asking),
        Some(&Asking::RemoveAccount(ADDRESS.to_owned()))
    );
    let facts = MailFacts {
        accounts: vec![MailAccountFacts {
            id: ADDRESS.to_owned(),
            rules: 7,
            filed_files: 12,
            mails: 640,
            bytes: 300_000_000,
            ..MailAccountFacts::default()
        }],
    };
    let words = format!(
        "{} {}",
        remove_question_text("Work", facts.of(ADDRESS), Language::English),
        remove_note_text(MailKind::Imap, facts.of(ADDRESS), Language::English).unwrap_or_default()
    );
    for count in ["7", "12", "640"] {
        assert!(words.contains(count), "{count} missing in: {words}");
    }
    assert!(words.contains("app password"), "{words}");
    let outlook = remove_note_text(MailKind::Outlook, facts.of(ADDRESS), Language::English);
    assert!(outlook.unwrap_or_default().contains("sign-in"));
    let short = remove_question_text("Work", None, Language::English);
    assert!(!short.contains("640"));
}

#[tokio::test]
async fn connecting_a_new_account_offers_to_set_it_up_and_enter_opens_it() {
    let mut world = World::saved("");
    world.checked_gmail();
    let account = world.card().account(ADDRESS).unwrap();
    world.send(AccountsMessage::Save);
    assert!(
        !world.card().connected,
        "nothing is connected before the write"
    );
    let change = SettingChange::MailAccounts(vec![account]);
    let result = crate::write::write_setting_change(&world.config_path, change.clone());
    world.send_settings(SettingsMessage::Written { change, result });
    assert!(world.card().connected);
    world.send(AccountsMessage::OpenAccount(ADDRESS.to_owned()));
    let page = world.settings.page.as_ref().unwrap();
    assert!(page.account.is_none());
    assert_eq!(page.selected_account.as_deref(), Some(ADDRESS));
}

#[tokio::test]
async fn the_add_button_opens_its_menu_and_choosing_a_kind_closes_it() {
    let mut world = World::saved("");
    world.send(AccountsMessage::ToggleAddMenu);
    assert!(world.settings.page.as_ref().unwrap().add_menu_open);
    world.send(AccountsMessage::Add(MailKind::Gmail));
    let page = world.settings.page.as_ref().unwrap();
    assert!(!page.add_menu_open);
    assert!(page.account.is_some());
}

#[tokio::test]
async fn the_address_microsoft_named_is_kept_for_the_dialog() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Outlook));
    world.type_into(AccountField::Address, ADDRESS);
    world.send(AccountsMessage::SignIn);
    let generation = world.card().generation;
    world.send(AccountsMessage::SignedIn {
        generation,
        result: Ok(OutlookTokens {
            access: Secret::new("access".to_owned()),
            refresh: Secret::new("refresh".to_owned()),
            address: Some("real@outlook.test".to_owned()),
        }),
    });
    assert_eq!(
        world.card().signed_in_address.as_deref(),
        Some("real@outlook.test")
    );
    assert_eq!(
        signed_in_text(
            signed_in_address(world.card()).unwrap(),
            12,
            Language::English
        ),
        "Signed in as real@outlook.test \u{b7} 12 folders"
    );
}

#[tokio::test]
async fn without_a_claim_the_dialog_shows_the_typed_address() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Outlook));
    world.type_into(AccountField::Address, ADDRESS);
    world.send(AccountsMessage::SignIn);
    let generation = world.card().generation;
    world.send(AccountsMessage::SignedIn {
        generation,
        result: Ok(OutlookTokens {
            access: Secret::new("access".to_owned()),
            refresh: Secret::new("refresh".to_owned()),
            address: None,
        }),
    });
    let address = signed_in_address(world.card()).unwrap();
    let line = signed_in_text(address, 3, Language::English);
    assert!(line.contains(ADDRESS), "{line}");
}

#[tokio::test]
async fn signing_in_again_to_a_saved_account_keeps_the_sign_in_without_save() {
    let mut world = World::saved(&format!(
        "[[mail.account]]\nid = \"{ADDRESS}\"\naddress = \"{ADDRESS}\"\nkind = \"outlook\"\n"
    ));
    world.send(AccountsMessage::Edit(ADDRESS.to_owned()));
    world.send(AccountsMessage::SignIn);
    let generation = world.card().generation;
    world.send(AccountsMessage::SignedIn {
        generation,
        result: Ok(OutlookTokens {
            access: Secret::new("access".to_owned()),
            refresh: Secret::new("refresh".to_owned()),
            address: None,
        }),
    });
    assert_eq!(world.card().phase, Phase::Checking);
    let check_generation = world.card().generation;
    world.send(AccountsMessage::Checked {
        generation: check_generation,
        result: Ok(World::folders()),
    });
    let kept = world
        .secrets
        .get(ADDRESS, SecretKind::RefreshToken)
        .unwrap();
    assert_eq!(kept.as_deref().map(String::as_str), Some("refresh"));
    assert_eq!(world.card().announce.as_deref(), Some(ADDRESS));
}

#[tokio::test]
async fn a_known_address_fills_in_the_provider_and_an_unknown_one_opens_the_servers() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Imap));
    world.type_into(AccountField::Address, "anna@gmx.de");
    assert_eq!(world.card().provider, Some(MailProvider::Gmx));
    assert_eq!(world.card().host, "imap.gmx.net");
    assert_eq!(world.card().smtp_host, "mail.gmx.net");
    assert!(!world.card().servers_open);
    world.type_into(AccountField::Address, "anna@firma.example");
    assert_eq!(world.card().provider, None);
    assert!(world.card().host.is_empty());
    assert!(world.card().servers_open);
}

#[tokio::test]
async fn a_typed_server_stops_the_address_from_choosing_the_provider() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Imap));
    world.type_into(AccountField::Address, "anna@firma.example");
    world.type_into(AccountField::Host, "mail.firma.example");
    world.type_into(AccountField::Address, "anna@gmx.de");
    assert_eq!(world.card().provider, None);
    assert_eq!(world.card().host, "mail.firma.example");
}

#[tokio::test]
async fn enter_password_again_empties_the_field_and_the_failure() {
    let mut world = World::saved("");
    world.send(AccountsMessage::Add(MailKind::Imap));
    world.type_into(AccountField::Password, "wrong");
    world
        .settings
        .page
        .as_mut()
        .unwrap()
        .account
        .as_mut()
        .unwrap()
        .error = Some(MailError::PasswordRejected(Detail::default()));
    world.send(AccountsMessage::ReenterPassword);
    assert!(world.card().error.is_none());
    assert!(world.card().field(AccountField::Password).is_empty());
}
