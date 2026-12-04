use ncrs_config::config::{MailKind, MailSince};
use ncrs_i18n::Language;
use ncrs_mail::{Detail, FolderName, MailError};

use super::*;

fn all_errors() -> Vec<MailError> {
    vec![
        MailError::PasswordRejected(Detail::default()),
        MailError::Unreachable(Detail::default()),
        MailError::LoginCancelled,
        MailError::AccessDenied,
        MailError::TimedOut,
        MailError::LoginExpired,
        MailError::NotConfigured,
        MailError::Protocol("odd".to_owned()),
        MailError::Keychain("locked".to_owned()),
        MailError::Index("full".to_owned()),
    ]
}

#[test]
fn every_failure_has_words_in_both_languages() {
    for language in [Language::English, Language::German] {
        for error in all_errors() {
            assert!(!error_text(&error, "imap.example.com", language).is_empty());
        }
    }
}

#[test]
fn a_secret_never_shows_in_the_debug_output_of_the_card() {
    let mut card = AccountCard::new(MailKind::Gmail);
    card.set_field(AccountField::Password, "hunter2-hunter2".to_owned());
    card.refresh_token = Some(Secret::new("refresh-hunter2".to_owned()));
    assert!(!format!("{card:?}").contains("hunter2"));
}

#[test]
fn an_imap_account_needs_server_and_a_numeric_port() {
    let mut card = AccountCard::new(MailKind::Imap);
    card.set_field(AccountField::Address, "a@firm.example".to_owned());
    assert!(card.account("a").is_none());
    card.set_field(AccountField::Host, "mail.firm.example".to_owned());
    assert_eq!(card.account("a").unwrap().imap.port, 993);
    card.set_field(AccountField::Port, "imaps".to_owned());
    assert!(card.account("a").is_none());
}

#[test]
fn every_folder_ticked_means_all_folders_in_the_config() {
    let mut card = AccountCard::new(MailKind::Gmail);
    card.set_field(AccountField::Address, "a@gmail.com".to_owned());
    card.list_folders(vec![
        FolderName::from_raw("INBOX"),
        FolderName::from_raw("Sent"),
    ]);
    assert!(card.account("a").unwrap().folders.is_empty());
}

#[test]
fn a_period_the_file_sets_by_hand_is_kept() {
    let mut card = AccountCard::new(MailKind::Gmail);
    card.since = MailSince::Months(18);
    card.set_field(AccountField::Address, "a@gmail.com".to_owned());
    assert_eq!(card.account("a").unwrap().since, MailSince::Months(18));
}

#[test]
fn a_keychain_refusal_without_detail_has_no_dangling_colon() {
    for language in [Language::English, Language::German] {
        let words = error_text(&MailError::Keychain(String::new()), "host", language);
        assert!(!words.trim_end().ends_with(':'), "{words}");
    }
}
