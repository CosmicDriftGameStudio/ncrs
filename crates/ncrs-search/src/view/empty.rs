//! What the empty result area adds when filters are chosen.

use iced::Element;

use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::kit;
use ncrs_ui_kit::palette::Palette;

use crate::message::SearchMessage;
use crate::view_state::SearchView;

/// The chosen filter values in one line, `None` while no filter is chosen.
pub(in crate::view) fn chosen_values(search: &SearchView) -> Option<String> {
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
    chosen_values(search)?;
    Some(kit::small_button(
        lang.text(Msg::SearchRemoveFilters),
        Some(SearchMessage::ClearFilters),
        kit::Tone::Secondary,
        palette,
    ))
}
