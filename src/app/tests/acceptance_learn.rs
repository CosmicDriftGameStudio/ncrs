//! The Learn board as the whole app window shows it: the Einsortieren page of the settings with the
//! dialog of the rules Hermes learned from the mail, in each of its states.

use std::sync::Arc;

use crate::app::tests::support::acceptance_a::BoardClock;
use crate::app::tests::support::acceptance_a::THREE_ACCOUNTS;
use crate::app::tests::support::acceptance_learn::{
    filing, learned, mail_tried, rules_page, sorting_page,
};
use crate::app::tests::support::shots::matches_snapshot;
use crate::app::*;
use crate::messages::SettingsFeature;
use ncrs_hermes_ui::message::RulesMessage;
use ncrs_hermes_ui::rules_page::RulesPage;
use ncrs_hermes_ui::suggest::{Found, MailTab, SuggestMessage};

/// The Einsortieren page of the settings with the dialog of the learned rules open and loaded.
fn learn_app() -> App {
    let learned = learned();
    let fresh = learned.found.fresh.len();
    let config = crate::config::from_text(THREE_ACCOUNTS).unwrap();
    let mut app = App::with_settings_file(SettingsFeature::Hermes, Ok(config.clone()))
        .in_language(Language::German);
    app.wall_clock = Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = config.mail_accounts;
    app.home = std::path::PathBuf::from("/Users/marc");
    app.panels.right.path = app.home.join("files");
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.mail_side = PanelSide::Left;
    let filing = filing();
    app.hermes.sorting = Some(sorting_page(filing.sources.len()));
    app.hermes.rules = Some(rules_page(&learned));
    app.hermes.filing_config = filing;
    drop(app.run_hermes_flow(ncrs_hermes_ui::open_suggest_mail));
    let generation = app.hermes.suggest.as_ref().expect("the dialog").generation;
    drop(app.update(Message::Suggest(SuggestMessage::Loaded {
        generation,
        result: Ok(Box::new(Found::Mail(Box::new(learned.found)))),
    })));
    for at in 0..fresh {
        suggest(&mut app, SuggestMessage::Toggle(at));
    }
    suggest(&mut app, SuggestMessage::Select(0));
    app
}

fn suggest(app: &mut App, message: SuggestMessage) {
    drop(app.update(Message::Suggest(message)));
}

#[test]
fn learn_new_rules_with_the_reasoning_of_the_first() {
    matches_snapshot(&learn_app(), "acceptance_learn_new");
}

#[test]
fn learn_taken_rules() {
    let mut app = learn_app();
    suggest(&mut app, SuggestMessage::ShowTab(MailTab::Taken));
    matches_snapshot(&app, "acceptance_learn_taken");
}

#[test]
fn learn_turned_down_senders() {
    let mut app = learn_app();
    suggest(&mut app, SuggestMessage::ShowTab(MailTab::Dismissed));
    matches_snapshot(&app, "acceptance_learn_dismissed");
}

#[test]
fn learn_change_opens_the_rule_for_confirming() {
    let mut app = learn_app();
    suggest(&mut app, SuggestMessage::Select(1));
    suggest(&mut app, SuggestMessage::Edit(1));
    let form = app
        .hermes
        .rules
        .as_mut()
        .and_then(RulesPage::form_mut)
        .expect("the dialog of the rule");
    let (generation, result) = mail_tried(&learned(), form);
    drop(app.update(Message::Rules(RulesMessage::MailTried {
        generation,
        result,
    })));
    matches_snapshot(&app, "acceptance_learn_change");
}

mod main_learning {
    use super::*;
    use crate::app::tests::support::acceptance_a as board;
    use crate::app::tests::support::acceptance_a_main::three_accounts;
    use ncrs_settings::accounts::AccountsMessage;

    /// The Accounts page with the mail tab beside it and Privat selected.
    fn accounts_page(hermes_on: bool) -> App {
        accounts_page_of(THREE_ACCOUNTS, hermes_on)
    }

    fn accounts_page_of(accounts: &str, hermes_on: bool) -> App {
        let config = crate::config::from_text(&format!(
            "{accounts}{}",
            crate::app::tests::support::acceptance_a_main::SERVERS
        ))
        .unwrap();
        let mut app = App::with_settings_file(SettingsFeature::Servers, Ok(config.clone()))
            .in_language(Language::German);
        app.wall_clock = Arc::new(BoardClock);
        drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
        app.mail_accounts = config.mail_accounts;
        app.hermes.filing_config.enabled = hermes_on;
        app.hermes.filing_config.first_run = hermes_on;
        app.mail = Some(ncrs_mail_view::State::new(
            ncrs_mail_view::Scope::AllInboxes,
            ncrs_mail_view::Mode::List,
        ));
        app.mail_side = PanelSide::Right;
        crate::app::tests::support::acceptance_a_main::board_file_tabs(&mut app);
        drop(
            app.update(Message::Settings(SettingsMessage::MailFactsLoaded(
                three_accounts(),
            ))),
        );
        drop(app.update(Message::Settings(SettingsMessage::Accounts(
            AccountsMessage::Select(board::PRIVAT.to_owned()),
        ))));
        app
    }

    const DEAD_LOCAL_SERVER: &str = "http://127.0.0.1:9/v1";
    const HOME_SERVER: &str = "https://ki.heimnetz.example/v1";

    /// The one Http provider every shot below uses: built, never asked.
    fn http_module(
        endpoint: &str,
    ) -> (
        ncrs_config::config::AiSetting,
        ncrs_filing::filing::FilingModule,
    ) {
        let setting = ncrs_config::config::AiSetting::Http {
            endpoint: endpoint.to_owned(),
            model: "qwen2.5:7b".to_owned(),
            consented_origins: ncrs_ai::ConsentedOrigins::all(vec![ncrs_ai::endpoint_origin(
                endpoint,
            )
            .unwrap()]),
        };
        let module = ncrs_filing::filing::FilingModule::in_phase_with_ai(
            ncrs_filing::filing::Phase::Ready,
            &setting,
        );
        (setting, module)
    }

    /// Privat selected, Hermes on over the Http provider at `endpoint`; the learning counts are
    /// those of the board Main.
    fn accounts_page_over_server(endpoint: &str) -> App {
        accounts_page_over_server_of(THREE_ACCOUNTS, endpoint)
    }

    fn accounts_page_over_server_of(accounts: &str, endpoint: &str) -> App {
        let mut app = accounts_page_of(accounts, true);
        *app.panel_mut_for_test(PanelSide::Left) =
            PanelState::new(std::path::PathBuf::from("/home/test/Documents"));
        let (setting, module) = http_module(endpoint);
        app.hermes.filing_config.ai = setting;
        app.hermes.filing = Some(module);
        drop(
            app.update(Message::Settings(SettingsMessage::MailFactsLoaded(
                three_accounts(),
            ))),
        );
        app
    }

    #[test]
    fn main_learning_of_a_new_account_starts_after_the_first_sync() {
        const FOURTH: &str = "
[[mail.account]]
id = \"neu@posteo.de\"
name = \"Posteo\"
address = \"neu@posteo.de\"
kind = \"imap\"

[mail.account.imap]
host = \"posteo.de\"
";
        let mut app = accounts_page_over_server_of(
            &format!("{}{FOURTH}", board::THREE_ACCOUNTS),
            DEAD_LOCAL_SERVER,
        );
        drop(app.update(Message::Settings(SettingsMessage::Accounts(
            AccountsMessage::Select("neu@posteo.de".to_owned()),
        ))));
        matches_snapshot(&app, "mail-Main-B-new-account");
    }

    #[test]
    fn main_learning_on_an_own_server_names_where_the_mail_text_goes() {
        matches_snapshot(
            &accounts_page_over_server(HOME_SERVER),
            "mail-Main-B-own-server",
        );
    }

    #[test]
    fn main_learning_running_counts_the_suggestions() {
        matches_snapshot(
            &accounts_page_over_server(DEAD_LOCAL_SERVER),
            "mail-Main-B-running",
        );
    }

    #[test]
    fn learn_accounts_page_shows_the_learning_counts() {
        let mut app = accounts_page_over_server(DEAD_LOCAL_SERVER);
        app.mail = None;
        matches_snapshot(&app, "mail-Learn-accounts");
    }

    #[test]
    fn main_learning_needs_hermes_to_be_on() {
        matches_snapshot(&accounts_page(false), "acceptance_learn_main_off");
    }

    #[test]
    fn main_learning_needs_the_model() {
        matches_snapshot(&accounts_page(true), "acceptance_learn_main_model_missing");
    }
}
