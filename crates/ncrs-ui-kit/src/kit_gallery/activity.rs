//! The rows of the activity page: runs of the journal, mails of a run with their two lines, a
//! question under a row and the stage of the rules.

use iced::widget::Column;
use iced::{Element, Size};

use super::matches_picture;
use crate::activity_rows::{
    inline_question, mail_run_row, run_row, ChipTone, InlineQuestion, MailRunOutcome, MailRunRow,
    QuestionTone, RunRow,
};
use crate::kit::{self, Tone};
use crate::palette::{Palette, ThemePreset};
use crate::setting_rows::RowButton;
use crate::stage_row::{stage_row, NoteInk, StageControl, StageCounter, StageRow};

fn palette() -> Palette {
    ThemePreset::Dracula.palette()
}

fn buttons(labels: &[&str]) -> Vec<RowButton<()>> {
    labels
        .iter()
        .map(|label| RowButton::new(*label, Some(()), Tone::Secondary))
        .collect()
}

#[test]
fn the_runs_and_mails_of_the_journal_look_the_same() {
    let p = palette();
    let run =
        |open: bool, title: &str, chip: Option<(&str, ChipTone)>, detail: &str, count: &str| {
            run_row(
                RunRow {
                    is_open: open,
                    on_fold: Some(()),
                    title: title.to_owned(),
                    fold_tip: "Dateien zeigen".to_owned(),
                    chip: chip.map(|(word, tone)| (word.to_owned(), tone)),
                    detail: detail.to_owned(),
                    count: count.to_owned(),
                    buttons: buttons(&["Rückgängig"]),
                },
                &p,
            )
            .control
        };
    let mail = |heading: &str, account: &str, outcome: MailRunOutcome, labels: &[&str]| {
        mail_run_row(
            MailRunRow {
                heading: heading.to_owned(),
                account: account.to_owned(),
                outcome,
                buttons: buttons(labels),
            },
            &p,
        )
        .control
    };
    let rows: Vec<Element<'_, ()>> = vec![
        run(
            true,
            "Einsortiert",
            Some(("automatisch", ChipTone::Success)),
            "Regel Stadtwerke Nord  Heute 14:02",
            "1 Mail · 1 Datei",
        ),
        mail(
            "Stadtwerke Nord  ·  Ihre Abschlagsrechnung Dezember",
            "Privat",
            MailRunOutcome::Filed {
                word: "Eingeordnet".to_owned(),
                details: vec![
                    "PDF ~/Documents/Rechnungen/2026/2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf".to_owned(),
                    "Mail nach Privat › Rechnungen".to_owned(),
                ],
            },
            &["Mail zeigen", "Datei zeigen", "Rückgängig"],
        ),
        run(
            false,
            "Einsortiert",
            Some(("mit OK", ChipTone::Plain)),
            "Plan Alle Posteingänge  25.11. 18:40",
            "4 Mails · 4 Dateien",
        ),
        run(false, "Im Chat ausgeführt", None, "„Fotos 2026 nach Monaten“  Gestern 20:15", "46 Dateien"),
        mail(
            "Telekom  ·  Auftragsbestätigung MagentaZuhause",
            "Privat",
            MailRunOutcome::TakenBack {
                text: "rückgängig gemacht 14:18 · PDF 2026-11-25 Telekom Auftragsbestätigung.pdf im Papierkorb · Mail in Privat › Posteingang".to_owned(),
            },
            &["Mail zeigen"],
        ),
    ];
    matches_picture(
        "activity-journal-rows",
        Size::new(1000.0, 260.0),
        Column::with_children(rows).spacing(2.0).into(),
    );
}

#[test]
fn the_question_under_a_row_looks_the_same() {
    let p = palette();
    let question = InlineQuestion {
        tone: QuestionTone::Warning,
        title: "Regel Telekom: zurück auf „mit OK“?".to_owned(),
        detail: Some("Sie hat eine Auftragsbestätigung als Rechnung abgelegt.".to_owned()),
        fine_print: Vec::new(),
        lines: Vec::new(),
        head_link: None,
        note: Some("Bis du wählst, läuft sie weiter.".to_owned()),
        buttons: vec![
            kit::enter_button("Zurück auf „mit OK“", Some(()), Tone::Primary, &p),
            kit::button("Ändern…", Some(()), Tone::Secondary, &p),
            kit::button("So lassen", Some(()), Tone::Secondary, &p),
        ],
    };
    let popover = InlineQuestion {
        tone: QuestionTone::Accent,
        title: "Lauf rückgängig machen?".to_owned(),
        detail: Some("Einsortiert · mit OK · 25.11. 18:40 · 4 Mails".to_owned()),
        fine_print: Vec::new(),
        lines: vec![
            "4 Mails gehen zurück nach Privat › Posteingang und Gmail › Posteingang, 4 PDFs in den Papierkorb.".to_owned(),
        ],
        head_link: None,
        note: None,
        buttons: vec![
            kit::button("Abbrechen", Some(()), Tone::Secondary, &p),
            kit::enter_button("Rückgängig", Some(()), Tone::Primary, &p),
        ],
    };
    matches_picture(
        "activity-inline-question",
        Size::new(900.0, 220.0),
        Column::with_children(vec![
            inline_question(question, &p),
            inline_question(popover, &p),
        ])
        .spacing(8.0)
        .into(),
    );
}

#[test]
fn the_stage_of_the_rules_looks_the_same() {
    let p = palette();
    let control = |automatic: bool, with_ok: bool, counter: Option<(usize, &str)>| StageControl {
        with_ok_label: "mit OK",
        automatic_label: "automatisch",
        automatic_is_on: automatic,
        on_with_ok: with_ok.then_some(()),
        on_automatic: (!automatic).then_some(()),
        counter: counter.map(|(done, label)| StageCounter {
            label: label.to_owned(),
            done,
            of: 3,
        }),
    };
    let rule = |name: &str,
                account: &str,
                stage_control: StageControl<'static, ()>,
                trailing: Option<(&str, NoteInk)>,
                explanation: &str,
                ink: NoteInk,
                locked: bool| {
        stage_row(
            StageRow {
                name: name.to_owned(),
                account: Some(account.to_owned()),
                control: stage_control,
                trailing: trailing.map(|(note, note_ink)| (note.to_owned(), note_ink)),
                back_to_ok: None,
                explanation: explanation.to_owned(),
                explanation_ink: ink,
                is_locked: locked,
            },
            Vec::new(),
            &p,
        )
        .control
    };
    let rows: Vec<Element<'_, ()>> = vec![
        rule(
            "Stadtwerke Nord",
            "Privat",
            control(true, true, None),
            Some(("48 Treffer", NoteInk::Dim)),
            "seit 06.11. automatisch · 0 rückgängig",
            NoteInk::Dim,
            false,
        ),
        rule(
            "Telekom",
            "Privat",
            control(true, true, None),
            Some(("1 rückgängig", NoteInk::Warning)),
            "25.11. Auftragsbestätigung als Rechnung abgelegt · Frage offen",
            NoteInk::Warning,
            false,
        ),
        rule(
            "Vodafone",
            "Privat",
            control(false, false, Some((2, "OK 2 von 3"))),
            None,
            "nach dem nächsten OK ohne Änderung fragt ncrs",
            NoteInk::Dim,
            false,
        ),
        rule(
            "Meyer Rechnungen",
            "Firma",
            control(false, false, None),
            Some(("Passwort abgelehnt", NoteInk::Error)),
            "automatisch gesperrt: Regel Mahnungen passt auf dieselbe Mail",
            NoteInk::Dim,
            true,
        ),
    ];
    matches_picture(
        "activity-stage-rows",
        Size::new(560.0, 240.0),
        Column::with_children(rows).spacing(6.0).into(),
    );
}
