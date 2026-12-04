//! The Activity page of the board, with the rule ids an index hands out.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ncrs_index::DocumentId;

fn utc_seconds(month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    use chrono::TimeZone as _;
    chrono::Utc
        .with_ymd_and_hms(2026, month, day, hour, minute, 0)
        .single()
        .map(|time| time.timestamp())
        .unwrap_or_default()
}

/// The rule ids an index hands out, one per rule of the board.
pub(in crate::app) fn rule_ids(count: usize) -> Vec<ncrs_index::RuleId> {
    use ncrs_index::{Condition, ConditionKind, Index, RuleConditions, RuleSpec};
    let folder = tempfile::TempDir::new().expect("a scratch folder");
    let mut index = Index::create_plain(&folder.path().join("index.db")).expect("an index");
    let spec = RuleSpec {
        name: Some("probe".to_owned()),
        conditions: RuleConditions::all_of(vec![Condition::new(ConditionKind::Word, "probe")]),
        extract_number: None,
        extract_date: None,
        extract_amount: None,
        kind: None,
        tags: std::collections::BTreeSet::new(),
        filing_pattern: "{year}/{sender}".to_owned(),
        confirmed: true,
        enabled: true,
    };
    std::iter::repeat_with(|| index.create_rule(&spec).expect("a rule"))
        .take(count)
        .collect()
}

/// The Activity page of the board, opened as the app shows it.
pub(in crate::app) fn board_activity() -> ncrs_hermes_ui::activity_page::ActivityPage {
    use ncrs_filing::filing::{
        ActivityBatch, ActivityMail, ActivityMailMove, ActivityRuleStage, MailRun,
    };
    use ncrs_index::{BatchId, BatchKind, RuleMail, RuleStage};
    let home = Path::new("/Users/marc");
    let rules = rule_ids(11);
    let rule_at = |at: usize| rules.get(at).copied().unwrap_or_else(|| rules[0]);
    let rechnungen = |name: &str| home.join("Documents/Rechnungen/2026").join(name);
    let mail = |number: i64,
                sender: &str,
                subject: &str,
                account: &str,
                file: PathBuf,
                to: &str,
                back: bool| ActivityMail {
        mail: DocumentId::from_number(number),
        sender: sender.to_owned(),
        subject: subject.to_owned(),
        account: account.to_owned(),
        files: vec![file],
        moved: Some(ActivityMailMove {
            from_folder: "Posteingang".to_owned(),
            to_folder: to.to_owned(),
            is_back: back,
        }),
        is_undone: back,
    };
    let mail_run =
        |run: i64, at: i64, automatic: bool, rule: usize, name: &str, mails: Vec<ActivityMail>| {
            ActivityBatch {
                kind: BatchKind::Hermes,
                run: BatchId::from_number(run),
                at,
                undone: false,
                undone_at: None,
                moves: mails
                    .iter()
                    .flat_map(|batch_mail| batch_mail.files.iter())
                    .map(|path| {
                        (
                            Path::new("/tmp/staging").join(path.file_name().unwrap_or_default()),
                            path.clone(),
                        )
                    })
                    .collect(),
                stayed: Vec::new(),
                stayed_why: Vec::new(),
                name: None,
                mail: Some(MailRun {
                    automatic,
                    is_plan: !automatic,
                    mails,
                    rules: vec![(rule_at(rule), name.to_owned())],
                }),
            }
        };
    let file_run =
        |run: i64, at: i64, kind: BatchKind, moves: Vec<(PathBuf, PathBuf)>| ActivityBatch {
            kind,
            run: BatchId::from_number(run),
            at,
            undone: false,
            undone_at: None,
            moves,
            stayed: Vec::new(),
            stayed_why: Vec::new(),
            name: None,
            mail: None,
        };
    let downloads = |name: &str, to: &str| {
        (
            home.join("Downloads").join(name),
            home.join("Documents").join(to).join(name),
        )
    };
    let mut telekom_back = mail_run(
        5,
        utc_seconds(11, 25, 16, 40),
        true,
        1,
        "Telekom",
        vec![mail(
            5,
            "Telekom",
            "Auftragsbestätigung MagentaZuhause",
            "privat",
            rechnungen("2026-11-25 Telekom Auftragsbestätigung.pdf"),
            "Posteingang",
            true,
        )],
    );
    telekom_back.undone = true;
    telekom_back.undone_at = Some(utc_seconds(11, 27, 14, 18));
    let mut batches = vec![
        mail_run(
            1,
            utc_seconds(11, 27, 14, 2),
            true,
            0,
            "Stadtwerke Nord",
            vec![mail(
                1,
                "Stadtwerke Nord",
                "Ihre Abschlagsrechnung Dezember",
                "privat",
                rechnungen("2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf"),
                "Rechnungen",
                false,
            )],
        ),
        file_run(
            2,
            utc_seconds(11, 27, 10, 5),
            BatchKind::Filing,
            vec![
                downloads("2026-11-26 Amazon Rechnung 302-5512.pdf", "Rechnungen/2026"),
                downloads("2026-11-25 Mietvertrag Garage.pdf", "Verträge"),
                downloads("2026-11-24 Apotheke Quittung.pdf", "Belege/2026"),
            ],
        ),
        file_run(
            3,
            utc_seconds(11, 26, 20, 15),
            BatchKind::Hermes,
            (0..46)
                .map(|at| {
                    (
                        home.join(format!("Pictures/IMG_{at}.jpg")),
                        home.join(format!("Pictures/2026/IMG_{at}.jpg")),
                    )
                })
                .collect(),
        ),
        mail_run(
            4,
            utc_seconds(11, 26, 9, 12),
            true,
            3,
            "Telekom",
            vec![mail(
                4,
                "Telekom",
                "Ihre Rechnung für November",
                "privat",
                rechnungen("2026-11-26 Telekom Rechnung November.pdf"),
                "Posteingang",
                false,
            )],
        ),
        mail_run(
            6,
            utc_seconds(11, 25, 18, 40),
            false,
            2,
            "Alle Posteingänge",
            vec![
                mail(
                    6,
                    "Allianz",
                    "Ihr Versicherungsschein Hausrat",
                    "privat",
                    home.join("Documents/Versicherung/2026-11-24 Allianz Versicherungsschein.pdf"),
                    "Verträge",
                    false,
                ),
                mail(
                    7,
                    "HUK-Coburg",
                    "Beitragsrechnung Kfz 2027",
                    "privat",
                    home.join("Documents/Versicherung/2026-11-24 HUK-Coburg Beitragsrechnung.pdf"),
                    "Verträge",
                    false,
                ),
                mail(
                    8,
                    "GitHub",
                    "[ncrs] Sponsorship receipt",
                    "gmail",
                    rechnungen("2026-11-24 GitHub Receipt November.pdf"),
                    "Projekte",
                    false,
                ),
                mail(
                    9,
                    "Deutsche Bahn",
                    "Ihre Fahrkarte Berlin – Hamburg",
                    "gmail",
                    home.join("Documents/Reisen/2026-11-24 Deutsche Bahn Fahrkarte 8841.pdf"),
                    "Reisen",
                    false,
                ),
            ],
        ),
        telekom_back,
        file_run(
            10,
            utc_seconds(11, 25, 9, 30),
            BatchKind::Filing,
            vec![downloads("scan.pdf", "Belege/2026")],
        ),
        mail_run(
            11,
            utc_seconds(11, 25, 8, 0),
            true,
            2,
            "Sparkasse",
            vec![mail(
                11,
                "Sparkasse",
                "Kontoauszug",
                "privat",
                home.join("Documents/Kontoauszüge/2026/Kontoauszug.pdf"),
                "Kontoauszüge",
                false,
            )],
        ),
        file_run(
            12,
            utc_seconds(11, 20, 18, 10),
            BatchKind::Filing,
            vec![downloads("a.pdf", "Belege/2026")],
        ),
        file_run(
            13,
            utc_seconds(11, 19, 21, 40),
            BatchKind::Reorganisation,
            vec![(
                home.join("Documents/Scans/a.pdf"),
                home.join("Documents/a.pdf"),
            )],
        ),
    ];
    batches[2].name = Some("Fotos 2026 nach Monaten".to_owned());
    let stage = |at: usize,
                 name: &str,
                 account: &str,
                 stage: RuleStage,
                 oks: u32,
                 filed: u64,
                 back: u64| ActivityRuleStage {
        rule: rule_at(at),
        name: name.to_owned(),
        account: Some(account.to_owned()),
        filed_mails: filed,
        taken_back: back,
        spec: ncrs_index::RuleSpec {
            name: Some(name.to_owned()),
            conditions: ncrs_index::RuleConditions::all_of(vec![ncrs_index::Condition::new(
                ncrs_index::ConditionKind::MailFrom,
                format!("{}.de", name.to_lowercase().replace(' ', "-")),
            )]),
            filing_pattern: "Rechnungen/{year}/{sender}".to_owned(),
            ..ncrs_index::RuleSpec::default()
        },
        automatic_since: (stage == RuleStage::Automatic).then(|| {
            let day = if at == 2 { 20 } else { 6 };
            utc_seconds(11, day, 12, 0)
        }),
        mail: RuleMail {
            move_to_folder: None,
            stage,
            unchanged_oks: oks,
        },
    };
    let mut page = ncrs_hermes_ui::activity_page::ActivityPage::new()
        .in_utc()
        .with_older_runs_until(utc_seconds(10, 2, 9, 0))
        .with_now(SystemTime::from(
            chrono::DateTime::from_timestamp(utc_seconds(11, 27, 14, 20), 0).unwrap_or_default(),
        ))
        .with_accounts(vec![
            ("privat".to_owned(), "Privat".to_owned()),
            ("gmail".to_owned(), "Gmail".to_owned()),
            ("firma".to_owned(), "Firma".to_owned()),
        ]);
    page.loaded(batches);
    page.set_stages(vec![
        stage(
            0,
            "Stadtwerke Nord",
            "privat",
            RuleStage::Automatic,
            0,
            48,
            0,
        ),
        stage(1, "Telekom", "privat", RuleStage::Automatic, 2, 12, 1),
        stage(2, "Sparkasse", "privat", RuleStage::Automatic, 3, 21, 0),
        stage(3, "Vodafone", "privat", RuleStage::WithOk, 2, 7, 0),
        stage(4, "GitHub [ncrs]", "gmail", RuleStage::WithOk, 2, 6, 0),
        stage(5, "Allianz", "privat", RuleStage::WithOk, 2, 4, 0),
        stage(6, "HUK-Coburg", "privat", RuleStage::WithOk, 1, 3, 0),
        stage(7, "Deutsche Bahn", "gmail", RuleStage::WithOk, 1, 4, 0),
        stage(8, "Finanzamt Hamburg", "privat", RuleStage::WithOk, 0, 3, 0),
        stage(9, "Meyer Rechnungen", "firma", RuleStage::WithOk, 2, 5, 0),
        stage(10, "Mahnungen", "firma", RuleStage::WithOk, 0, 2, 0),
    ]);
    page.set_mailbox_trouble(vec!["Firma: Passwort abgelehnt".to_owned()]);
    page
}
