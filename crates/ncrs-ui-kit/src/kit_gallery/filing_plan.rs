//! The blocks of the filing plan: the plan row with its target line, the card that can be hidden,
//! the alert bar, the choice block and the legend of the tree.

use iced::widget::column;
use iced::{Element, Size};
use ncrs_core::Selection;

use super::matches_picture;
use crate::alert_bar::alert_bar;
use crate::choice_block::{choice_block, ChoiceOption};
use crate::file_row::RowClick;
use crate::hermes_state::HermesFileState;
use crate::info_card::{card_text, explain_link, info_card_closable, CardClose};
use crate::mail_kit::{plan_mail_row, MailMarks, PlanInk, PlanMailRow};
use crate::palette::{Palette, ThemePreset};
use crate::theme::spacing;
use crate::tree_list::{
    tree_legend, tree_row, TreeRow, SIGN_NEW, SIGN_OF_THE_MAIL, SIGN_OLD_NAME, SIGN_SAME_CONTENT,
    SIGN_WAITING,
};

type Cell<'a> = Element<'a, ()>;

fn palette() -> Palette {
    ThemePreset::Dracula.palette()
}

fn mail<'a>(
    what: &str,
    ink: PlanInk,
    state: HermesFileState,
    mark: Selection,
    active: bool,
    second_attachment: bool,
    p: &Palette,
) -> Cell<'a> {
    plan_mail_row(
        PlanMailRow {
            marks: MailMarks {
                unread: false,
                answered: false,
                attachments: 1,
            },
            account: "Privat".to_owned(),
            sender: "HUK-Coburg".to_owned(),
            subject: "Kfz-Versicherung: neue Beitr\u{e4}ge".to_owned(),
            what: what.to_owned(),
            what_ink: ink,
            ok: "OK 1 von 3".to_owned(),
            ok_tip: String::new(),
            date: "23.11.".to_owned(),
            status: state,
            recognised: "Erkannt: Beitrags\u{e4}nderung Kfz \u{b7} Mail nach Privat \u{203a} Vertr\u{e4}ge \u{b7} Regel HUK-Coburg"
                .to_owned(),
            name_extra: if second_attachment {
                "2. Anhang Rechnung_DB.pdf geht wie geplant nach Z1 Rechnungen".to_owned()
            } else {
                String::new()
            },
            extra: Vec::new(),
            candidates: Vec::new(),
            actions: Vec::new(),
            left_alone: false,
            mark,
        },
        active,
        p,
        |_: RowClick| (),
    )
}

#[test]
fn the_plan_row_shows_the_whole_target_and_a_waiting_row_in_light_text() {
    let p = palette();
    let none = Selection::default();
    let rows: Cell<'_> = column![
        mail(
            "\u{2192} Z3 Versicherung \u{203a} 2026-11-23 HUK-Coburg Kfz-Versicherung Beitr\u{e4}ge.pdf",
            PlanInk::New,
            HermesFileState::Planned,
            none,
            true,
            true,
            &p
        ),
        mail(
            "? Name schon vergeben: Z5 Reisen \u{203a} 2026 \u{203a} 2026-11-27 Deutsche Bahn Fahrkarte Hamburg-Berlin.pdf",
            PlanInk::Warn,
            HermesFileState::Inquiry,
            none,
            true,
            false,
            &p
        ),
    ]
    .into();
    matches_picture("plan-mail-rows", Size::new(900.0, 230.0), rows);
}

#[test]
fn the_cursor_of_a_panel_without_focus_is_only_a_frame() {
    let p = palette();
    let rows: Cell<'_> = column![
        mail(
            "\u{2192} Z3 Versicherung \u{203a} 2026-11-23 HUK-Coburg Kfz-Versicherung Beitr\u{e4}ge.pdf",
            PlanInk::New,
            HermesFileState::Planned,
            Selection {
                tagged: false,
                cursor: true
            },
            false,
            false,
            &p
        ),
        mail(
            "\u{2192} Z3 Versicherung \u{203a} 2026-11-23 HUK-Coburg Kfz-Versicherung Beitr\u{e4}ge.pdf",
            PlanInk::New,
            HermesFileState::Planned,
            Selection {
                tagged: false,
                cursor: true
            },
            true,
            false,
            &p
        ),
    ]
    .into();
    matches_picture("plan-cursor-without-focus", Size::new(900.0, 170.0), rows);
}

#[test]
fn the_card_hides_itself_and_the_explain_link_brings_it_back() {
    let p = palette();
    let card: Cell<'_> = info_card_closable(
        "Einsortieren",
        CardClose {
            label: "Ausblenden".to_owned(),
            on_press: (),
        },
        vec![card_text(
            "Hermes legt die Anh\u{e4}nge als Datei in ein Ziel und verschiebt die Mail danach.",
            &p,
        )],
        &p,
    );
    let page: Cell<'_> = column![explain_link("Erkl\u{e4}rung", (), &p), card]
        .spacing(spacing::M)
        .into();
    matches_picture("closable-card", Size::new(700.0, 160.0), page);
}

#[test]
fn the_alert_bar_has_a_button_for_the_way_out() {
    let p = palette();
    let bar: Cell<'_> = alert_bar(
        "Postfach Firma: Passwort abgelehnt seit 13:58. Mails aus Firma bleiben liegen.",
        "Konten \u{f6}ffnen",
        (),
        &p,
    );
    matches_picture("alert-bar", Size::new(900.0, 60.0), bar);
}

#[test]
fn the_choice_block_numbers_its_options_and_one_can_be_red() {
    let p = palette();
    let option = |key, label: &str, detail: &str, danger, marked| ChoiceOption {
        key,
        label: label.to_owned(),
        detail: detail.to_owned(),
        danger,
        marked,
        on_press: (),
    };
    let block: Cell<'_> = choice_block(
        "Name schon vergeben",
        "ohne Wahl bleibt die Mail liegen",
        vec![
            option(
                "1",
                "Mit Zusatz ablegen: \u{2026} (2).pdf",
                "Beide Dateien bleiben, die neue bekommt einen Zusatz.",
                false,
                false,
            ),
            option(
                "2",
                "Ersetzen, alte in den Papierkorb",
                "R\u{fc}ckg\u{e4}ngig in Aktivit\u{e4}t holt die alte zur\u{fc}ck.",
                true,
                false,
            ),
            option(
                "3",
                "liegen lassen",
                "Kommt im n\u{e4}chsten Plan wieder.",
                false,
                true,
            ),
        ],
        32.0,
        &p,
    );
    matches_picture("choice-block", Size::new(900.0, 210.0), block);
}

#[test]
fn the_tree_legend_names_every_sign_and_the_signs_stand_in_the_tree() {
    let p = palette();
    let legend: Cell<'_> = tree_legend(
        &[
            (SIGN_NEW, "kommt neu dazu"),
            (SIGN_SAME_CONTENT, "schon da, gleicher Inhalt"),
            (SIGN_OLD_NAME, "so hie\u{df} sie vorher"),
            (SIGN_WAITING, "wartet auf dich"),
            (SIGN_OF_THE_MAIL, "geh\u{f6}rt zur Mail am Balken"),
        ],
        &p,
    );
    let leaf = |lead: &str, label: &str, trail: &str, dim: bool| -> Cell<'_> {
        tree_row(
            TreeRow {
                depth: 1,
                open: None,
                label: label.to_owned(),
                chosen: false,
                dim,
                lead: Some((lead.to_owned(), p.text)),
                trail: vec![(trail.to_owned(), p.dim_text)],
                on_press: (),
            },
            &p,
        )
    };
    let tree: Cell<'_> = column![
        legend,
        leaf(
            SIGN_NEW,
            "2026-11-27 Hetzner Rechnung R0023402.pdf",
            "\u{2190} R0023402.pdf",
            false
        ),
        leaf(
            SIGN_SAME_CONTENT,
            "2026-11-20 Allianz Beitragsrechnung.pdf",
            "",
            true
        ),
        leaf(
            SIGN_WAITING,
            "2026-11-27 Deutsche Bahn Fahrkarte Hamburg-Berlin.pdf",
            "\u{25c2} liegt schon da, anderer Inhalt",
            false
        ),
    ]
    .spacing(spacing::XS)
    .into();
    matches_picture("tree-legend", Size::new(820.0, 130.0), tree);
}
