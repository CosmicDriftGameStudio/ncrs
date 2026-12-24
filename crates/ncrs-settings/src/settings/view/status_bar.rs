use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::status_keys::keys_over_the_list;

use super::*;
use crate::focus::Area;

/// Keys and what they do, in the language of the window.
type Keys = Vec<(String, String)>;

const UP_DOWN: &str = "\u{2191}\u{2193}";
const LEFT_RIGHT: &str = "\u{2190}\u{2192}";
const ENTER: &str = "\u{21b5}";
const REMOVE: &str = if cfg!(target_os = "macos") {
    "\u{232b}"
} else {
    "Backspace"
};
const SAVE: &str = if cfg!(target_os = "macos") {
    "\u{2318}\u{21b5}"
} else {
    "Ctrl+\u{21b5}"
};
const FIND: &str = "/";

pub fn status_bar<'a>(bar: &StatusBar<'a>) -> Element<'a, Message> {
    let lang = bar.lang;
    let said = bar
        .failure
        .map(PageStatusLine::Failure)
        .or_else(|| bar.notice.map(PageStatusLine::Notice));
    let (place, key_texts) = if said.is_some() {
        Default::default()
    } else {
        key_line(bar)
    };
    let keys: Vec<(&str, &str)> = key_texts
        .iter()
        .map(|(key, does)| (key.as_str(), does.as_str()))
        .collect();
    let line = said.unwrap_or(if place.is_empty() {
        PageStatusLine::Keys(&keys)
    } else {
        PageStatusLine::PlaceKeys(&place, &keys)
    });
    let documents = bar.read_errors_documents.map(|count| {
        fill_template(
            lang.text(Msg::ReadErrorsStatusIndex),
            &[("{documents}", &ncrs_ui_kit::format::grouped(count, lang))],
        )
    });
    let changed = (bar.state.changed > 0).then(|| {
        fill_template(
            lang.text(if bar.state.changed == 1 {
                Msg::SettingsStatusChangedOne
            } else {
                Msg::SettingsStatusChanged
            }),
            &[("{count}", &bar.state.changed.to_string())],
        )
    });
    let right = [
        documents,
        bar.accounts_count
            .map(|(mailboxes, servers)| accounts_summary(mailboxes, servers, lang)),
        changed,
        bar.space_free.clone(),
        bar.mail_sync.clone(),
        bar.page_keys
            .is_some()
            .then(|| lang.text(Msg::SettingsStatusHint).to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" \u{b7} ");
    page_status_bar_with_trouble(
        PageStatusBar {
            mode: lang.text(Msg::SettingsMode),
            line,
            right: (!right.is_empty()).then_some(right.as_str()),
        },
        DiskWarning::of(bar.disk_warning, lang, Message::AskWhyDiskFull)
            .map(|warning| warning.with_key(bar.space_key)),
        bar.mail_trouble.as_deref(),
        bar.palette,
    )
}

/// What stands in front of the keys, empty for nothing, and the keys.
pub(in crate::settings::view) fn key_line(bar: &StatusBar<'_>) -> (String, Keys) {
    let (state, lang) = (bar.state, bar.lang);
    let mode = state.key_mode();
    if mode == KeyMode::Text {
        return (String::new(), mailbox_dialog_keys(lang));
    }
    let handle = (state.focus.area == Area::Bar).then_some(Axis::Columns);
    if let Some(hints) = keys_over_the_list(mode, handle, lang) {
        return (String::new(), in_words(hints, lang));
    }
    let hermes = hermes_place(state.feature, lang);
    let place = hermes
        .clone()
        .unwrap_or_else(|| lang.text(Msg::SettingsStatusHint).to_owned());
    if let (Some(LookKeys::NoRows { pages_found }), false) = (&bar.look_keys, bar.config_broken) {
        return (place, page_list_keys(state, *pages_found, false, lang));
    }
    if bar.page_keys == Some(PageKeys::ReportDialog) {
        return (place_of(state.feature, lang), report_dialog_keys(lang));
    }
    if let Some(hints) = &bar.page_hints {
        return (hermes.unwrap_or_default(), in_words(hints.clone(), lang));
    }
    if let Some(keys) = bar
        .look_keys
        .as_ref()
        .and_then(|row| appearance_keys(row, state, lang))
    {
        return (place, keys);
    }
    if bar.config_broken {
        return (String::new(), broken_config_keys(state, lang));
    }
    if state.feature == SettingsFeature::Space {
        return (String::new(), space_keys(state, lang));
    }
    if bar.accounts_count.is_some() {
        return (String::new(), accounts_keys(state, lang));
    }
    match bar.page_keys {
        Some(PageKeys::IndexSetup) => {
            (place_of(state.feature, lang), index_setup_keys(state, lang))
        }
        _ if state.focus.area == Area::Rows => (
            place,
            row_keys(bar.look_keys.as_ref(), state.focus.field, lang),
        ),
        _ => (place, page_list_keys(state, true, true, lang)),
    }
}

fn in_words(hints: Vec<KeyHint>, lang: Language) -> Keys {
    hints
        .into_iter()
        .map(|(key, does)| (key, lang.text(does).to_owned()))
        .collect()
}

fn named<const COUNT: usize>(hints: [(&str, Msg); COUNT], lang: Language) -> Keys {
    hints
        .into_iter()
        .map(|(key, does)| (key.to_owned(), lang.text(does).to_owned()))
        .collect()
}

/// Escape goes back one step: from the rows to the list, there it clears the search, then it
/// closes the tab.
fn escape(state: &SettingsState) -> Msg {
    if state.focus.area == Area::Rows {
        Msg::SettingsKeyHandleBack
    } else if state.query.is_empty() {
        Msg::SplitterEscapeCloses
    } else {
        Msg::SpaceKeyBack
    }
}

/// `has_pages`: the search leaves a page to choose; `has_rows`: Enter has a row to go to.
fn page_list_keys(state: &SettingsState, has_pages: bool, has_rows: bool, lang: Language) -> Keys {
    let choose = has_pages.then_some((UP_DOWN, Msg::SpaceKeyChoose));
    let open = has_rows.then_some((ENTER, Msg::MonitorHintKeyOpen));
    let always = [
        (FIND, Msg::SpaceKeySearch),
        (lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea),
        (lang.text(Msg::SpaceKeyNameEscape), escape(state)),
    ];
    choose
        .into_iter()
        .chain(open)
        .chain(always)
        .map(|(key, does)| (key.to_owned(), lang.text(does).to_owned()))
        .collect()
}

/// The rows of a page the app fills say nothing about themselves. While `typing` in the field of
/// a row, "/" is text and Tab goes to the next widget.
fn row_keys(row: Option<&LookKeys>, typing: bool, lang: Language) -> Keys {
    let (sideways, enter) = match row {
        Some(LookKeys::Page { sideways, enter }) => (*sideways, *enter),
        _ => (None, Msg::SettingsConfigKeyChangeOpen),
    };
    let mut keys = named([(UP_DOWN, Msg::SettingsLookKeyRow)], lang);
    keys.extend(sideways.map(|does| (LEFT_RIGHT.to_owned(), lang.text(does).to_owned())));
    keys.extend(named([(ENTER, enter)], lang));
    if !typing {
        keys.extend(named(
            [
                (FIND, Msg::SpaceKeySearch),
                (lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea),
            ],
            lang,
        ));
    }
    let back = (
        lang.text(Msg::SpaceKeyNameEscape),
        Msg::SettingsKeyHandleBack,
    );
    keys.extend(named([back], lang));
    keys
}

fn mailbox_dialog_keys(lang: Language) -> Keys {
    named(
        [
            (lang.text(Msg::SpaceKeyNameTab), Msg::MailViewKeyNextField),
            (ENTER, Msg::SettingsAccountsConnect),
            (lang.text(Msg::SpaceKeyNameEscape), Msg::SpaceKeyCancel),
        ],
        lang,
    )
}

fn space_keys(state: &SettingsState, lang: Language) -> Keys {
    let add = if cfg!(target_os = "macos") {
        "\u{2318}N"
    } else {
        "Ctrl+N"
    };
    named(
        [
            (UP_DOWN, Msg::SettingsSpaceKeySelect),
            (FIND, Msg::SpaceKeySearch),
            (lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea),
            (
                lang.text(Msg::SpaceKeyNameSpace),
                Msg::SettingsSpaceKeyToggle,
            ),
            (ENTER, Msg::SettingsSpaceKeyButton),
            (add, Msg::SettingsSpaceKeyAdd),
            (REMOVE, Msg::SettingsSpaceKeyRemove),
            (lang.text(Msg::SpaceKeyNameEscape), escape(state)),
        ],
        lang,
    )
}

fn accounts_keys(state: &SettingsState, lang: Language) -> Keys {
    named(
        [
            (UP_DOWN, Msg::SettingsSpaceKeySelect),
            (FIND, Msg::SpaceKeySearch),
            (lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea),
            (
                lang.text(Msg::SpaceKeyNameSpace),
                Msg::SettingsSpaceKeyToggle,
            ),
            (ENTER, Msg::MonitorHintKeyOpen),
            (lang.text(Msg::SpaceKeyNameEscape), escape(state)),
        ],
        lang,
    )
}

fn broken_config_keys(state: &SettingsState, lang: Language) -> Keys {
    named(
        [
            (UP_DOWN, Msg::SettingsLookKeyRow),
            (lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea),
            (ENTER, Msg::SettingsConfigKeyChangeOpen),
            (lang.text(Msg::SpaceKeyNameEscape), escape(state)),
        ],
        lang,
    )
}

fn index_setup_keys(state: &SettingsState, lang: Language) -> Keys {
    named(
        [
            (UP_DOWN, Msg::SettingsSpaceKeySelect),
            (ENTER, Msg::SettingsIndexKeySetup),
            (REMOVE, Msg::SettingsIndexKeyRemove),
            (lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea),
            ("\u{2192}", Msg::SettingsIndexKeyUnfold),
            (lang.text(Msg::SpaceKeyNameEscape), escape(state)),
        ],
        lang,
    )
}

fn report_dialog_keys(lang: Language) -> Keys {
    let tab = lang.text(Msg::SpaceKeyNameTab);
    named(
        [
            (tab, Msg::MailViewKeyNextField),
            (UP_DOWN, Msg::SavedQueriesKeyHits),
            (ENTER, Msg::SavedQueriesHitShowFolder),
            (lang.text(Msg::SpaceKeyNameSpace), Msg::ReadErrorsKeyMark),
            (tab, Msg::SavedQueriesKeyCheck),
            (SAVE, Msg::SavedQueriesSave),
            (
                lang.text(Msg::SpaceKeyNameEscape),
                Msg::SettingsSpaceKeyClose,
            ),
        ],
        lang,
    )
}

/// The keys of a row of the Appearance page, and of an open list on every page.
fn appearance_keys(row: &LookKeys, state: &SettingsState, lang: Language) -> Option<Keys> {
    let to_the_list = (
        lang.text(Msg::SpaceKeyNameEscape),
        Msg::SettingsKeyHandleBack,
    );
    // Tab leads into the hex field only from an open picker, and out of it again once there.
    let typing = state.focus.field;
    let hex = (state.look.picker.is_some() && !typing)
        .then_some((lang.text(Msg::SpaceKeyNameTab), Msg::SettingsLookKeyHex));
    let rows = (UP_DOWN, Msg::SettingsLookKeyRow);
    let change = (ENTER, Msg::SettingsLookKeyChange);
    let back_with = |key: &str, name: &str| {
        let does = fill_template(lang.text(Msg::SettingsLookKeyBack), &[("{name}", name)]);
        (key.to_owned(), does)
    };
    Some(match row {
        LookKeys::Page { .. } | LookKeys::NoRows { .. } => return None,
        LookKeys::Scheme => named(
            [
                rows,
                (LEFT_RIGHT, Msg::SettingsLookKeyScheme),
                change,
                to_the_list,
            ],
            lang,
        ),
        LookKeys::Dropdown { open: false } => named(
            [
                rows,
                (LEFT_RIGHT, Msg::SettingsLookKeyDropdownChange),
                change,
                to_the_list,
            ],
            lang,
        ),
        LookKeys::Dropdown { open: true } => named(
            [
                (UP_DOWN, Msg::SettingsLookKeyDropdownChoose),
                (ENTER, Msg::SettingsLookKeyApply),
                (
                    lang.text(Msg::SpaceKeyNameEscape),
                    Msg::SettingsLookKeyDropdownClose,
                ),
            ],
            lang,
        ),
        LookKeys::Row => named([rows, change, to_the_list], lang),
        LookKeys::Bar => named([rows, (ENTER, Msg::SettingsLookKeyFold), to_the_list], lang),
        LookKeys::Color { back, own, rescue } => {
            let mut keys = named([rows], lang);
            if *rescue {
                keys.push(back_with(ENTER, back));
            } else {
                keys.extend(named([change], lang));
                keys.extend(own.then(|| back_with(REMOVE, back)));
            }
            let close_head = (ENTER, Msg::SettingsLookKeyHeadClose);
            keys.extend(hex.map(|hint| named([hint], lang)).into_iter().flatten());
            keys.extend(named([close_head, to_the_list], lang));
            keys
        }
        LookKeys::Picker { back } => {
            let mut keys = named([rows, (ENTER, Msg::SettingsLookKeyApply)], lang);
            // In the hex field Backspace takes a letter back, not the color.
            let taken_back = back.as_deref().filter(|_| !typing);
            keys.extend(taken_back.map(|name| back_with(REMOVE, name)));
            let old = (lang.text(Msg::SpaceKeyNameEscape), Msg::SettingsLookKeyOld);
            keys.extend(hex.map(|hint| named([hint], lang)).into_iter().flatten());
            keys.extend(named([old], lang));
            keys
        }
    })
}
