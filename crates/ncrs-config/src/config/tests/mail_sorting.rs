use super::*;
use ncrs_index::TargetId;
use ncrs_intake::MailSortSource;

fn id(text: &str) -> TargetId {
    TargetId::new(text).unwrap()
}

const ACCOUNT: &str =
    "[[mail.account]]\nid = \"anna\"\naddress = \"anna@gmail.com\"\nkind = \"gmail\"\n\n";

/// A file with the account `anna`, the target `main` and these mail sources.
fn file_with(base: &tempfile::TempDir, mail_sources: &str) -> String {
    format!(
        "{ACCOUNT}[modules.filing]\nenabled = true\n\n\
         [[modules.filing.targets]]\nid = \"main\"\npath = {}\n\n{mail_sources}",
        quoted(&base.path().join("archive")),
    )
}

fn one_source(extra: &str) -> String {
    format!(
        "[[modules.filing.mail_sources]]\naccount = \"anna\"\nfolder = \"INBOX\"\n\
         targets = [\"main\"]\n{extra}"
    )
}

fn mail_sources_of(text: &str) -> Vec<MailSourceSetting> {
    load_filing(text, None).unwrap().filing.mail_sources
}

fn mail_source(account: &str, folder: &str) -> MailSortSource {
    MailSortSource {
        account: account.to_owned(),
        folder: folder.to_owned(),
        include: "*.pdf".to_owned(),
        exclude: String::new(),
        targets: vec![id("main")],
        watch: true,
    }
}

#[test]
fn a_mail_source_is_read_with_every_value() {
    let base = tempfile::tempdir().unwrap();
    let text = file_with(
        &base,
        &one_source("include = \"*.pdf;*.png\"\nexclude = \"logo*\"\nwhen = \"watch\"\n"),
    );

    let sources = mail_sources_of(&text);

    assert_eq!(
        sources,
        [MailSourceSetting {
            source: MailSortSource {
                account: "anna".to_owned(),
                folder: "INBOX".to_owned(),
                include: "*.pdf;*.png".to_owned(),
                exclude: "logo*".to_owned(),
                targets: vec![id("main")],
                watch: true,
            },
            paused: None,
        }]
    );
}

#[test]
fn a_mail_source_without_words_is_taken_once_and_without_globs() {
    let base = tempfile::tempdir().unwrap();

    let sources = mail_sources_of(&file_with(&base, &one_source("")));

    assert!(!sources[0].source.watch);
    assert_eq!(sources[0].source.include, "");
    assert_eq!(sources[0].paused, None);
}

#[test]
fn a_file_with_only_mail_sources_counts_as_the_new_form() {
    let section = FilingSection {
        mail_sources: Some(Spanned::new(0..0, Vec::new())),
        ..FilingSection::default()
    };

    assert!(sorting_is_in_file(&section));
    assert!(!sorting_is_in_file(&FilingSection::default()));
}

#[test]
fn an_unknown_target_pauses_only_the_mail_source() {
    let base = tempfile::tempdir().unwrap();
    let text = file_with(&base, &one_source("").replace("\"main\"", "\"t9\""));

    let sources = mail_sources_of(&text);

    assert_eq!(
        sources[0].paused,
        Some(PauseReason::UnknownTarget("t9".to_owned()))
    );
}

#[test]
fn a_glob_that_does_not_compile_pauses_the_mail_source() {
    let base = tempfile::tempdir().unwrap();

    let sources = mail_sources_of(&file_with(&base, &one_source("include = \"[a\"\n")));

    assert!(matches!(
        sources[0].paused,
        Some(PauseReason::InvalidGlob(_))
    ));
}

#[test]
fn an_unknown_word_pauses_the_mail_source() {
    let base = tempfile::tempdir().unwrap();

    let sources = mail_sources_of(&file_with(&base, &one_source("when = \"daily\"\n")));

    assert_eq!(
        sources[0].paused,
        Some(PauseReason::UnknownValue("when = \"daily\"".to_owned()))
    );
}

#[test]
fn a_second_entry_for_the_same_account_and_folder_is_paused() {
    let base = tempfile::tempdir().unwrap();
    let twice = format!("{}\n{}", one_source(""), one_source(""));
    let other_folder = format!(
        "{}\n{}",
        one_source(""),
        one_source("").replace("INBOX", "Bills")
    );

    let doubled = mail_sources_of(&file_with(&base, &twice));
    let apart = mail_sources_of(&file_with(&base, &other_folder));

    assert_eq!(doubled[0].paused, None);
    assert_eq!(doubled[1].paused, Some(PauseReason::SamePath));
    assert!(apart.iter().all(|setting| setting.paused.is_none()));
}

#[test]
fn an_account_that_is_not_in_the_file_pauses_the_mail_source() {
    let base = tempfile::tempdir().unwrap();
    let text = file_with(&base, &one_source("")).replace("account = \"anna\"", "account = \"bob\"");

    let sources = mail_sources_of(&text);

    assert_eq!(
        sources[0].paused,
        Some(PauseReason::UnknownAccount("bob".to_owned()))
    );
}

#[test]
fn another_reason_wins_over_the_unknown_account() {
    let base = tempfile::tempdir().unwrap();
    let text = file_with(&base, &one_source("when = \"daily\"\n"))
        .replace("account = \"anna\"", "account = \"bob\"");

    let sources = mail_sources_of(&text);

    assert!(matches!(
        sources[0].paused,
        Some(PauseReason::UnknownValue(_))
    ));
}

#[test]
fn upserting_and_removing_keep_the_rest_of_the_file() {
    let base = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let original = format!("# my own note\n{}", file_with(&base, ""));
    std::fs::write(&path, &original).unwrap();

    let written = upsert_mail_source_with_home(&path, &mail_source("anna", "INBOX"), None).unwrap();

    assert_eq!(written.filing.mail_sources.len(), 1);
    assert_eq!(
        written.filing.mail_sources[0].source,
        mail_source("anna", "INBOX")
    );
    assert_eq!(written.filing.targets.len(), 1);
    assert_eq!(written.mail_accounts.len(), 1);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# my own note\n"), "{text}");
    assert!(text.contains("[[mail.account]]"), "{text}");

    let changed = MailSortSource {
        watch: false,
        ..mail_source("anna", "INBOX")
    };
    upsert_mail_source_with_home(&path, &mail_source("anna", "Bills"), None).unwrap();
    let after = upsert_mail_source_with_home(&path, &changed, None).unwrap();
    let kept: Vec<_> = after
        .filing
        .mail_sources
        .iter()
        .map(|setting| (setting.source.folder.as_str(), setting.source.watch))
        .collect();
    assert_eq!(kept, [("INBOX", false), ("Bills", true)]);

    let removed = remove_mail_source_with_home(&path, "anna", "INBOX", None).unwrap();
    assert_eq!(removed.filing.mail_sources.len(), 1);
    assert_eq!(removed.filing.mail_sources[0].source.folder, "Bills");
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .starts_with("# my own note\n"));

    let emptied = remove_mail_source_with_home(&path, "anna", "Bills", None).unwrap();
    assert!(emptied.filing.mail_sources.is_empty());
    assert_eq!(emptied.filing.targets.len(), 1);
}
