//! The hit of the search as three lines, as the board "Suchen in Dateien und
//! Mails" draws it: a mail on the cursor, a file that came by mail, a mail
//! that matched in its PDF only, and a mail that is gone from the server.

use iced::widget::{column, row, Column};
use iced::{Element, Size};
use ncrs_core::Selection;

use super::matches_picture;
use crate::file_icon::IconKind;
use crate::file_row::{tag_star, RowClick};
use crate::hermes_state::HermesFileState;
use crate::hit_card::{
    hit_card, hit_card_titles, hit_detail_line, hit_detail_link, hit_ink, HitCard, HitIcon, HitSpan,
};
use crate::palette::{Palette, ThemePreset};

type Cell<'a> = Element<'a, ()>;

const HEIGHT: f32 = 66.0;

fn plain(text: &str) -> HitSpan {
    HitSpan::Plain(text.to_owned())
}

fn card<'a>(
    p: &Palette,
    mark: Selection,
    icon: HitIcon,
    name: &str,
    detail: Cell<'a>,
    facts: Vec<HitSpan>,
    faded: bool,
) -> Cell<'a> {
    hit_card(
        HitCard {
            prefix: tag_star(mark, true, p, HEIGHT, ()),
            icon,
            name: name.to_owned(),
            size: "196 KB".to_owned(),
            changed: "2026-11-27 14:01".to_owned(),
            detail,
            chips: vec!["Rechnung".to_owned(), "Strom".to_owned()],
            facts,
            state: Some(HermesFileState::Filed),
            state_tip: "Abgelegt".to_owned(),
            hermes_column: true,
            came_by_mail: matches!(icon, HitIcon::File(_))
                .then(|| "Kam per Mail von Stadtwerke Nord, 27.11.".to_owned()),
            faded,
            mark,
            height: HEIGHT,
        },
        true,
        p,
        |_: RowClick| (),
    )
}

#[test]
fn the_hits_of_the_search_look_the_same() {
    let p = ThemePreset::Dracula.palette();
    let idle = Selection::default();
    let cursor = Selection {
        cursor: true,
        tagged: false,
    };
    let dim = |text: &str, mark: Selection| hit_detail_line::<()>(text, hit_ink(mark, true, &p));
    let filed = |tail: &str| {
        vec![
            plain("2026-11-27 · 122,00 € · Anhang "),
            HitSpan::Good("Eingeordnet".to_owned()),
            plain(tail),
        ]
    };
    let gone = row![
        hit_detail_line::<()>(
            "Mail · Privat › Rechnungen · Stadtwerke Nord · gelöscht 12.03.2026 ·",
            p.dim_text
        ),
        hit_detail_link("Gespeicherten Text lesen", (), &p),
    ]
    .spacing(6.0);
    let rows: Vec<Cell<'_>> = vec![
        hit_card_titles("Name", "Größe", "Geändert", Some("Hermes"), &p),
        card(
            &p,
            cursor,
            HitIcon::Mail,
            "Ihre Abschlagsrechnung Dezember",
            dim("Mail · Privat › Rechnungen · Stadtwerke Nord", cursor),
            filed(
                " → ~/Documents/Rechnungen/2026/2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
            ),
            false,
        ),
        card(
            &p,
            idle,
            HitIcon::File(IconKind::Pdf),
            "2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
            dim("Documents/Rechnungen/2026", idle),
            vec![plain(
                "2026-11-27 · 122,00 € · Kam per Mail von Stadtwerke Nord, 27.11.",
            )],
            false,
        ),
        card(
            &p,
            idle,
            HitIcon::Mail,
            "Preisanpassung zum 01.11.2026",
            dim("Mail · Privat › Verträge · Stadtwerke Nord", idle),
            vec![
                plain("im Anhang Preisblatt_2026-11.pdf: „neuer "),
                HitSpan::Match("Abschlag".to_owned()),
                plain(" ab November 122,00 €“ · Anhang "),
                HitSpan::Good("Eingeordnet".to_owned()),
                plain(" → ~/Documents/Verträge/2026"),
            ],
            false,
        ),
        card(
            &p,
            idle,
            HitIcon::Mail,
            "Ihre Abschlagsrechnung Dezember",
            gone.into(),
            filed(" → ~/Documents/Rechnungen/2025"),
            true,
        ),
    ];
    matches_picture(
        "search-hits",
        Size::new(1000.0, 330.0),
        column![Column::with_children(rows)].into(),
    );
}
