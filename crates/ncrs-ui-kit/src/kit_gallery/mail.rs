//! The building blocks of the mail screens: the mail list, the head of a
//! mail, the segment choice, the address field, the stage dots, the evidence
//! bar and the head of a sending form.

use iced::widget::{column, row, Column};
use iced::{Element, Size};
use ncrs_core::Selection;
use ncrs_i18n::Language;

use super::matches_picture;
use crate::file_row::RowClick;
use crate::hermes_state::HermesFileState;
use crate::kit::{self, Tone};
use crate::mail_kit::{
    address_field, evidence_bar, mail_header, mail_row, segment_choice, send_progress_header,
    stage_dots, AddressField, EvidenceLevel, MailFact, MailHeader, MailMarks, MailRow,
    MailRowState, SegmentChoice, SegmentOption, SendPhase, SendProgress, Suggestion,
};
use crate::palette::{Palette, ThemePreset};
use crate::theme::spacing;

type Cell<'a> = Element<'a, ()>;

fn palette() -> Palette {
    ThemePreset::Dracula.palette()
}

const SENDERS: [&str; 6] = [
    "Stadtwerke Nord",
    "Steuerbüro Lange",
    "Dr. Albers Praxis",
    "Deutsche Bahn Fahrkarten-Service",
    "Hausverwaltung Müller & Söhne",
    "Sparkasse Hamburg",
];
const SUBJECTS: [&str; 6] = [
    "Ihre Abschlagsrechnung Dezember",
    "Unterlagen für die Steuererklärung 2025: bitte um Rückmeldung bis Freitag",
    "Terminbestätigung Vorsorgeuntersuchung",
    "Ihre Buchung Hamburg – München, Hin- und Rückfahrt mit Sitzplatzreservierung",
    "Betriebskostenabrechnung für Wohnung Ölmühlenweg 12",
    "Kontoauszug Oktober",
];
const ACCOUNTS: [&str; 3] = ["Privat", "Gmail", "Firma"];
const DETAILS: [&str; 4] = [
    "Eingeordnet 14:02 automatisch · Regel Stadtwerke Nord → ~/Documents/Rechnungen/2026",
    "Wird gleich abgelegt · Regel Telekom → ~/Documents/Rechnungen/2026",
    "Wartet auf dich: passt in zwei Ziele",
    "Noch nicht gelesen",
];
const STATES: [HermesFileState; 4] = [
    HermesFileState::Filed,
    HermesFileState::Planned,
    HermesFileState::Inquiry,
    HermesFileState::Unread,
];

#[test]
fn the_mail_list_looks_the_same() {
    let p = palette();
    let rows: Vec<Cell<'_>> = (0..30)
        .map(|place| {
            let state = match place {
                24 | 25 => MailRowState::Stale,
                26 => MailRowState::Deleted,
                _ => MailRowState::Normal,
            };
            mail_row(
                MailRow {
                    marks: MailMarks {
                        unread: place % 3 == 0,
                        answered: place % 5 == 1,
                        attachments: if place % 4 == 2 {
                            1 + place as u32 % 3
                        } else {
                            0
                        },
                    },
                    sender: SENDERS[place % SENDERS.len()],
                    subject: SUBJECTS[(place * 5) % SUBJECTS.len()],
                    account: ACCOUNTS[place % ACCOUNTS.len()],
                    date: if place % 2 == 0 {
                        "27.11. 14:01"
                    } else {
                        "26.11. 09:12"
                    },
                    detail: DETAILS[place % DETAILS.len()],
                    state_note: "",
                    stand: "",
                    status: (place != 7).then(|| STATES[place % STATES.len()]),
                    state,
                    mark: Selection {
                        cursor: place == 2,
                        tagged: place == 5 || place == 6,
                    },
                    lang: Language::German,
                },
                true,
                &p,
                |_: RowClick| (),
            )
        })
        .collect();
    matches_picture(
        "mail-list",
        Size::new(1400.0, 1360.0),
        Column::with_children(rows).into(),
    );
}

#[test]
fn the_head_of_a_mail_looks_the_same() {
    let p = palette();
    let attachment = |name: &str, size: &str| -> Cell<'_> {
        row![
            kit::file_name(name.to_owned(), &p),
            kit::dim(size.to_owned(), &p)
        ]
        .spacing(spacing::XL)
        .into()
    };
    let head = mail_header(
        MailHeader {
            subject: "Unterlagen für die Steuererklärung 2025: bitte um Rückmeldung bis Freitag, damit wir die Frist am 31.12. einhalten",
            facts: vec![
                MailFact { label: "Von", value: "Steuerbüro Lange <kanzlei@lange-steuer.example>", chip: "" },
                MailFact { label: "An", value: "rechnungen@firma.example", chip: "" },
                MailFact { label: "Datum", value: "Fr 27.11.2026, 14:01", chip: "" },
                MailFact { label: "Konto", value: "Firma › Posteingang", chip: "" },
            ],
            attachments_title: "Anhänge (3)",
            attachments: vec![
                attachment("2026-10-22 Sparkasse Kontoauszug Oktober.pdf", "398 KB"),
                attachment("2026-11-22 Sparkasse Kontoauszug November.pdf", "402 KB"),
                attachment("Vollmacht_Müller.pdf", "650 KB"),
            ],
        },
        &p,
    );
    matches_picture("mail-header", Size::new(900.0, 260.0), head);
}

#[test]
fn the_segment_choice_and_the_address_field_look_the_same() {
    let p = palette();
    let origin = segment_choice(
        SegmentChoice {
            title: "Herkunft",
            options: vec![
                SegmentOption {
                    label: "Alle",
                    count: Some(31),
                    on_press: (),
                },
                SegmentOption {
                    label: "Dateien",
                    count: Some(12),
                    on_press: (),
                },
                SegmentOption {
                    label: "Mails",
                    count: Some(19),
                    on_press: (),
                },
            ],
            selected: 2,
            key_hint: Some("⌥←→"),
            focused: false,
        },
        &p,
    );
    let focused = segment_choice(
        SegmentChoice {
            title: "Zeitraum",
            options: vec![
                SegmentOption {
                    label: "6 Monate",
                    count: None,
                    on_press: (),
                },
                SegmentOption {
                    label: "1 Jahr",
                    count: None,
                    on_press: (),
                },
                SegmentOption {
                    label: "Alles",
                    count: None,
                    on_press: (),
                },
            ],
            selected: 1,
            key_hint: None,
            focused: true,
        },
        &p,
    );
    let to = address_field(
        AddressField {
            label: "An",
            placeholder: "Empfänger",
            value: "Steuer",
            id: iced::widget::Id::new("mail-gallery-to"),
            suggestions: vec![
                Suggestion {
                    name: "Steuerbüro Lange <kanzlei@lange-steuer.example>",
                    detail: "14 Mails",
                },
                Suggestion {
                    name: "Steuerberater Öztürk <info@oeztuerk.example>",
                    detail: "3 Mails",
                },
                Suggestion {
                    name: "Steuer-ID Service <noreply@bzst.example>",
                    detail: "1 Mail",
                },
            ],
            chosen: Some(0),
            on_input: Some(Box::new(|_| ())),
            on_submit: (),
            on_pick: Box::new(|_| ()),
        },
        &p,
    );
    let content = column![origin, focused, to]
        .spacing(spacing::XL)
        .padding(spacing::XXL);
    matches_picture(
        "mail-choice-address",
        Size::new(900.0, 300.0),
        content.into(),
    );
}

#[test]
fn the_stages_the_evidence_and_the_sending_head_look_the_same() {
    let p = palette();
    let stages = column![
        stage_dots(0, 3, "Vorschlag", &p),
        stage_dots(2, 3, "OK 2 von 3", &p),
        stage_dots(3, 3, "automatisch", &p),
    ]
    .spacing(spacing::M);
    let evidence = column![
        evidence_bar(48, 50, EvidenceLevel::Sure, "48 von 50 · 96 %", &p),
        evidence_bar(31, 40, EvidenceLevel::Check, "31 von 40 · 78 %", &p),
        evidence_bar(4, 12, EvidenceLevel::Unsure, "4 von 12 · 33 %", &p),
    ]
    .spacing(spacing::M);
    let sending = |phase,
                   title,
                   detail: Option<&'static str>,
                   actions: Vec<Cell<'static>>|
     -> Cell<'static> {
        send_progress_header(
            SendProgress {
                phase,
                title,
                detail,
                actions,
            },
            &p,
        )
    };
    let heads = column![
        sending(
            SendPhase::Sending {
                fraction: 0.48,
                angle: 0.0
            },
            "Wird gesendet · 412 von 861 KB",
            None,
            vec![],
        ),
        sending(
            SendPhase::Sent,
            "Gesendet 14:20",
            Some("an Steuerbüro Lange · 3 Anhänge"),
            vec![kit::button(
                "Gesendete Mail öffnen",
                Some(()),
                Tone::Secondary,
                &p
            )],
        ),
        sending(
            SendPhase::Failed,
            "Nicht gesendet: Anhang zu groß",
            Some("Der Entwurf bleibt in Privat › Entwürfe"),
            vec![kit::button("Erneut senden", Some(()), Tone::Primary, &p)],
        ),
    ]
    .spacing(spacing::M);
    let content = column![row![stages, evidence].spacing(spacing::XXL), heads,]
        .spacing(spacing::XXL)
        .padding(spacing::XXL);
    matches_picture("mail-stages-send", Size::new(900.0, 400.0), content.into());
}
