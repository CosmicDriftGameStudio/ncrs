use crate::app::*;
use ncrs_index::InMemoryKeyStore;

#[test]
fn a_module_that_is_off_leaves_no_module_and_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("data").join("index.db");
    let store = Arc::new(InMemoryKeyStore::empty());
    let off = Filing {
        enabled: false,
        locations: Vec::new(),
        load: ncrs_pipeline::Load::default(),
        ai: crate::config::AiSetting::Off,
        own_names: Vec::new(),
        own_ibans: Vec::new(),
        own_tax_ids: Vec::new(),
        first_run: false,
        targets: Vec::new(),
        sources: Vec::new(),
        mail_sources: Vec::new(),
        dropped_entries: Vec::new(),
    };

    let (app, _task) = App::with_fixed_panels().with_filing(&off, Some(db.clone()), store);

    assert!(app.hermes.filing.is_none());
    assert!(app.hermes.pipeline.is_none());
    assert!(!db.exists());
    assert!(!dir.path().join("data").exists());
}

#[test]
fn copying_the_recovery_key_needs_a_shown_key() {
    let mut without_card = App::with_fixed_panels();
    let _nothing = without_card.update(Message::Filing(FilingMessage::CopyRecoveryKey));
    assert!(without_card.notice.is_none());

    let mut app = App::with_fixed_filing(Phase::ShowRecoveryKey {
        key: FilingModule::fixed_recovery_key(),
        group: 2,
        typed: crate::filing::SecretText::default(),
        mismatch: false,
    });
    let _task = app.update(Message::Filing(FilingMessage::CopyRecoveryKey));
    let notice = app.notice.clone().unwrap();
    assert!(!notice.contains("AAAA"), "{notice}");
}

#[test]
fn a_quit_is_held_again_when_the_protection_phase_changes() {
    let mut app = App::with_fixed_filing(Phase::Encrypting);
    assert!(app.protection_holds_quit());
    assert!(!app.protection_holds_quit());

    app.hermes.filing = Some(FilingModule::in_phase(Phase::ShowRecoveryKey {
        key: FilingModule::fixed_recovery_key(),
        group: 0,
        typed: crate::filing::SecretText::default(),
        mismatch: false,
    }));
    assert!(app.protection_holds_quit());
    assert!(!app.protection_holds_quit());

    app.hermes.filing = Some(FilingModule::in_phase(Phase::Ready));
    assert!(!app.protection_holds_quit());
    app.hermes.filing = Some(FilingModule::in_phase(Phase::Encrypting));
    assert!(app.protection_holds_quit());
}
