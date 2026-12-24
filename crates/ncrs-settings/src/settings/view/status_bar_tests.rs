use ncrs_config::config::Filing;
use ncrs_config::SettingsFeature;
use ncrs_i18n::Language;
use ncrs_ui_kit::palette::Palette;

use super::tests::{ai_view, state_of};
use super::*;
use crate::focus::Area;

#[test]
fn only_the_hermes_pages_name_their_place_in_the_status_bar() {
    assert_eq!(
        hermes_place(SettingsFeature::Activity, Language::German).as_deref(),
        Some("Hermes \u{203a} Aktivität")
    );
    assert_eq!(hermes_place(SettingsFeature::Look, Language::German), None);
}

#[test]
fn the_accounts_summary_counts_in_singular_and_plural() {
    assert_eq!(
        accounts_summary(1, 1, Language::English),
        "Accounts \u{b7} 1 mailbox \u{b7} 1 server"
    );
    assert_eq!(
        accounts_summary(3, 2, Language::English),
        "Accounts \u{b7} 3 mailboxes \u{b7} 2 servers"
    );
    assert_eq!(
        accounts_summary(1, 0, Language::German),
        "Konten \u{b7} 1 Postfach \u{b7} 0 Server"
    );
}

fn plain_bar<'a>(state: &'a SettingsState, palette: &'a Palette) -> StatusBar<'a> {
    StatusBar {
        state,
        failure: None,
        notice: None,
        page_hints: None,
        accounts_count: None,
        page_keys: None,
        look_keys: None,
        read_errors_documents: None,
        space_free: None,
        mail_sync: None,
        mail_trouble: None,
        config_broken: false,
        disk_warning: None,
        space_key: "",
        lang: Language::German,
        palette,
    }
}

/// `None` for a page that says its changes count at once.
fn assert_place(feature: SettingsFeature, named: Option<&str>) {
    let (filing, palette) = (Filing::default(), Palette::default());
    let applies = Language::German.text(Msg::SettingsStatusHint);
    for area in [Area::Pages, Area::Rows] {
        let mut state = state_of("");
        state.feature = feature;
        state.focus.area = area;
        let look_keys = look_keys(&ai_view(&state, &filing, &palette, Language::German));
        let bar = StatusBar {
            look_keys,
            ..plain_bar(&state, &palette)
        };
        let (place, _) = status_bar::key_line(&bar);
        assert_eq!(place, named.unwrap_or(applies), "{feature:?} {area:?}");
    }
}

#[test]
fn a_hermes_page_says_where_the_user_is_wherever_the_keys_are() {
    for (feature, place) in [
        (SettingsFeature::Activity, "Hermes \u{203a} Aktivität"),
        (SettingsFeature::Ai, "Hermes \u{203a} KI"),
        (SettingsFeature::ReadErrors, "Dokumente \u{203a} Lesefehler"),
    ] {
        assert_place(feature, Some(place));
    }
    assert_place(SettingsFeature::Look, None);
}

#[test]
fn the_page_list_names_enter_and_the_arrows_only_where_they_lead_somewhere() {
    let (filing, palette) = (Filing::default(), Palette::default());
    let caps = |query: &str| {
        let mut state = state_of("");
        state.feature = SettingsFeature::Space;
        state.query = query.to_owned();
        let look_keys = look_keys(&ai_view(&state, &filing, &palette, Language::German));
        let bar = StatusBar {
            look_keys,
            ..plain_bar(&state, &palette)
        };
        let (_, keys) = status_bar::key_line(&bar);
        keys.into_iter().map(|(cap, _)| cap).collect::<Vec<_>>()
    };
    for cap in ["\u{2191}\u{2193}", "\u{21b5}"] {
        assert!(caps("").iter().any(|shown| shown == cap), "{cap}");
        assert!(!caps("zzzzzz").iter().any(|shown| shown == cap), "{cap}");
    }
    assert!(caps("zzzzzz").iter().any(|shown| shown == "/"));
}

#[test]
fn the_status_bar_names_a_mail_account_that_is_out_of_reach() {
    let palette = Palette::default();
    let mut state = state_of("");
    state.feature = SettingsFeature::Activity;
    let bar = |trouble: Option<&str>| StatusBar {
        mail_trouble: trouble.map(str::to_owned),
        ..plain_bar(&state, &palette)
    };
    let shown = |trouble: Option<&str>| {
        let mut simulator = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1200.0, 40.0),
            status_bar(&bar(trouble)),
        );
        simulator.find("Firma: Passwort abgelehnt").is_ok()
    };
    assert!(shown(Some("Firma: Passwort abgelehnt")));
    assert!(!shown(None));
}

#[test]
fn an_open_report_dialog_names_its_own_keys_over_those_of_the_list_behind_it() {
    let palette = Palette::default();
    let mut state = state_of("");
    state.feature = SettingsFeature::Reports;
    state.focus.area = Area::Rows;
    let bar = StatusBar {
        page_hints: Some(vec![("Esc".to_owned(), Msg::SplitterEscapeCloses)]),
        page_keys: Some(PageKeys::ReportDialog),
        ..plain_bar(&state, &palette)
    };
    let (_, keys) = status_bar::key_line(&bar);
    let save = if cfg!(target_os = "macos") {
        "\u{2318}\u{21b5}"
    } else {
        "Ctrl+\u{21b5}"
    };
    assert!(keys.iter().any(|(key, _)| key == save), "{keys:?}");
}

fn hints(bar: &StatusBar<'_>) -> Vec<(String, String)> {
    status_bar::key_line(bar).1
}

fn says(keys: &[(String, String)], key: Msg, does: Msg) -> bool {
    let named = (Language::German.text(key), Language::German.text(does));
    keys.iter()
        .any(|hint| (hint.0.as_str(), hint.1.as_str()) == named)
}

#[test]
fn a_color_row_names_the_hex_field_only_while_tab_leads_there() {
    let palette = Palette::default();
    let mut state = state_of("");
    state.feature = SettingsFeature::Look;
    state.focus.area = Area::Rows;
    let named_hex = |shown: &SettingsState| {
        let bar = StatusBar {
            look_keys: Some(LookKeys::Color {
                back: "Cosmic".to_owned(),
                own: false,
                rescue: false,
            }),
            ..plain_bar(shown, &palette)
        };
        says(&hints(&bar), Msg::SpaceKeyNameTab, Msg::SettingsLookKeyHex)
    };
    assert!(!named_hex(&state));
    state.look.picker = Some(crate::look::ColorPickerState {
        role: ncrs_config::palette::ColorRole::Text,
        draft: String::new(),
    });
    assert!(named_hex(&state));
}

#[test]
fn a_field_of_a_row_that_is_typed_in_names_neither_the_search_nor_tab() {
    let palette = Palette::default();
    let mut state = state_of("");
    state.feature = SettingsFeature::Index;
    state.focus.area = Area::Rows;
    let caps = |of: &SettingsState| {
        let keys = hints(&plain_bar(of, &palette));
        keys.into_iter().map(|(cap, _)| cap).collect::<Vec<_>>()
    };
    let tab = Language::German.text(Msg::SpaceKeyNameTab);
    for cap in ["/", tab] {
        assert!(caps(&state).iter().any(|shown| shown == cap), "{cap}");
    }
    state.focus.field = true;
    for cap in ["/", tab] {
        assert!(!caps(&state).iter().any(|shown| shown == cap), "{cap}");
    }
}

#[test]
fn a_broken_file_and_the_index_setup_name_where_tab_and_escape_really_lead() {
    let palette = Palette::default();
    let mut state = state_of("");
    state.feature = SettingsFeature::Index;
    state.focus.area = Area::Rows;
    let broken = StatusBar {
        config_broken: true,
        ..plain_bar(&state, &palette)
    };
    let setup = StatusBar {
        page_keys: Some(PageKeys::IndexSetup),
        ..plain_bar(&state, &palette)
    };
    for keys in [hints(&broken), hints(&setup)] {
        assert!(
            says(&keys, Msg::SpaceKeyNameTab, Msg::SpaceKeyNextArea),
            "{keys:?}"
        );
        assert!(
            says(&keys, Msg::SpaceKeyNameEscape, Msg::SettingsKeyHandleBack),
            "{keys:?}"
        );
    }
}
