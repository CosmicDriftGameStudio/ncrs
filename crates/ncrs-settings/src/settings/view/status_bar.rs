use super::*;

pub fn status_bar<'a>(bar: &StatusBar<'a>) -> Element<'a, Message> {
    let lang = bar.lang;
    let changed = (bar.changed > 0).then(|| {
        fill_template(
            lang.text(if bar.changed == 1 {
                Msg::SettingsStatusChangedOne
            } else {
                Msg::SettingsStatusChanged
            }),
            &[("{count}", &bar.changed.to_string())],
        )
    });
    let add_key = if cfg!(target_os = "macos") {
        "\u{2318}N"
    } else {
        "Ctrl+N"
    };
    let remove_key = if cfg!(target_os = "macos") {
        "\u{232b}"
    } else {
        "Backspace"
    };
    let platz_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsSpaceKeySelect)),
        ("Tab", lang.text(Msg::SpaceKeyNextArea)),
        (
            lang.text(Msg::SettingsAccountsKeySpace),
            lang.text(Msg::SettingsSpaceKeyToggle),
        ),
        ("Enter", lang.text(Msg::SettingsSpaceKeyButton)),
        (add_key, lang.text(Msg::SettingsSpaceKeyAdd)),
        (remove_key, lang.text(Msg::SettingsSpaceKeyRemove)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let accounts_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsSpaceKeySelect)),
        ("Tab", lang.text(Msg::SpaceKeyNextArea)),
        (
            lang.text(Msg::SettingsAccountsKeySpace),
            lang.text(Msg::SettingsSpaceKeyToggle),
        ),
        ("\u{23ce}", lang.text(Msg::MonitorHintKeyOpen)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let dialog_keys = [
        ("Tab", lang.text(Msg::MailViewKeyNextField)),
        (
            lang.text(Msg::SettingsAccountsKeySpace),
            lang.text(Msg::SettingsAccountsKeyToggleDialog),
        ),
        ("\u{23ce}", lang.text(Msg::SettingsAccountsConnect)),
    ];
    let summary = bar
        .accounts_count
        .map(|(mailboxes, servers)| accounts_summary(mailboxes, servers, lang));
    let hermes_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsSpaceKeySelect)),
        ("\u{23ce}", lang.text(Msg::MonitorHintKeyOpen)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let index_setup_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsSpaceKeySelect)),
        ("\u{23ce}", lang.text(Msg::SettingsIndexKeySetup)),
        ("\u{232b}", lang.text(Msg::SettingsIndexKeyRemove)),
        ("Tab", lang.text(Msg::SpaceKeyNextButton)),
        ("\u{2192}", lang.text(Msg::SettingsIndexKeyUnfold)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let report_dialog_keys = [
        ("Tab", lang.text(Msg::MailViewKeyNextField)),
        ("\u{2191}\u{2193}", lang.text(Msg::SavedQueriesKeyHits)),
        ("\u{23ce}", lang.text(Msg::SavedQueriesHitShowFolder)),
        ("\u{2423}", lang.text(Msg::ReadErrorsKeyMark)),
        ("Tab", lang.text(Msg::SavedQueriesKeyCheck)),
        ("\u{2318}\u{23ce}", lang.text(Msg::SavedQueriesSave)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let read_errors_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::ReadErrorsKeySelect)),
        ("\u{2423}", lang.text(Msg::ReadErrorsKeyMark)),
        ("\u{23ce}", lang.text(Msg::ReadErrorsKeyShow)),
        ("R", lang.text(Msg::ReadErrorsKeyAgain)),
        (
            ncrs_ui_kit::format::menu_key_label(),
            lang.text(Msg::ReadErrorsKeyMenu),
        ),
        ("\u{2190}\u{2192}", lang.text(Msg::ReadErrorsKeyGroup)),
        ("\u{21e7}\u{2192}", lang.text(Msg::ReadErrorsKeyAll)),
        (
            ncrs_ui_kit::format::copy_key_label(),
            lang.text(Msg::ReadErrorsKeyCopy),
        ),
        ("Esc", lang.text(Msg::ReadErrorsKeyClose)),
    ];
    let documents = bar.read_errors_documents.map(|count| {
        fill_template(
            lang.text(Msg::ReadErrorsStatusIndex),
            &[("{documents}", &ncrs_ui_kit::format::grouped(count, lang))],
        )
    });
    let tags_table_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::TagsKeyRow)),
        ("\u{2190}\u{2192}", lang.text(Msg::TagsKeyColumns)),
        ("\u{23ce}", lang.text(Msg::TagsKeyPress)),
        ("Esc", lang.text(Msg::TagsKeyBack)),
    ];
    let tags_in_use_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::TagsKeyInUseChoose)),
        ("\u{23ce}", lang.text(Msg::TagsKeyInUseOpen)),
        ("Esc", lang.text(Msg::TagsKeyInUseClose)),
    ];
    let broken_keys = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsLookKeyRow)),
        ("Tab", lang.text(Msg::SpaceKeyNextButton)),
        ("\u{23ce}", lang.text(Msg::SettingsConfigKeyChangeOpen)),
        ("Esc", lang.text(Msg::SettingsSpaceKeyClose)),
    ];
    let handle_keys = [
        ("\u{2190}\u{2192}", lang.text(Msg::SettingsKeyHandleWidth)),
        (
            "\u{21e7}\u{2190}\u{2192}",
            lang.text(Msg::SettingsKeyHandleCoarse),
        ),
        ("Home", lang.text(Msg::SettingsKeyHandleReset)),
        ("Tab", lang.text(Msg::SpaceKeyNextArea)),
        ("Esc", lang.text(Msg::SettingsKeyHandleBack)),
    ];
    let place_text = hermes_place(bar.feature, lang).unwrap_or_default();
    let index_place_text = place_of(bar.feature, lang);
    let with_place = |keys| match place_text.as_str() {
        "" => PageStatusLine::Keys(keys),
        place => PageStatusLine::PlaceKeys(place, keys),
    };
    let look_text = |msg: Msg| lang.text(msg);
    let arrows = "\u{2191}\u{2193}";
    let enter = "\u{23ce}";
    let back_text =
        |name: &str| fill_template(lang.text(Msg::SettingsLookKeyBack), &[("{name}", name)]);
    let picker_back = match &bar.look_keys {
        Some(LookKeys::Picker { back: Some(name) }) => Some(back_text(name)),
        _ => None,
    };
    let mut look_picker_keys = vec![
        (arrows, look_text(Msg::SettingsLookKeyRow)),
        (enter, look_text(Msg::SettingsLookKeyApply)),
    ];
    if let Some(back) = picker_back.as_deref() {
        look_picker_keys.push(("\u{232b}", back));
    }
    look_picker_keys.push(("Tab", look_text(Msg::SettingsLookKeyHex)));
    look_picker_keys.push(("Esc", look_text(Msg::SettingsLookKeyOld)));
    let color_back = match &bar.look_keys {
        Some(LookKeys::Color { back, .. }) => back_text(back),
        _ => String::new(),
    };
    let mut look_color_keys = vec![(arrows, look_text(Msg::SettingsLookKeyRow))];
    match &bar.look_keys {
        Some(LookKeys::Color { rescue: true, .. }) => {
            look_color_keys.push((enter, color_back.as_str()));
        }
        Some(LookKeys::Color { own: true, .. }) => {
            look_color_keys.push((enter, look_text(Msg::SettingsLookKeyChange)));
            look_color_keys.push(("\u{232b}", color_back.as_str()));
        }
        _ => look_color_keys.push((enter, look_text(Msg::SettingsLookKeyChange))),
    }
    look_color_keys.push(("Tab", look_text(Msg::SettingsLookKeyHex)));
    look_color_keys.push((enter, look_text(Msg::SettingsLookKeyHeadClose)));
    look_color_keys.push(("Esc", look_text(Msg::SettingsLookKeyClose)));
    let simple_look_keys = bar
        .look_keys
        .as_ref()
        .and_then(|look| simple_look_keys(look, lang));
    let applies_text = lang.text(Msg::SettingsStatusHint);
    let with_applies = |keys| PageStatusLine::PlaceKeys(applies_text, keys);
    let line = match (bar.failure, bar.notice) {
        (Some(failure), _) => PageStatusLine::Failure(failure),
        (None, Some(notice)) => PageStatusLine::Notice(notice),
        (None, None) if bar.handle_keys => PageStatusLine::Keys(&handle_keys),
        (None, None) if simple_look_keys.is_some() => {
            with_applies(simple_look_keys.as_deref().unwrap_or_default())
        }
        (None, None) if matches!(bar.look_keys, Some(LookKeys::Picker { .. })) => {
            with_applies(&look_picker_keys)
        }
        (None, None) if matches!(bar.look_keys, Some(LookKeys::Color { .. })) => {
            with_applies(&look_color_keys)
        }
        (None, None) if bar.config_broken => PageStatusLine::Keys(&broken_keys),
        (None, None) if bar.dialog_keys => PageStatusLine::Keys(&dialog_keys),
        (None, None) if bar.platz_keys => PageStatusLine::Keys(&platz_keys),
        (None, None) if bar.accounts_count.is_some() => PageStatusLine::Keys(&accounts_keys),
        (None, None) if bar.tags_keys == Some(TagsKeys::InUse) => with_place(&tags_in_use_keys),
        (None, None) if bar.tags_keys == Some(TagsKeys::Table) => with_place(&tags_table_keys),
        (None, None) if bar.page_keys == Some(PageKeys::ReportDialog) => {
            PageStatusLine::PlaceKeys(&index_place_text, &report_dialog_keys)
        }
        (None, None) if bar.page_keys == Some(PageKeys::IndexSetup) => {
            PageStatusLine::PlaceKeys(&index_place_text, &index_setup_keys)
        }
        (None, None) if bar.read_errors_documents.is_some() => with_place(&read_errors_keys),
        (None, None) if !place_text.is_empty() => {
            PageStatusLine::PlaceKeys(&place_text, &hermes_keys)
        }
        (None, None) => PageStatusLine::Hint(lang.text(Msg::SettingsStatusHint)),
    };
    let applies_at_once = bar
        .page_keys
        .is_some()
        .then(|| lang.text(Msg::SettingsStatusHint).to_owned());
    let right = [
        documents,
        summary,
        changed,
        bar.space_free.clone(),
        bar.mail_sync.clone(),
        applies_at_once,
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

/// The key lines of the Appearance rows that need no extra state.
fn simple_look_keys(look: &LookKeys, lang: Language) -> Option<Vec<(&'static str, &'static str)>> {
    let arrows = "\u{2191}\u{2193}";
    let enter = "\u{23ce}";
    let text = |msg: Msg| lang.text(msg);
    let row = (arrows, text(Msg::SettingsLookKeyRow));
    let esc = ("Esc", text(Msg::SettingsLookKeyClose));
    let change = (enter, text(Msg::SettingsLookKeyChange));
    let left_right = "\u{2190}\u{2192}";
    match look {
        LookKeys::Scheme => Some(vec![
            row,
            (left_right, text(Msg::SettingsLookKeyScheme)),
            change,
            esc,
        ]),
        LookKeys::Dropdown { open: false } => Some(vec![
            row,
            (left_right, text(Msg::SettingsLookKeyDropdownChange)),
            change,
            esc,
        ]),
        LookKeys::Dropdown { open: true } => Some(vec![
            (arrows, text(Msg::SettingsLookKeyDropdownChoose)),
            (enter, text(Msg::SettingsLookKeyApply)),
            ("Esc", text(Msg::SettingsLookKeyDropdownClose)),
        ]),
        LookKeys::Row => Some(vec![row, change, esc]),
        LookKeys::Bar => Some(vec![row, (enter, text(Msg::SettingsLookKeyFold)), esc]),
        LookKeys::Color { .. } | LookKeys::Picker { .. } => None,
    }
}
