//! What the empty result area adds when filters are chosen.

use iced::widget::{row, text};
use iced::{alignment, Element};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::kit;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::message::SearchMessage;
use crate::view_state::SearchView;

/// The chosen filter values in one line, `None` while no filter is chosen.
fn chosen_values(search: &SearchView) -> Option<String> {
    let filters = search.filters.as_ref().filter(|_| search.is_filtered())?;
    let chosen = filters.selection();
    let values: Vec<String> = chosen
        .year
        .map(|year| year.to_string())
        .into_iter()
        .chain(chosen.sender.clone())
        .chain(chosen.recipient.clone())
        .chain(chosen.kind.clone())
        .chain(chosen.tags.iter().cloned())
        .collect();
    Some(values.join(", "))
}

/// The line that names the chosen filters and takes them all away.
pub(in crate::view) fn filters_line<'a>(
    search: &SearchView,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, SearchMessage>> {
    if search.running {
        return None;
    }
    let values = chosen_values(search)?;
    Some(
        row![
            text(fill_template(
                lang.text(Msg::SearchActiveFilters),
                &[("{values}", &values)],
            ))
            .size(font_size::ROW)
            .color(palette.dim_text),
            kit::text_link(
                lang.text(Msg::SearchRemoveFilters),
                SearchMessage::ClearFilters,
                palette,
            ),
        ]
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .into(),
    )
}
