//! The board "After an action": what the window says after a delete, the plan of
//! "Einsortieren…" for one mail and for three, the way to a folder of one's own, and the question
//! about a file that exists. 1740×1130, German, Cosmic.

use super::support::acceptance_a as board;
use super::support::acceptance_c::matches_board_snapshot;
use super::support::acceptance_c_after::*;
use crate::app::*;
use ncrs_mail_view::{Job, Message as MailMessage, TargetPickMessage};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;

#[tokio::test]
async fn after_action_a_deleted_mail_leaves_the_list_with_the_way_back() {
    let mut app = inboxes_app(Vec::new());
    go_to(&mut app, 21);
    drop(app.update_mail(MailMessage::Delete));
    if app.mail.as_ref().unwrap().confirm().is_some() {
        drop(app.update_mail(MailMessage::key(PageKey::NextStop { back: false })));
        drop(app.update_mail(MailMessage::ConfirmAccept));
    }
    let gone = app.mail.as_ref().unwrap().current().unwrap().reference();
    feed(&mut app, Job::Delete(gone));
    matches_board_snapshot(&app, "acceptance_c_after_action_deleted");
}

#[tokio::test]
async fn the_filter_of_the_mail_list_counts_what_fits() {
    let mut app = inboxes_app(Vec::new());
    drop(app.update_mail(MailMessage::key(PageKey::Find)));
    let typed = PageMessage::Typed("rechnung".to_owned());
    drop(app.update_mail(MailMessage::Page(typed)));
    matches_board_snapshot(&app, "acceptance_mail_filter");
}

#[tokio::test]
async fn after_action_the_plan_for_one_mail_with_its_rule() {
    let home = home_with(&[]);
    let invoices = home.path().join("Documents/Rechnungen");
    let file = planned(
        "Rechnungen",
        &invoices,
        "2026/2026-11-25 Vodafone Mobilfunkrechnung November.pdf",
    );
    let mut app = inboxes_app(vec![suggestion(
        12,
        (1, "Vodafone"),
        board::INVOICES,
        2,
        Some(file),
    )]);
    app.home = home.path().to_path_buf();
    go_to(&mut app, 12);
    ask_for_the_plan(&mut app);
    matches_board_snapshot(&app, "acceptance_c_after_action_plan");
}

#[tokio::test]
async fn after_action_no_rule_fits_and_the_user_chooses_a_target() {
    let home = home_with(&[]);
    let mut app = inboxes_app(Vec::new());
    app.home = home.path().to_path_buf();
    app.hermes.filing_config.targets = [
        "Kontoauszüge",
        "Rechnungen",
        "Reisen",
        "Steuer",
        "Versicherung",
        "Wohnung",
    ]
    .into_iter()
    .map(|name| target_in(&home.path().join("Documents"), name))
    .collect();
    go_to(&mut app, 3);
    ask_for_the_plan(&mut app);
    drop(app.update_mail(MailMessage::MenuCursor(0)));
    drop(app.update_mail(MailMessage::key(PageKey::Enter)));
    assert!(app.mail.as_ref().unwrap().target_pick().is_some());
    for folder in ["Wohnung/Nebenkosten", "Wohnung/Miete", "Rechnungen/Handy"] {
        std::fs::create_dir_all(home.path().join("Documents").join(folder)).expect("a folder");
    }
    let listed = app
        .mail
        .as_ref()
        .unwrap()
        .target_pick()
        .unwrap()
        .targets
        .iter()
        .map(|target| (target.id.clone(), ncrs_fs::subfolders(&target.path, 2)))
        .collect();
    drop(app.update_mail(MailMessage::TargetFoldersListed(listed)));
    // Wohnung › Nebenkosten as the folder, and the mail goes to Privat › Verträge afterwards.
    drop(
        app.update_mail(MailMessage::TargetPick(TargetPickMessage::Subfolder {
            target: 5,
            folder: 1,
        })),
    );
    drop(app.update_mail(MailMessage::TargetPick(TargetPickMessage::Folder(2))));
    matches_board_snapshot(&app, "acceptance_c_after_action_choose_target");
}

#[tokio::test]
async fn after_action_the_plan_for_three_marked_mails() {
    let home = home_with(&["Documents/Versicherung/2026/2026-11-20 Allianz Beitragsrechnung.pdf"]);
    let insurance = home.path().join("Documents/Versicherung");
    let mut app = inboxes_app(vec![
        suggestion(
            9,
            (1, "Allianz"),
            CONTRACTS,
            2,
            Some(planned(
                "Versicherung",
                &insurance,
                "2026/2026-11-20 Allianz Beitragsrechnung.pdf",
            )),
        ),
        suggestion(
            14,
            (2, "HUK-Coburg"),
            CONTRACTS,
            1,
            Some(planned(
                "Versicherung",
                &insurance,
                "2026/2026-11-23 HUK-Coburg Kfz-Versicherung Beiträge.pdf",
            )),
        ),
    ]);
    app.home = home.path().to_path_buf();
    // The marks span accounts (Allianz, HUK: Privat; Booking: Gmail): every marked mail is planned.
    // Booking has no rule: "keine Regel passt" with its way out.
    for number in [9, 14, 4] {
        go_to(&mut app, number);
        drop(app.update_mail(MailMessage::key(PageKey::Space)));
    }
    ask_for_the_plan(&mut app);
    matches_board_snapshot(&app, "acceptance_c_after_action_plan_three");
}

#[tokio::test]
async fn after_action_the_file_is_already_there_when_the_attachment_is_copied() {
    use super::support::acceptance_c::{file_mail_app, RIGHT_FOLDER};
    let mut app = file_mail_app();
    downloads_and_a_file_of_the_same_name(&mut app);
    app.ask_about_for_test(Transfer::new(
        TransferKind::Copy,
        vec![std::path::PathBuf::from(
            "/home/test/Downloads/Abschlag_2026-12.pdf",
        )],
        std::path::PathBuf::from(RIGHT_FOLDER),
    ));
    matches_board_snapshot(&app, "acceptance_c_after_action_exists");
}
