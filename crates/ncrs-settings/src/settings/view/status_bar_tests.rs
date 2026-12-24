use ncrs_config::config::Filing;
use ncrs_config::SettingsFeature;
use ncrs_i18n::Language;
use ncrs_ui_kit::palette::Palette;

use super::tests::{ai_view, state_of};
use super::*;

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
