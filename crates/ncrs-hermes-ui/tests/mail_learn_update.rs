//! "Ändern…" on a proposed mail rule opens the confirm dialog with its dry run over the mails.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::collections::BTreeSet;
use std::path::Path;

use ncrs_config::file_list_tags::FileListTags;
use ncrs_filing::sorting::{MailSuggestion, MailSuggestions, MailTry, ModelNote, TriedMail};
use ncrs_hermes_ui::message::{RulesMessage, SuggestMessage};
use ncrs_hermes_ui::suggest::{Found, Suggest, SuggestFor};
use ncrs_hermes_ui::update::update;
use ncrs_hermes_ui::{Bin, Ctx, Hermes, Message};
use ncrs_i18n::Language;
use ncrs_index::{
    Condition, ConditionKind, Kinds, MailSuggestionKey, RuleConditions, RuleSpec, TargetId,
};

fn with_ctx<R>(step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    let kinds = Kinds::default();
    let tags = FileListTags::default();
    let nowhere = Path::new("/nowhere");
    let panel = |side| ncrs_hermes_ui::ctx::PanelFacts {
        side,
        directory: nowhere,
        request_id: 0,
        readable: true,
        visible: Vec::new(),
    };
    let ctx = Ctx {
        lang: Language::German,
        kinds: &kinds,
        file_list_tags: &tags,
        start_over_dialog_open: false,
        hermes_is_restarting: false,
        search_open: false,
        jobs_busy: false,
        watching_allowed: true,
        trash: Bin(ncrs_fs::system_trash(None)),
        filing_tab_source: None,
        config_path: None,
        mail_accounts: &[],
        mail_server: None,
        home: nowhere,
        filing_status_shortcut: None,
        active_panel_path: nowhere,
        other_panel_path: nowhere,
        now: std::time::SystemTime::now(),
        panels: [
            panel(ncrs_core::PanelSide::Left),
            panel(ncrs_core::PanelSide::Right),
        ],
        cursor_row: None,
        overlay_open: false,
        action_sources: Vec::new(),
        mail_folders: Vec::new(),
    };
    step(&ctx)
}

fn proposal() -> MailSuggestion {
    let key = MailSuggestionKey {
        account: "privat".to_owned(),
        sender: "praxis@albers.example".to_owned(),
    };
    MailSuggestion {
        spec: RuleSpec {
            name: Some("Praxis Dr. Albers Termine".to_owned()),
            conditions: RuleConditions::all_of(vec![
                Condition::new(ConditionKind::MailFrom, &key.sender),
                Condition::new(ConditionKind::Account, &key.account),
                Condition::new(ConditionKind::Substring, "Termin"),
            ]),
            extract_number: None,
            extract_date: None,
            extract_amount: None,
            kind: None,
            tags: BTreeSet::new(),
            filing_pattern: "{year}/{date} {sender}.pdf".to_owned(),
            confirmed: false,
            enabled: true,
        },
        sender_name: "Praxis Dr. Albers".to_owned(),
        name: "Praxis Dr. Albers Termine".to_owned(),
        target: TargetId::main(),
        move_to_folder: None,
        example: None,
        filed_in: Vec::new(),
        matching: 5,
        total: 8,
        examples: Vec::new(),
        misfits: Vec::new(),
        key,
    }
}

fn open_dialog() -> Hermes {
    let mut state = Suggest::new(SuggestFor::Mail, 0);
    state.loaded(Found::Mail(Box::new(MailSuggestions {
        fresh: vec![proposal()],
        taken: Vec::new(),
        dismissed: Vec::new(),
        accounts: 1,
        mails_read: 8,
        learned_since: None,
        rules_existing: 0,
        model: ModelNote::Used,
    })));
    state.account_names = vec![("privat".to_owned(), "Privat".to_owned())];
    Hermes {
        suggest: Some(state),
        ..Hermes::default()
    }
}

#[test]
fn change_opens_the_confirm_form_for_the_mail_and_keeps_the_text_condition() {
    let mut hermes = open_dialog();

    drop(with_ctx(|ctx| {
        update(&mut hermes, Message::Suggest(SuggestMessage::Edit(0)), ctx)
    }));

    let form = hermes.rules.as_ref().unwrap().form().unwrap();
    let mail = form.mail_proposal.as_ref().unwrap();
    assert_eq!(
        (mail.account.as_str(), mail.account_label.as_str()),
        ("privat", "Privat")
    );
    let kinds_before: Vec<ConditionKind> =
        mail.before.conditions.list.iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds_before,
        [ConditionKind::MailFrom, ConditionKind::Account]
    );
    assert_eq!(form.conditions.conditions().list.len(), 3);
    assert!(form.mail_try.is_none());
}

#[test]
fn the_answer_of_the_dry_run_reaches_the_form_and_an_old_one_is_dropped() {
    let mut hermes = open_dialog();
    drop(with_ctx(|ctx| {
        update(&mut hermes, Message::Suggest(SuggestMessage::Edit(0)), ctx)
    }));
    let generation = hermes
        .rules
        .as_ref()
        .unwrap()
        .form()
        .unwrap()
        .live_try
        .generation;
    let answer = |answered_generation| {
        Message::Rules(RulesMessage::MailTried {
            generation: answered_generation,
            result: Ok(MailTry {
                mails: vec![TriedMail {
                    subject: "Terminbestätigung".to_owned(),
                    sent_at: None,
                    files: Vec::new(),
                }],
                before: 8,
                ..MailTry::default()
            }),
        })
    };

    drop(with_ctx(|ctx| {
        update(&mut hermes, answer(generation + 1), ctx)
    }));
    assert!(hermes
        .rules
        .as_ref()
        .unwrap()
        .form()
        .unwrap()
        .mail_try
        .is_none());

    drop(with_ctx(|ctx| update(&mut hermes, answer(generation), ctx)));
    let tried = hermes
        .rules
        .as_ref()
        .unwrap()
        .form()
        .unwrap()
        .mail_try
        .clone();
    assert_eq!(tried.unwrap().unwrap().before, 8);
}
