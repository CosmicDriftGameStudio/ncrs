//! The keys the function key bar names while the search has the keyboard.

use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};

use crate::state::Search;
use crate::view_state::{EmptyFix, SearchField, SearchView};

impl Search {
    /// Only the keys that work now; the way out is last.
    pub fn status_keys(&self, lang: Language) -> Vec<KeyHint> {
        let Some(view) = self.view.as_ref() else {
            return Vec::new();
        };
        let next_area = (
            lang.text(Msg::SpaceKeyNameTab).to_owned(),
            Msg::SpaceKeyNextArea,
        );
        if let Some(mut hints) = keys_over_the_list(view.key_mode(), None, lang) {
            // Without a hit there is no list to go to, only the green button of the box.
            if view.invalid_regex().is_some() || view.is_empty_result() {
                hints.retain(|(_, does)| *does == Msg::SpaceKeyBack);
                if view.empty_fix().is_some() {
                    hints.insert(0, ("\u{21b5}".to_owned(), Msg::SearchKeyToButtons));
                }
            }
            hints.insert(hints.len().saturating_sub(1), next_area);
            return hints;
        }
        if view.focused == SearchField::Origin {
            return vec![
                ("\u{2190}\u{2192}".to_owned(), Msg::SpaceKeyChoose),
                ("\u{21b5}".to_owned(), Msg::SettingsKeyHandleBack),
                next_area,
                (escape(lang), Msg::SpaceKeyBack),
            ];
        }
        hit_keys(view, lang)
    }
}

fn escape(lang: Language) -> String {
    lang.text(Msg::SpaceKeyNameEscape).to_owned()
}

fn hit_keys(view: &SearchView, lang: Language) -> Vec<KeyHint> {
    let on_a_file = view.cursor_target().is_some();
    let leaves = if view.escape_folds_more() {
        Msg::SpaceKeyBack
    } else {
        Msg::SplitterEscapeCloses
    };
    // Enter presses the green button of an empty result, else it opens the row of the cursor.
    let enter = view
        .empty_fix()
        .map(|fix| match fix {
            EmptyFix::SearchLiterally => Msg::SearchEmptyRegexOff,
            EmptyFix::DropFacet(_) | EmptyFix::DropAllFilters => Msg::SearchRemoveFilters,
        })
        .or_else(|| view.cursor.map(|_| Msg::SearchHintShowInOther));
    [
        on_a_file.then(|| {
            let space = lang.text(Msg::MailViewHintSpaceKey);
            (space.to_owned(), Msg::MailViewHintMark)
        }),
        enter.map(|does| ("\u{21b5}".to_owned(), does)),
        Some(("/".to_owned(), Msg::SpaceKeySearch)),
        on_a_file.then(|| (format::menu_key_label().to_owned(), Msg::MailViewHintMenu)),
        Some((
            lang.text(Msg::SpaceKeyNameTab).to_owned(),
            Msg::MailViewHintOtherPanel,
        )),
        Some((escape(lang), leaves)),
    ]
    .into_iter()
    .flatten()
    .collect()
}
