//! Which files came from a mail: looked up by the app in the index when the
//! cursor stops on a file, kept here so that the menu and the footer never ask
//! the index while drawing.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ncrs_core::PanelSide;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::local_time;
use ncrs_ui_kit::hermes_state::{state_label, HermesFileState};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::panel_footer_mail::FooterState;
use ncrs_ui_kit::theme::hermes_state_color;

use crate::action::Action;
use crate::state::Panels;

/// The newest mail a file came from, as the footer names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailReceived {
    pub sender: String,
    pub at: Option<SystemTime>,
}

/// Who got the file by mail from ncrs, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSent {
    pub recipient: String,
    /// The name of the account it went out with.
    pub account: Option<String>,
    pub at: Option<SystemTime>,
}

/// Who filed the file, from the record of the run that did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailFiled {
    pub at: Option<SystemTime>,
    pub rule: Option<String>,
    /// `Some` for a run of mail: it filed by itself or after the user's OK.
    pub automatic: Option<bool>,
}

/// What the index knows of a file, its mail and its filing; at least one of
/// the three is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailOrigin {
    pub received: Option<MailReceived>,
    pub sent: Option<MailSent>,
    pub filed: Option<MailFiled>,
}

/// A time written with one of the date patterns of the language; empty when unknown.
fn written(at: Option<SystemTime>, pattern: Msg, lang: Language) -> String {
    let Some(local) = at.and_then(local_time) else {
        return String::new();
    };
    let mut text = String::new();
    match write!(text, "{}", local.format(lang.text(pattern))) {
        Ok(()) => text,
        Err(_) => String::new(),
    }
}

/// For example `27.11.`.
pub fn day_month(at: Option<SystemTime>, lang: Language) -> String {
    written(at, Msg::FormatDateDayMonth, lang)
}

/// For example `27.11. 14:02`.
pub fn day_month_clock(at: Option<SystemTime>, lang: Language) -> String {
    written(at, Msg::FormatDateShort, lang)
}

/// For example `12.03.2026`.
pub fn day_month_year(at: Option<SystemTime>, lang: Language) -> String {
    written(at, Msg::FormatDateShortWithYear, lang)
}

fn filed_detail(filed: &MailFiled, lang: Language) -> String {
    let date = day_month_clock(filed.at, lang);
    let (template, rule) = match (&filed.rule, filed.automatic) {
        (Some(rule), Some(true)) => (Msg::PanelFooterFiledAutomatic, rule.as_str()),
        (Some(rule), Some(false)) => (Msg::PanelFooterFiledWithOk, rule.as_str()),
        (Some(rule), None) => (Msg::PanelFooterFiledByRule, rule.as_str()),
        (None, _) => (Msg::PanelFooterFiled, ""),
    };
    let text = fill_template(lang.text(template), &[("{date}", &date), ("{rule}", rule)]);
    text.trim_start_matches(" · ").to_owned()
}

/// The day of a mail: "27.11." in the current year, "04.12.2025" in an earlier one.
fn mail_day(at: Option<SystemTime>, now: SystemTime, lang: Language) -> String {
    let year_of =
        |moment: SystemTime| local_time(moment).map(|local| local.format("%Y").to_string());
    match (at.and_then(year_of), year_of(now)) {
        (Some(mail_year), Some(this_year)) if mail_year != this_year => day_month_year(at, lang),
        _ => day_month(at, lang),
    }
}

/// The sentence of the footer and the tooltip of the envelope: who sent the mail the file came with.
pub fn received_text(received: &MailReceived, today: SystemTime, lang: Language) -> String {
    fill_template(
        lang.text(Msg::PanelFooterFromMail),
        &[
            ("{sender}", &received.sender),
            ("{date}", &mail_day(received.at, today, lang)),
        ],
    )
}

pub fn sent_text(sent: &MailSent, lang: Language) -> String {
    let account = sent.account.as_deref().unwrap_or_default();
    let template = if account.is_empty() {
        Msg::PanelFooterSentByMail
    } else {
        Msg::PanelFooterSentByMailFrom
    };
    fill_template(
        lang.text(template),
        &[
            ("{recipient}", &sent.recipient),
            ("{date}", &day_month_clock(sent.at, lang)),
            ("{account}", account),
        ],
    )
}

/// The start of the line under the panel for the file under the cursor: the green state word
/// when the file was filed, then what is known. A rule that filed the file says more than the
/// mail it came with (the envelope tells that), so the sender is left out then.
pub fn footer_with_mail(
    origin: &MailOrigin,
    palette: &Palette,
    today: SystemTime,
    lang: Language,
) -> (Option<FooterState>, String) {
    let mut parts = Vec::new();
    let mut ruled = false;
    let state = origin.filed.as_ref().map(|filed| {
        ruled = filed.rule.is_some();
        let detail = filed_detail(filed, lang);
        if !detail.is_empty() {
            parts.push(detail);
        }
        FooterState {
            word: state_label(HermesFileState::Filed, lang).to_owned(),
            ink: hermes_state_color(palette, HermesFileState::Filed),
        }
    });
    if let (Some(received), false) = (&origin.received, ruled) {
        parts.push(received_text(received, today, lang));
    }
    if let Some(sent) = &origin.sent {
        parts.push(sent_text(sent, lang));
    }
    (state, parts.join(" · "))
}

#[derive(Debug, Default)]
pub struct MailOrigins {
    /// `None`: the index knows no mail for the file.
    known: HashMap<PathBuf, Option<MailOrigin>>,
    asked: HashSet<PathBuf>,
}

impl MailOrigins {
    pub fn record(&mut self, path: PathBuf, origin: Option<MailOrigin>) {
        self.asked.remove(&path);
        self.known.insert(path, origin);
    }

    /// Forgets the "no mail" answers, so that a mail synced since is found.
    pub fn forget_misses(&mut self) {
        self.known.retain(|_, origin| origin.is_some());
    }

    fn is_unasked(&self, path: &Path) -> bool {
        !self.known.contains_key(path) && !self.asked.contains(path)
    }
}

impl Panels {
    /// The file under the cursor of the active panel when it lies on a local
    /// disk: the only kind of file that can have come from a mail.
    pub fn mail_cursor_file(&self) -> Option<&Path> {
        let panel = self.active_panel();
        if panel.is_virtual() {
            return None;
        }
        panel
            .selected_entry()
            .filter(|entry| !entry.is_dir && !entry.is_parent)
            .map(|entry| entry.path.as_path())
    }

    /// Whether the file came by mail or went by mail: it gets the letter mark
    /// in the Hermes column. A file that was only filed has none.
    pub fn has_mail_mark(&self, path: &Path) -> bool {
        self.mail_origins
            .known
            .get(path)
            .and_then(Option::as_ref)
            .is_some_and(|origin| origin.received.is_some() || origin.sent.is_some())
    }

    /// What the envelope in the Hermes column says on hover: who sent the mail the file came
    /// with, and who got it by mail from ncrs. `None` for a file without a mail mark.
    pub fn mail_mark_hint(&self, path: &Path, today: SystemTime, lang: Language) -> Option<String> {
        let origin = self.mail_origins.known.get(path)?.as_ref()?;
        let sentences: Vec<String> = origin
            .received
            .iter()
            .map(|received| received_text(received, today, lang))
            .chain(origin.sent.iter().map(|sent| sent_text(sent, lang)))
            .collect();
        (!sentences.is_empty()).then(|| sentences.join(" · "))
    }

    pub fn mail_origin_of_cursor(&self) -> Option<&MailOrigin> {
        let path = self.mail_cursor_file()?;
        self.mail_origins.known.get(path)?.as_ref()
    }

    /// What the footer of a panel says about its own cursor file, active or not.
    pub fn mail_origin_of_side(&self, side: PanelSide) -> Option<&MailOrigin> {
        let panel = self.panel(side);
        if panel.is_virtual() {
            return None;
        }
        let entry = panel
            .selected_entry()
            .filter(|entry| !entry.is_dir && !entry.is_parent)?;
        self.mail_origins.known.get(&entry.path)?.as_ref()
    }

    /// The question for the app while the cursor stands on a file nobody has
    /// asked about yet.
    pub fn mail_origin_request(&mut self) -> Option<Action> {
        let path = self.mail_cursor_file()?.to_path_buf();
        if !self.mail_origins.is_unasked(&path) {
            return None;
        }
        self.mail_origins.asked.insert(path.clone());
        Some(Action::LookUpMailOrigin(path))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::panel::PanelState;
    use chrono::TimeZone as _;
    use ncrs_core::{FileEntry, PanelSide};
    use ncrs_ui_kit::palette::ThemePreset;

    /// A moment in the local time zone, so the text does not depend on where the test runs.
    pub fn local(month: u32, day: u32, hour: u32, minute: u32) -> Option<SystemTime> {
        chrono::Local
            .with_ymd_and_hms(2026, month, day, hour, minute, 0)
            .single()
            .map(SystemTime::from)
    }

    /// The day the tests take as today.
    pub fn today() -> SystemTime {
        local(11, 29, 12, 0).unwrap()
    }

    fn entry(name: &str) -> FileEntry {
        FileEntry {
            name: name.into(),
            path: Path::new("/data").join(name),
            is_dir: false,
            is_symlink: false,
            is_parent: false,
            size: 0,
            modified: None,
            folder_size: None,
            details: Default::default(),
        }
    }

    fn panels() -> Panels {
        let mut left = PanelState::new(PathBuf::from("/data"));
        left.entries = vec![entry("a.pdf")];
        Panels::new(
            left,
            PanelState::new(PathBuf::from("/other")),
            PanelSide::Left,
        )
    }

    fn received() -> MailReceived {
        MailReceived {
            sender: "Stadtwerke Nord".into(),
            at: local(11, 27, 14, 1),
        }
    }

    fn sent() -> MailSent {
        MailSent {
            recipient: "Steuerbüro Lange".into(),
            account: Some("Privat".into()),
            at: local(11, 27, 14, 20),
        }
    }

    fn filed(rule: Option<&str>, automatic: Option<bool>) -> MailOrigin {
        MailOrigin {
            received: None,
            sent: None,
            filed: Some(MailFiled {
                at: local(11, 27, 14, 2),
                rule: rule.map(str::to_owned),
                automatic,
            }),
        }
    }

    fn footer(origin: &MailOrigin) -> (Option<String>, String) {
        let palette = ThemePreset::Dracula.palette();
        let (state, detail) = footer_with_mail(origin, &palette, today(), Language::German);
        (state.map(|line| line.word), detail)
    }

    #[test]
    fn the_day_of_a_mail_from_an_earlier_year_carries_the_year() {
        let now = today();
        let earlier = chrono::Local
            .with_ymd_and_hms(2025, 12, 4, 9, 0, 0)
            .single()
            .map(SystemTime::from);
        let from = |at| MailReceived {
            sender: "Stadtwerke Nord".into(),
            at,
        };
        assert_eq!(
            received_text(&from(earlier), now, Language::German),
            "Kam per Mail von Stadtwerke Nord, 04.12.2025"
        );
        assert_eq!(
            received_text(&from(local(11, 27, 14, 1)), now, Language::German),
            "Kam per Mail von Stadtwerke Nord, 27.11."
        );
    }

    #[test]
    fn a_file_is_asked_about_once() {
        let mut panels = panels();
        assert_eq!(
            panels.mail_origin_request(),
            Some(Action::LookUpMailOrigin(PathBuf::from("/data/a.pdf")))
        );
        assert_eq!(panels.mail_origin_request(), None);
    }

    #[test]
    fn the_answer_shows_while_the_cursor_stays_on_the_file() {
        let mut panels = panels();
        let origin = MailOrigin {
            received: Some(received()),
            sent: None,
            filed: None,
        };
        panels
            .mail_origins
            .record(PathBuf::from("/data/a.pdf"), Some(origin.clone()));
        assert_eq!(panels.mail_origin_of_cursor(), Some(&origin));
        assert_eq!(panels.mail_origin_request(), None);
    }

    #[test]
    fn the_footer_starts_with_the_state_and_names_the_rule_and_how() {
        assert_eq!(
            footer(&filed(Some("Stadtwerke Nord"), Some(true))),
            (
                Some("Eingeordnet".to_owned()),
                "27.11. 14:02 · Regel Stadtwerke Nord, automatisch".to_owned()
            )
        );
        assert_eq!(
            footer(&filed(Some("Stadtwerke Nord"), Some(false))).1,
            "27.11. 14:02 · Regel Stadtwerke Nord, mit deinem OK"
        );
        assert_eq!(footer(&filed(None, None)).1, "27.11. 14:02");
    }

    #[test]
    fn a_sent_file_names_its_recipient_and_the_time() {
        let origin = MailOrigin {
            received: None,
            sent: Some(sent()),
            filed: None,
        };
        assert_eq!(
            footer(&origin),
            (
                None,
                "Per Mail gesendet an Steuerbüro Lange · 27.11. 14:20 · Privat".to_owned()
            )
        );
    }

    #[test]
    fn a_file_that_was_received_and_sent_says_both_after_the_state() {
        let origin = MailOrigin {
            received: Some(MailReceived {
                sender: "Sparkasse".into(),
                at: local(11, 22, 7, 3),
            }),
            sent: Some(sent()),
            filed: Some(MailFiled {
                at: None,
                rule: None,
                automatic: None,
            }),
        };
        assert_eq!(
            footer(&origin),
            (
                Some("Eingeordnet".to_owned()),
                "Kam per Mail von Sparkasse, 22.11. · Per Mail gesendet an Steuerbüro Lange · 27.11. 14:20 · Privat"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_rule_that_filed_the_file_leaves_the_sender_to_the_envelope() {
        let origin = MailOrigin {
            received: Some(received()),
            sent: None,
            filed: Some(MailFiled {
                at: local(11, 27, 14, 2),
                rule: Some("Stadtwerke Nord".into()),
                automatic: Some(true),
            }),
        };
        assert_eq!(
            footer(&origin).1,
            "27.11. 14:02 · Regel Stadtwerke Nord, automatisch"
        );
    }

    #[test]
    fn the_envelope_names_the_sender_and_the_day_on_hover() {
        let mut panels = panels();
        let path = PathBuf::from("/data/a.pdf");
        panels.mail_origins.record(
            path.clone(),
            Some(MailOrigin {
                received: Some(received()),
                sent: None,
                filed: None,
            }),
        );
        assert_eq!(
            panels
                .mail_mark_hint(&path, today(), Language::German)
                .as_deref(),
            Some("Kam per Mail von Stadtwerke Nord, 27.11.")
        );
    }

    #[test]
    fn a_file_that_came_or_went_by_mail_gets_the_mark_but_a_merely_filed_one_does_not() {
        let mut panels = panels();
        let path = PathBuf::from("/data/a.pdf");
        panels
            .mail_origins
            .record(path.clone(), Some(filed(None, None)));
        assert!(!panels.has_mail_mark(&path));
        assert_eq!(
            panels.mail_mark_hint(&path, today(), Language::German),
            None
        );

        panels.mail_origins.record(
            path.clone(),
            Some(MailOrigin {
                received: Some(received()),
                sent: None,
                filed: None,
            }),
        );
        assert!(panels.has_mail_mark(&path));
    }

    #[test]
    fn a_file_without_a_mail_has_no_origin() {
        let mut panels = panels();
        panels
            .mail_origins
            .record(PathBuf::from("/data/a.pdf"), None);
        assert_eq!(panels.mail_origin_of_cursor(), None);
    }
}
