//! The figures the board Main shows for its three mailboxes, as the index would deliver them.

use ncrs_mail::MailError;
use ncrs_settings::facts::{MailAccountFacts, MailFolderFact, MailLearningCounts, MailSyncState};

fn folder(name: &str, mails: u64) -> MailFolderFact {
    MailFolderFact {
        name: name.to_owned(),
        label: name.to_owned(),
        mails,
    }
}

fn account(
    id: &str,
    mails: u64,
    bytes: u64,
    with_attachments: u64,
    new_mails: u64,
) -> MailAccountFacts {
    MailAccountFacts {
        id: id.to_owned(),
        mails,
        bytes,
        with_attachments,
        new_mails,
        last_sync: Some("14:19".to_owned()),
        since_day: Some("27.11.2024".to_owned()),
        ..MailAccountFacts::default()
    }
}

/// The two file tabs of the board: Documents on the left, Downloads beside it, home at /Users/marc.
pub(in crate::app) fn board_file_tabs(app: &mut crate::app::App) {
    use crate::app::{PanelSide, PanelState, Panels};
    app.home = std::path::PathBuf::from("/Users/marc");
    app.panels = Panels::new(
        PanelState::new(std::path::PathBuf::from("/Users/marc/Documents")),
        PanelState::new(std::path::PathBuf::from("/Users/marc/Downloads")),
        PanelSide::Left,
    );
}

/// A mailbox that Hermes has been learning from since `since`.
fn learned_since(since: &str) -> MailLearningCounts {
    MailLearningCounts {
        since: since.to_owned(),
        proposals: 6,
        taken: 4,
        with_ok: 3,
        automatic: 1,
        new: 2,
    }
}

/// Privat 7 of 9 folders, Gmail 4 of 7 labels, Firma refused since 13:58.
pub(in crate::app) fn three_accounts() -> Vec<MailAccountFacts> {
    vec![
        MailAccountFacts {
            folders_total: 9,
            folders: vec![
                folder("Posteingang", 1363),
                folder("Versicherung", 88),
                folder("Steuer", 61),
                folder("Entwürfe", 12),
                folder("Papierkorb", 57),
                folder("Rechnungen", 412),
                folder("Verträge", 37),
                folder("Gesendet", 903),
                folder("Spam", 312),
            ],
            attachment_bytes: 1_500_000_000,
            text_bytes: 190_000_000,
            learning_counts: Some(MailLearningCounts {
                since: "02.10.".to_owned(),
                proposals: 17,
                taken: 9,
                with_ok: 6,
                automatic: 3,
                new: 4,
            }),
            ..account(super::acceptance_a::PRIVAT, 2876, 1_700_000_000, 1020, 14)
        },
        MailAccountFacts {
            folders_total: 7,
            folders: vec![
                folder("Posteingang", 1380),
                folder("Belege", 402),
                folder("Familie", 236),
                folder("Papierkorb", 31),
                folder("Gesendet", 418),
                folder("Reisen", 186),
                folder("Spam", 94),
            ],
            attachment_bytes: 900_000_000,
            text_bytes: 150_000_000,
            learning_counts: Some(learned_since("02.10.")),
            ..account(super::acceptance_a::GMAIL, 2204, 1_100_000_000, 650, 6)
        },
        MailAccountFacts {
            folders_total: 5,
            last_sync: Some("13:58".to_owned()),
            sync: MailSyncState::Failed(MailError::PasswordRejected(Default::default())),
            attachment_bytes: 240_000_000,
            text_bytes: 50_000_000,
            rules: 3,
            learning_counts: Some(learned_since("14.11.")),
            filed_files: 12,
            ..account(super::acceptance_a::FIRMA, 640, 300_000_000, 260, 3)
        },
    ]
}

/// Hermes on over a model on this computer, so the Accounts page shows the learning counts of
/// Privat instead of "model missing".
pub(in crate::app) fn hermes_learning(app: &mut crate::app::App) {
    let endpoint = "http://127.0.0.1:9/v1";
    let setting = ncrs_config::config::AiSetting::Http {
        endpoint: endpoint.to_owned(),
        model: "qwen2.5:7b".to_owned(),
        consented_origins: ncrs_ai::ConsentedOrigins::all(vec![
            ncrs_ai::endpoint_origin(endpoint).unwrap()
        ]),
    };
    app.hermes.filing = Some(ncrs_filing::filing::FilingModule::in_phase_with_ai(
        ncrs_filing::filing::Phase::Ready,
        &setting,
    ));
    app.hermes.filing_config.ai = setting;
    app.hermes.filing_config.enabled = true;
    app.hermes.filing_config.first_run = true;
}

/// The two SFTP servers of the board Main, below the mailboxes.
pub(in crate::app) const SERVERS: &str = "
[[servers]]
name = \"nas.local\"
host = \"nas.local\"
user = \"marc\"
path = \"/volume1\"

[[servers]]
name = \"build-01\"
host = \"build-01\"
port = 2222
user = \"marc\"
";
