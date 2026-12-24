//! What the dialog that sets up the index does with a choice.
//!
//! The choice is written to the config first (`[hermes] enabled`), so the
//! first-start dialog does not come back. Only then the index is made, which
//! the module does when it asks for it: see `index_setup::advance`.

use std::path::{Path, PathBuf};

use iced::Task;
use ncrs_config::config::{self, Filing};
use ncrs_filing::filing::{FilingModule, Phase, Work};
use ncrs_i18n::{fill_template, Msg};

use super::filing_job::run_filing_work;
use super::lifecycle;
use crate::action::Action;
use crate::ctx::Ctx;
use crate::index_setup::{IndexSetup, IndexSetupMessage, SetupChoice, SetupStage};
use crate::message::{HermesOverviewMessage, Message};
use crate::state::Hermes;

pub fn update(
    hermes: &mut Hermes,
    message: IndexSetupMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        IndexSetupMessage::Choose(choice) => {
            if let Some(open) = hermes
                .index_setup
                .as_mut()
                .filter(|open| open.is_choosing())
            {
                open.choice = choice;
            }
            Task::none()
        }
        IndexSetupMessage::Step(steps) => {
            if let Some(open) = hermes.index_setup.as_mut() {
                open.step(steps);
            }
            Task::none()
        }
        IndexSetupMessage::Close => {
            if hermes
                .index_setup
                .as_ref()
                .is_some_and(IndexSetup::is_choosing)
            {
                hermes.index_setup = None;
            }
            Task::none()
        }
        IndexSetupMessage::Confirm => confirm(hermes, ctx, actions),
        IndexSetupMessage::Saved { choice, result } => saved(hermes, choice, result, ctx, actions),
        IndexSetupMessage::SwitchedOn(result) => match result {
            Ok(filing) => lifecycle::apply_ai_change(hermes, *filing, ctx).1,
            Err(reason) => {
                actions.push(write_failed(ctx, &reason));
                Task::none()
            }
        },
    }
}

/// "Set up the index" from every button. An index file that exists is never
/// offered a new choice: the module opens it with its own cards (recovery key,
/// plain-text warning), so Hermes is only switched on. Nothing happens while a
/// module is there, it has the index in hand.
pub(in crate::update) fn open(
    hermes: &mut Hermes,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if hermes.index_setup.is_some() {
        return Task::none();
    }
    let index_exists = hermes.index_path.as_deref().is_some_and(Path::exists);
    match hermes.filing.as_ref() {
        Some(module) if matches!(module.phase(), Phase::Ready) => Task::none(),
        Some(_) if index_exists => Task::none(),
        None if index_exists => {
            let Some(path) = ctx.config_path.map(PathBuf::from) else {
                actions.push(Action::ShowError(
                    ctx.lang.text(Msg::FilingSetupNoConfigPath).to_owned(),
                ));
                return Task::none();
            };
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || save_choice(&path, SetupChoice::Encrypted))
                        .await
                        .unwrap_or_else(|join| Err(join.to_string()))
                },
                |result| {
                    Message::HermesOverview(HermesOverviewMessage::IndexSetup(
                        IndexSetupMessage::SwitchedOn(result),
                    ))
                },
            )
        }
        _ => {
            hermes.index_setup = Some(IndexSetup::new());
            Task::none()
        }
    }
}

fn write_failed(ctx: &Ctx<'_>, reason: &str) -> Action {
    let path = ctx.config_path.map(|path| path.display().to_string());
    Action::ShowError(fill_template(
        ctx.lang.text(Msg::FilingSetupWriteFailed),
        &[
            ("{path}", path.as_deref().unwrap_or_default()),
            ("{reason}", reason),
        ],
    ))
}

fn confirm(hermes: &mut Hermes, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    let Some(open) = hermes
        .index_setup
        .as_mut()
        .filter(|open| open.is_choosing())
    else {
        return Task::none();
    };
    let Some(path) = ctx.config_path.map(PathBuf::from) else {
        actions.push(Action::ShowError(
            ctx.lang.text(Msg::FilingSetupNoConfigPath).to_owned(),
        ));
        return Task::none();
    };
    let choice = open.choice;
    open.stage = SetupStage::Saving(choice);
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || save_choice(&path, choice))
                .await
                .unwrap_or_else(|join| Err(join.to_string()))
        },
        move |result| {
            Message::HermesOverview(HermesOverviewMessage::IndexSetup(
                IndexSetupMessage::Saved { choice, result },
            ))
        },
    )
}

/// Writes the switch of Hermes that the choice stands for. "Without index"
/// switches Hermes off, which is all that needs an index; either way the config
/// then says something about filing, so the first start is over.
fn save_choice(path: &Path, choice: SetupChoice) -> Result<Box<Filing>, String> {
    let switch_on = choice != SetupChoice::NoIndex;
    config::write_hermes_enabled(path, switch_on)
        .map(|written| Box::new(written.filing))
        .map_err(|error| error.to_string())
}

fn saved(
    hermes: &mut Hermes,
    choice: SetupChoice,
    result: Result<Box<Filing>, String>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let Some(open) = hermes.index_setup.as_mut() else {
        return Task::none();
    };
    if open.stage != SetupStage::Saving(choice) {
        return Task::none();
    }
    let filing = match result {
        Ok(filing) => *filing,
        Err(reason) => {
            open.stage = SetupStage::Choosing;
            actions.push(write_failed(ctx, &reason));
            return Task::none();
        }
    };
    let encrypted = match choice {
        SetupChoice::NoIndex => {
            hermes.index_setup = None;
            return lifecycle::apply_ai_change(hermes, filing, ctx).1;
        }
        SetupChoice::Encrypted => true,
        SetupChoice::Plain => false,
    };
    open.stage = SetupStage::Creating {
        encrypted,
        started: false,
    };
    // A module that exists keeps running on its index; one that is switched
    // off starts now and asks for the index when it has looked for it.
    let started = if hermes.filing.is_some() {
        hermes.filing_config = filing;
        Task::none()
    } else {
        lifecycle::apply_ai_change(hermes, filing, ctx).1
    };
    let work = hermes.filing.as_mut().and_then(|module| {
        advance(
            &mut hermes.index_setup,
            &mut hermes.index_setup_offered,
            hermes.filing_config.first_run,
            module,
            actions,
        )
    });
    Task::batch([started, work.map_or_else(Task::none, run_filing_work)])
}

/// Moves the dialog on after the module changed: offers it at the first start,
/// makes the index once the module asks for it, and lets go of the dialog when
/// the index is made. The work, if there is one, is for the caller to run.
pub(in crate::update) fn advance(
    setup: &mut Option<IndexSetup>,
    offered: &mut bool,
    first_run: bool,
    module: &mut FilingModule,
    actions: &mut Vec<Action>,
) -> Option<Work> {
    let waits = module.asks_encryption() && !module.is_creating_index();
    let Some(open) = setup.as_mut() else {
        if first_run && waits && !*offered {
            *offered = true;
            *setup = Some(IndexSetup::new());
        }
        return None;
    };
    let SetupStage::Creating { encrypted, started } = open.stage else {
        return None;
    };
    if !started {
        if waits {
            open.stage = SetupStage::Creating {
                encrypted,
                started: true,
            };
            return module.create_index_with(encrypted);
        }
        // A module that is neither starting nor asking has an index or a card
        // of its own: nothing is left to make.
        if !matches!(module.phase(), Phase::Starting | Phase::StartingOver) {
            *setup = None;
        }
        return None;
    }
    if module.is_creating_index() {
        return None;
    }
    if let Some(reason) = module.index_creation_error() {
        actions.push(Action::ShowError(reason.to_owned()));
        open.stage = SetupStage::Choosing;
    } else if !module.asks_encryption() {
        *setup = None;
    }
    None
}

#[cfg(test)]
mod tests {
    use ncrs_core::PanelSide;
    use ncrs_filing::filing::{FilingMessage, FilingModule};
    use ncrs_i18n::Language;
    use ncrs_index::Kinds;
    use tempfile::TempDir;

    use crate::ctx::{Bin, PanelFacts};

    use super::*;

    fn asking() -> Phase {
        Phase::AskEncryption {
            encrypted: true,
            busy: false,
            error: None,
        }
    }

    fn first_start(module: FilingModule) -> Hermes {
        Hermes {
            filing_config: Filing::default(),
            filing: Some(module),
            ..Hermes::default()
        }
    }

    fn with_ctx<R>(config_path: Option<&Path>, step: impl FnOnce(&Ctx<'_>) -> R) -> R {
        let kinds = Kinds::default();
        let tags = ncrs_config::file_list_tags::FileListTags::default();
        let palette = ncrs_config::palette::Palette::default();
        let nowhere = PathBuf::from("/nowhere");
        let panel = |side| PanelFacts {
            side,
            directory: &nowhere,
            request_id: 0,
            readable: true,
            visible: Vec::new(),
        };
        let ctx = Ctx {
            lang: Language::English,
            kinds: &kinds,
            file_list_tags: &tags,
            start_over_dialog_open: false,
            hermes_is_restarting: false,
            search_open: false,
            jobs_busy: false,
            watching_allowed: true,
            trash: Bin(ncrs_fs::system_trash(None)),
            filing_tab_source: None,
            config_path,
            mail_accounts: &[],
            mail_server: None,
            home: &nowhere,
            filing_status_shortcut: None,
            active_panel_path: &nowhere,
            other_panel_path: &nowhere,
            now: std::time::SystemTime::now(),
            panels: [panel(PanelSide::Left), panel(PanelSide::Right)],
            cursor_row: None,
            overlay_open: false,
            action_sources: Vec::new(),
            mail_folders: Vec::new(),
            view: crate::update::view_for_tests(&palette, &tags, &nowhere),
        };
        step(&ctx)
    }

    /// The module looked for the index and found none, as at the first start.
    fn looked_for_the_index(hermes: &mut Hermes) {
        with_ctx(None, |ctx| {
            let _task = lifecycle::update_filing(
                hermes,
                FilingMessage::ChooseEncrypted(true),
                ctx,
                &mut Vec::new(),
            );
        });
    }

    fn send(hermes: &mut Hermes, message: IndexSetupMessage, ctx: &Ctx<'_>) -> Vec<Action> {
        let mut actions = Vec::new();
        let _task = update(hermes, message, ctx, &mut actions);
        actions
    }

    fn module_is_busy_creating(hermes: &Hermes, encrypted: bool) -> bool {
        matches!(
            hermes.filing.as_ref().map(FilingModule::phase),
            Some(Phase::AskEncryption {
                encrypted: chosen,
                busy: true,
                ..
            }) if *chosen == encrypted
        )
    }

    #[test]
    fn the_first_start_shows_the_dialog_and_makes_no_index() {
        let mut hermes = first_start(FilingModule::in_phase(asking()));

        looked_for_the_index(&mut hermes);

        assert_eq!(hermes.index_setup, Some(IndexSetup::new()));
        assert!(!module_is_busy_creating(&hermes, true));
        assert!(hermes
            .filing
            .as_ref()
            .is_some_and(FilingModule::asks_encryption));
    }

    #[test]
    fn a_start_that_is_not_the_first_waits_for_the_buttons() {
        let mut hermes = first_start(FilingModule::in_phase(asking()));
        hermes.filing_config.first_run = false;

        looked_for_the_index(&mut hermes);

        assert_eq!(hermes.index_setup, None);
        assert!(hermes
            .filing
            .as_ref()
            .is_some_and(FilingModule::asks_encryption));
    }

    #[test]
    fn escape_at_the_first_start_saves_nothing_and_does_not_ask_again_this_session() {
        let folder = TempDir::new().unwrap();
        let config = folder.path().join("config.toml");
        let mut hermes = first_start(FilingModule::in_phase(asking()));
        looked_for_the_index(&mut hermes);

        with_ctx(Some(&config), |ctx| {
            send(&mut hermes, IndexSetupMessage::Close, ctx);
        });
        looked_for_the_index(&mut hermes);

        assert_eq!(hermes.index_setup, None);
        assert!(!config.exists());
        assert!(hermes.filing_config.first_run);
        assert!(!module_is_busy_creating(&hermes, true));
    }

    #[test]
    fn the_arrows_choose_a_tile_and_stop_at_the_ends() {
        let mut setup = IndexSetup::new();

        setup.step(-1);
        assert_eq!(setup.choice, SetupChoice::Encrypted);
        setup.step(1);
        assert_eq!(setup.choice, SetupChoice::Plain);
        setup.step(1);
        setup.step(1);
        assert_eq!(setup.choice, SetupChoice::NoIndex);
    }

    #[test]
    fn without_index_writes_hermes_off_and_makes_no_index() {
        let folder = TempDir::new().unwrap();
        let config = folder.path().join("config.toml");
        let mut hermes = first_start(FilingModule::in_phase(asking()));
        looked_for_the_index(&mut hermes);

        let saved = save_choice(&config, SetupChoice::NoIndex).unwrap();
        with_ctx(Some(&config), |ctx| {
            if let Some(open) = hermes.index_setup.as_mut() {
                open.stage = SetupStage::Saving(SetupChoice::NoIndex);
            }
            send(
                &mut hermes,
                IndexSetupMessage::Saved {
                    choice: SetupChoice::NoIndex,
                    result: Ok(saved),
                },
                ctx,
            );
        });

        let written = config::load(&config).unwrap().filing;
        assert!(!written.enabled && !written.first_run);
        assert_eq!(hermes.index_setup, None);
        assert!(!hermes.filing_config.hermes_on());
        assert!(!module_is_busy_creating(&hermes, true));
        assert!(!module_is_busy_creating(&hermes, false));
    }

    #[tokio::test]
    async fn encrypted_makes_the_index_and_ends_with_the_recovery_key_card() {
        let folder = TempDir::new().unwrap();
        let config = folder.path().join("config.toml");
        let db = folder.path().join("data").join("index.db");
        let mut hermes = first_start(FilingModule::in_phase_with_locations_at(asking(), db));
        looked_for_the_index(&mut hermes);

        let saved = save_choice(&config, SetupChoice::Encrypted).unwrap();
        assert!(saved.enabled && !saved.first_run);
        with_ctx(Some(&config), |ctx| {
            if let Some(open) = hermes.index_setup.as_mut() {
                open.stage = SetupStage::Saving(SetupChoice::Encrypted);
            }
            send(
                &mut hermes,
                IndexSetupMessage::Saved {
                    choice: SetupChoice::Encrypted,
                    result: Ok(saved),
                },
                ctx,
            );
        });
        assert!(module_is_busy_creating(&hermes, true));
        assert!(!hermes.filing_config.first_run);

        let module = hermes.filing.as_mut().unwrap();
        let finished = module.create_index_with(true);
        assert!(finished.is_none(), "the creation is already under way");
    }

    #[test]
    fn plain_makes_an_unencrypted_index_and_closes_the_dialog() {
        let folder = TempDir::new().unwrap();
        let db = folder.path().join("data").join("index.db");
        let mut module = FilingModule::in_phase_with_locations_at(asking(), db);
        let mut setup = Some(IndexSetup {
            choice: SetupChoice::Plain,
            stage: SetupStage::Creating {
                encrypted: false,
                started: false,
            },
        });
        let mut offered = true;
        let mut actions = Vec::new();

        let mut work = advance(&mut setup, &mut offered, false, &mut module, &mut actions);
        assert!(work.is_some());
        assert!(matches!(
            module.phase(),
            Phase::AskEncryption {
                encrypted: false,
                busy: true,
                ..
            }
        ));
        while let Some(next) = work {
            work = module.update(next.run());
        }
        advance(&mut setup, &mut offered, false, &mut module, &mut actions);

        assert_eq!(module.index_encryption(), Some(false));
        assert!(matches!(module.phase(), Phase::Ready));
        assert_eq!(setup, None);
    }

    #[test]
    fn encrypted_goes_on_to_the_recovery_key_and_closes_the_dialog() {
        let folder = TempDir::new().unwrap();
        let db = folder.path().join("data").join("index.db");
        let mut module = FilingModule::in_phase_with_locations_at(asking(), db);
        let mut setup = Some(IndexSetup {
            choice: SetupChoice::Encrypted,
            stage: SetupStage::Creating {
                encrypted: true,
                started: false,
            },
        });
        let mut offered = true;
        let mut actions = Vec::new();

        let mut work = advance(&mut setup, &mut offered, false, &mut module, &mut actions);
        while let Some(next) = work {
            work = module.update(next.run());
        }
        advance(&mut setup, &mut offered, false, &mut module, &mut actions);

        assert!(matches!(module.phase(), Phase::ShowRecoveryKey { .. }));
        assert_eq!(setup, None);
        assert!(actions.is_empty());
    }

    #[test]
    fn a_failed_write_keeps_the_dialog_open_with_the_reason() {
        let mut hermes = first_start(FilingModule::in_phase(asking()));
        looked_for_the_index(&mut hermes);
        if let Some(open) = hermes.index_setup.as_mut() {
            open.stage = SetupStage::Saving(SetupChoice::Plain);
        }

        let actions = with_ctx(None, |ctx| {
            send(
                &mut hermes,
                IndexSetupMessage::Saved {
                    choice: SetupChoice::Plain,
                    result: Err("disk full".to_owned()),
                },
                ctx,
            )
        });

        assert!(hermes
            .index_setup
            .as_ref()
            .is_some_and(IndexSetup::is_choosing));
        assert!(
            matches!(actions.as_slice(), [Action::ShowError(text)] if text.contains("disk full"))
        );
    }
}
