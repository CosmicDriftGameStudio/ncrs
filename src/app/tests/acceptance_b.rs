//! The whole window as the boards Trouble, Search, Compose, Reply and Activity show it.

use crate::app::tests::support::acceptance_b::{
    board_clock, board_search, show_rechnungen, trouble_source, FIRMA, INBOX,
};
use crate::app::tests::support::acceptance_b_search::{
    board_accounts, board_search_no_hits, search_source, PRIVAT, RECHNUNGEN,
};
use crate::app::tests::support::shots::{feed, mail_board_app, matches_snapshot};
use crate::app::*;
use ncrs_mail_view::{Job, Message as MailMessage, Mode, Scope};
use ncrs_ui_kit::page::keys::{PageKey, Step};

fn german_app() -> App {
    let mut app = mail_board_app();
    app.wall_clock = board_clock();
    app.apply_window_size(iced::Size::new(1740.0, 1130.0));
    app
}

#[tokio::test]
async fn trouble_the_list_of_a_blocked_account() {
    let mut app = german_app();
    let mut source = trouble_source();
    source.waiting = vec![ncrs_index::DocumentId::from_number(2)];
    app.mail_source = Some(Arc::new(source));
    app.mail = Some(ncrs_mail_view::State::new(
        Scope::Folder {
            account: FIRMA.to_owned(),
            folder: INBOX.to_owned(),
        },
        Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    app.publish_key_state();
    feed(&mut app, Job::Boxes);
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, list);
    drop(app.update_mail(MailMessage::key(PageKey::Move(Step::Down))));
    feed(&mut app, Job::Body(ncrs_index::DocumentId::from_number(2)));
    drop(app.update_mail(MailMessage::Reply));
    compose_message(
        &mut app,
        ncrs_mail_view::ComposeMessage::SendFinished(ncrs_mail_view::SendResult::NotSent {
            failure: ncrs_mail_view::SendFailureKind::PasswordRejected,
            draft: Some(ncrs_mail::DraftRef {
                folder: "Drafts".to_owned(),
                message_id: "draft@example.test".to_owned(),
            }),
        }),
    );
    drop(app.update_mail(MailMessage::key(PageKey::Escape)));
    // The failed send marked Firma as of now; the board's account stands as of 13:58.
    feed(&mut app, Job::Boxes);
    board_accounts(&mut app);
    // Reading the mail marked it seen here; the board shows the list as the server still has it.
    let list_again = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, list_again);
    drop(app.update_mail(MailMessage::FiledToday(1)));
    matches_snapshot(&app, "acceptance_b_trouble_de");
}

#[tokio::test]
async fn search_files_and_mails() {
    let mut app = german_app();
    app.home = PathBuf::from("/Users/marc");
    app.mail_source = Some(Arc::new(search_source()));
    app.mail = Some(ncrs_mail_view::State::new(
        Scope::Folder {
            account: PRIVAT.to_owned(),
            folder: RECHNUNGEN.to_owned(),
        },
        Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Right;
    app.panels.active = PanelSide::Right;
    app.publish_key_state();
    feed(&mut app, Job::Boxes);
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, list);
    board_accounts(&mut app);
    app.panels.active = PanelSide::Left;
    drop(app.update(Message::OpenSearch));
    app.search.view = Some(board_search(&app.home));
    matches_snapshot(&app, "acceptance_b_search_de");
}

fn compose_message(app: &mut App, message: ncrs_mail_view::ComposeMessage) {
    drop(app.update_mail(MailMessage::Compose(message)));
}

/// The form "Neue Mail" with three attachments, filled as the Compose board shows it.
pub(in crate::app) fn compose_app(folder: &std::path::Path) -> App {
    compose_app_to(folder, true)
}

/// The same form; without `recipient` the To field is still empty.
fn compose_app_to(folder: &std::path::Path, recipient: bool) -> App {
    use ncrs_mail_view::{ComposeField, ComposeMessage};
    let mut app = german_app();
    app.home = folder.to_path_buf();
    app.mail_source = Some(Arc::new(trouble_source()));
    app.mail = Some(ncrs_mail_view::State::new(Scope::AllInboxes, Mode::List));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    app.publish_key_state();
    feed(&mut app, Job::Boxes);
    board_accounts(&mut app);
    let files: Vec<PathBuf> = [
        (
            "Kontoauszüge/2026",
            "2026-10-22 Sparkasse Kontoauszug Oktober.pdf",
            398_000,
        ),
        (
            "Kontoauszüge/2026",
            "2026-11-22 Sparkasse Kontoauszug November.pdf",
            402_000,
        ),
        (
            "Rechnungen/2026",
            "2026-11-21 Hetzner Rechnung R0023318.pdf",
            61_000,
        ),
    ]
    .iter()
    .map(|(place, name, size)| {
        let documents = folder.join("Documents").join(place);
        std::fs::create_dir_all(&documents).unwrap();
        let path = documents.join(name);
        std::fs::write(&path, vec![b'x'; *size]).unwrap();
        path
    })
    .collect();
    drop(app.send_files_by_mail(files[..2].to_vec()));
    compose_message(
        &mut app,
        ComposeMessage::FiledIn(
            files[..2]
                .iter()
                .map(|path| (path.clone(), "Kontoauszüge/2026".to_owned()))
                .collect(),
        ),
    );
    compose_message(&mut app, ComposeMessage::AttachFiles(files[2..].to_vec()));
    compose_message(
        &mut app,
        ComposeMessage::FiledIn(vec![(files[2].clone(), "Rechnungen/2026".to_owned())]),
    );
    compose_message(&mut app, ComposeMessage::FromChosen(PRIVAT.to_owned()));
    if recipient {
        compose_message(
            &mut app,
            ComposeMessage::Input(
                ComposeField::To,
                "Steuerbüro Lange <kanzlei@lange-steuer.example>, ".to_owned(),
            ),
        );
    }
    compose_message(
        &mut app,
        ComposeMessage::Input(
            ComposeField::Subject,
            "Kontoauszüge Oktober und November, Hetzner-Rechnung R0023318".to_owned(),
        ),
    );
    compose_message(
        &mut app,
        ComposeMessage::Edited(iced::widget::text_editor::Action::Edit(
            iced::widget::text_editor::Edit::Paste(Arc::new(
                "Guten Tag,\n\nanbei wie besprochen die Kontoauszüge der Sparkasse für Oktober und November und die Hetzner-Rechnung R0023318 vom 21.11. für die Buchhaltung.\n\nViele Grüße".to_owned(),
            )),
        )),
    );
    show_rechnungen(&mut app, PanelSide::Right);
    mark_the_hetzner_invoice(&mut app, None);
    app
}

/// The Hetzner invoice is marked in the right panel, whose Hermes column shows every file filed and
/// received by mail; `went_to` is who the invoice has been sent to since.
pub(in crate::app) fn mark_the_hetzner_invoice(app: &mut App, went_to: Option<&str>) {
    use crate::app::tests::support::acceptance_c::{came_from, show_hermes_column};
    const HETZNER_INVOICE: &str = "2026-11-21 Hetzner Rechnung R0023318.pdf";
    let panel = app.panel_mut(PanelSide::Right);
    if let Some(at) = panel
        .entries
        .iter()
        .position(|entry| entry.name == HETZNER_INVOICE)
    {
        panel.selected = at;
        let path = panel.entries[at].path.clone();
        if !panel.selection.is_tagged(&path) {
            panel.selection.toggle(&path);
        }
    }
    show_hermes_column(app, PanelSide::Right, |entry| {
        if entry.name == HETZNER_INVOICE {
            came_from("Hetzner", went_to)
        } else {
            came_from("Telekom", None)
        }
    });
}

#[tokio::test]
async fn compose_the_form_with_three_attachments() {
    let folder = tempfile::tempdir().unwrap();
    let app = compose_app(folder.path());
    matches_snapshot(&app, "acceptance_b_compose_de");
}

#[tokio::test]
async fn compose_the_sender_menu_is_open() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = compose_app(folder.path());
    compose_message(&mut app, ncrs_mail_view::ComposeMessage::ToggleFrom);
    matches_snapshot(&app, "acceptance_b_compose_from_de");
}

#[tokio::test]
async fn compose_the_address_proposals() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = compose_app_to(folder.path(), false);
    compose_message(
        &mut app,
        ncrs_mail_view::ComposeMessage::Input(ncrs_mail_view::ComposeField::To, "Steu".to_owned()),
    );
    feed(&mut app, Job::Suggest("Steu".to_owned()));
    matches_snapshot(&app, "acceptance_b_compose_to_de");
}

#[tokio::test]
async fn compose_the_question_whether_to_keep_the_draft() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = compose_app(folder.path());
    drop(app.update_mail(MailMessage::key(PageKey::Escape)));
    matches_snapshot(&app, "acceptance_b_compose_ask_de");
}

#[tokio::test]
async fn search_nothing_found() {
    let mut app = german_app();
    app.home = PathBuf::from("/Users/marc");
    app.mail_source = Some(Arc::new(search_source()));
    app.mail = Some(ncrs_mail_view::State::new(
        Scope::Folder {
            account: PRIVAT.to_owned(),
            folder: RECHNUNGEN.to_owned(),
        },
        Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Right;
    app.panels.active = PanelSide::Right;
    app.publish_key_state();
    feed(&mut app, Job::Boxes);
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, list);
    board_accounts(&mut app);
    app.panels.active = PanelSide::Left;
    drop(app.update(Message::OpenSearch));
    app.search.view = Some(board_search_no_hits(&app.home));
    matches_snapshot(&app, "acceptance_b_search_no_hits_de");
}
