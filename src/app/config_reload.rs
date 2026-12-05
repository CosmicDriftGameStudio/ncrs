//! Reading config.toml again after the user repaired it: by the button of the
//! settings, and by itself while the file is broken.

use std::time::Duration;

use crate::app::*;

/// How often the app looks at a broken config.toml.
const WATCH_EVERY: Duration = Duration::from_secs(2);

impl App {
    fn config_is_broken(&self) -> bool {
        matches!(self.config_problem, Some(ConfigProblem::Invalid(_)))
    }

    /// Reads the file again. A good file takes the error away and applies what
    /// can change while the app runs: the look, the kinds and the keys; a bad
    /// one keeps the error, now worded for what the file says today.
    pub(in crate::app) fn reload_config(&mut self) -> Task<Message> {
        let Some(path) = self.config_path.clone() else {
            return Task::none();
        };
        match config::load(&path) {
            Ok(config) => {
                if let Some(page) = self.settings.page.as_mut() {
                    page.file = Ok(Box::new(config.clone()));
                }
                let was_broken = self.config_is_broken();
                if was_broken {
                    self.config_problem = None;
                    self.config_error = None;
                }
                self.keymap = std::sync::Arc::clone(&config.keymap);
                self.refresh_function_keys();
                self.apply_look(config);
                if was_broken {
                    let text = self.lang.text(Msg::SettingsConfigReloaded).to_owned();
                    return self.show_notice(text);
                }
                Task::none()
            }
            Err(error) => {
                if let Some(page) = self.settings.page.as_mut() {
                    page.file = Err(error.clone());
                }
                self.report(ConfigProblem::Invalid(error));
                Task::none()
            }
        }
    }

    /// One look of the clock: a file that reads again was repaired.
    pub(in crate::app) fn watch_config(&mut self) -> Task<Message> {
        let Some(path) = self.config_path.as_deref() else {
            return Task::none();
        };
        if self.config_is_broken() && config::load(path).is_ok() {
            return self.reload_config();
        }
        Task::none()
    }

    pub(in crate::app) fn config_watch_subscription(&self) -> Subscription<Message> {
        if self.config_is_broken() && self.config_path.is_some() {
            iced::time::every(WATCH_EVERY).map(|_| Message::ConfigWatchTick)
        } else {
            Subscription::none()
        }
    }
}
