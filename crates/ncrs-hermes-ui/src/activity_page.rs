//! State of the activity page: the latest runs that moved files, which of them
//! are folded open, the question before an undo, what the last undo came to and
//! the questions about the rules of a mail run that was taken back. No widgets
//! and no tasks; the view is `ui::activity`.

use std::collections::VecDeque;
use std::path::PathBuf;

use ncrs_filing::filing::{
    ActivityBatch, ActivityMail, ActivityRuleStage, ActivityUndo, UndoneFiling, UndoneMail,
};
use ncrs_index::{BatchId, DocumentId, RuleId};

/// How many runs the page lists, until the user asks for all.
pub const MAX_BATCHES: usize = 20;
/// How many runs "Alles zeigen" reads.
pub const ALL_BATCHES: usize = 500;

#[derive(Debug, Clone, PartialEq)]
enum Reading {
    Loading,
    Loaded(Vec<ActivityBatch>),
    Failed(String),
}

/// What taking a run back came to, as the page tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoResult {
    /// The files that stayed where they are.
    pub stayed: Vec<PathBuf>,
    /// Mails that could not go back to their folder.
    pub mails_left: usize,
    /// The mail the undo took back, when it was exactly one.
    pub mail: Option<UndoneMail>,
    /// How many filed files went to the trash.
    pub trashed: usize,
}

/// "Rule <name>: back to "with OK"?"
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleQuestion {
    pub rule: RuleId,
    pub name: String,
    /// What the undone run filed; the reason for the question.
    pub filed: Option<UndoneFiling>,
}

/// How far the first read of a mailbox has come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSyncLine {
    pub account_label: String,
    pub done: usize,
    pub of: usize,
    pub minutes_left: Option<u32>,
}

/// The two views of the page: the runs by day, and the rules that file mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityView {
    #[default]
    Journal,
    Rules,
}

/// A row of the journal a link leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    /// The question about a rule among what waits.
    Question,
    Run(BatchId),
}

/// How many of the newest days with runs are open when the page opens.
const OPEN_DAYS: usize = 3;

/// "Trotzdem zurücklegen…" on a file whose old place is taken: the question with what it knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutBackAsk {
    pub run: BatchId,
    /// The file that stayed.
    pub path: PathBuf,
    /// The place it would go back to.
    pub old_place: PathBuf,
    /// Size and change time of the file that stayed and of the one at the old place.
    pub restored: FileFacts,
    pub existing: FileFacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileFacts {
    pub size: u64,
    pub changed: Option<std::time::SystemTime>,
}

impl FileFacts {
    pub fn of(path: &std::path::Path) -> Self {
        let found = std::fs::metadata(path).ok();
        Self {
            size: found.as_ref().map_or(0, std::fs::Metadata::len),
            changed: found.and_then(|meta| meta.modified().ok()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityPage {
    reading: Reading,
    view: ActivityView,
    filter: String,
    /// Days whose open or shut state the user turned against the default.
    day_toggles: Vec<i64>,
    putting_back: Option<PutBackAsk>,
    /// The run whose undo `result` tells about.
    result_run: Option<BatchId>,
    utc_times: bool,
    /// The mail accounts, `(id, name)`: a mail run names the account it filed.
    accounts: Vec<(String, String)>,
    asking: Option<BatchId>,
    /// "Rückgängig" on one mail of a run: the run and the mail.
    asking_mail: Option<(BatchId, DocumentId)>,
    /// The rules that work on mail, with their stage.
    stages: Vec<ActivityRuleStage>,
    /// An undo is under way.
    undoing: bool,
    /// The run the undo under way takes back; `None` for one mail of a run.
    undoing_run: Option<BatchId>,
    result: Option<UndoResult>,
    questions: VecDeque<RuleQuestion>,
    /// The mail accounts with trouble, each worded "Firma: Passwort abgelehnt".
    mailbox_trouble: Vec<String>,
    mail_synced_at: Option<std::time::SystemTime>,
    mail_sync: Option<MailSyncLine>,
    /// Mails of the open mail list that wait in the plan for the user's OK.
    mail_planned: usize,
    /// Pairs of rules that fit the same attachment of the open mail plan.
    rule_conflicts: Vec<(RuleId, RuleId)>,
    /// How many attachments of the open mail plan wait on each rule.
    rule_planned: Vec<(RuleId, usize)>,
    shows_all: bool,
    /// The day of the oldest run that exists, when runs older than the listed ones do.
    older_runs_until: Option<i64>,
    now: std::time::SystemTime,
    /// The button of the detail pane the keyboard is on; `None` while it is in the list.
    detail_focus: Option<usize>,
    /// What the list was asked to bring under the cursor; the app moves the cursor and takes it.
    reveal: Option<Reveal>,
}

impl ActivityPage {
    pub fn new() -> Self {
        Self {
            reading: Reading::Loading,
            view: ActivityView::Journal,
            filter: String::new(),
            day_toggles: Vec::new(),
            putting_back: None,
            result_run: None,
            utc_times: false,
            accounts: Vec::new(),
            asking: None,
            asking_mail: None,
            stages: Vec::new(),
            undoing: false,
            undoing_run: None,
            result: None,
            questions: VecDeque::new(),
            mailbox_trouble: Vec::new(),
            mail_synced_at: None,
            mail_sync: None,
            mail_planned: 0,
            rule_conflicts: Vec::new(),
            rule_planned: Vec::new(),
            shows_all: false,
            older_runs_until: None,
            now: std::time::SystemTime::now(),
            detail_focus: None,
            reveal: None,
        }
    }

    /// The moment "Heute" and "Gestern" are counted from; fixed for pictures.
    pub fn with_now(mut self, now: std::time::SystemTime) -> Self {
        self.now = now;
        self
    }

    pub fn now(&self) -> std::time::SystemTime {
        self.now
    }

    /// How many runs to read: the first ones, or every one after "Alles zeigen".
    pub fn limit(&self) -> usize {
        if self.shows_all {
            ALL_BATCHES
        } else {
            MAX_BATCHES
        }
    }

    pub fn show_all(&mut self) {
        self.shows_all = true;
    }

    /// There may be older runs than the ones listed.
    pub fn has_older_runs(&self) -> bool {
        let listed_oldest = self.batches().iter().map(|batch| batch.at).min();
        !self.shows_all
            && matches!(
                (self.older_runs_until, listed_oldest),
                (Some(oldest), Some(listed)) if oldest < listed
            )
    }

    /// The moment of the oldest run that exists, once the journal said it.
    pub fn set_older_runs_until(&mut self, oldest: Option<i64>) {
        self.older_runs_until = oldest;
    }

    pub fn with_older_runs_until(mut self, oldest: i64) -> Self {
        self.older_runs_until = Some(oldest);
        self
    }

    /// The moment of the oldest run the "Alles zeigen" line names.
    pub fn oldest_run_at(&self) -> Option<i64> {
        self.older_runs_until
            .or_else(|| self.batches().iter().map(|batch| batch.at).min())
    }

    /// The question about a rule opens, as it does after an undo that touched the rule.
    pub fn ask_rule(&mut self, question: RuleQuestion) {
        self.questions.push_back(question);
    }

    /// The account (by its name) has a rejected password or another trouble.
    pub fn account_has_trouble(&self, account: &str) -> bool {
        let name = self.account_name(account);
        self.mailbox_trouble
            .iter()
            .any(|trouble| trouble.split_once(':').is_some_and(|(who, _)| who == name))
    }

    pub fn with_mailbox_trouble(mut self, trouble: Vec<String>) -> Self {
        self.mailbox_trouble = trouble;
        self
    }

    pub fn set_mailbox_trouble(&mut self, trouble: Vec<String>) {
        self.mailbox_trouble = trouble;
    }

    /// When the mailboxes were last read, for the line "Postfächer: Abgleich 14:19".
    pub fn set_mail_synced_at(&mut self, at: Option<std::time::SystemTime>) {
        self.mail_synced_at = at;
    }

    /// The first read of a mailbox that is running, for the line "Privat: Abgleich 412 von 2.876".
    pub fn set_mail_sync(&mut self, sync: Option<MailSyncLine>) {
        self.mail_sync = sync;
    }

    pub fn mail_sync(&self) -> Option<&MailSyncLine> {
        self.mail_sync.as_ref()
    }

    pub fn mail_synced_at(&self) -> Option<std::time::SystemTime> {
        self.mail_synced_at
    }

    pub fn set_mail_planned(&mut self, planned: usize) {
        self.mail_planned = planned;
    }

    pub fn mail_planned(&self) -> usize {
        self.mail_planned
    }

    pub fn set_rule_planned(&mut self, planned: Vec<(RuleId, usize)>) {
        self.rule_planned = planned;
    }

    pub fn planned_on(&self, rule: RuleId) -> usize {
        self.rule_planned
            .iter()
            .find(|(listed, _)| *listed == rule)
            .map_or(0, |(_, count)| *count)
    }

    pub fn set_rule_conflicts(&mut self, conflicts: Vec<(RuleId, RuleId)>) {
        self.rule_conflicts = conflicts;
    }

    /// The name of a rule that fits the same mail as `rule`; the rule may not run by itself.
    pub fn conflicting_rule_name(&self, rule: RuleId) -> Option<&str> {
        let (_, other) = self
            .rule_conflicts
            .iter()
            .find(|(first, _)| *first == rule)?;
        self.stages
            .iter()
            .find(|stage| stage.rule == *other)
            .map(|stage| stage.name.as_str())
    }

    pub fn mailbox_trouble(&self) -> &[String] {
        &self.mailbox_trouble
    }

    /// Writes the times of the runs in UTC instead of the local zone, for
    /// pictures that must not depend on the zone of the machine.
    pub fn in_utc(mut self) -> Self {
        self.utc_times = true;
        self
    }

    pub fn with_accounts(mut self, accounts: Vec<(String, String)>) -> Self {
        self.accounts = accounts;
        self
    }

    /// The name the user gave the account; its id when it is not known.
    pub fn account_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.accounts
            .iter()
            .find(|(known, _)| known == id)
            .map_or(id, |(_, name)| name.as_str())
    }

    /// "Heute 14:02", "Gestern 09:12", "25.11. 18:40".
    pub fn short_time(&self, at: i64, lang: ncrs_i18n::Language) -> String {
        use chrono::TimeZone as _;
        let Some(moment) = chrono::DateTime::<chrono::Utc>::from_timestamp(at, 0) else {
            return String::new();
        };
        if !self.utc_times {
            return ncrs_ui_kit::format::stamp_short_of(
                u64::try_from(at).ok().map(|seconds| {
                    std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds)
                }),
                self.now,
                lang,
            );
        }
        let as_written = |when: chrono::DateTime<chrono::Utc>| {
            chrono::Local
                .from_local_datetime(&when.naive_utc())
                .single()
        };
        let now = chrono::DateTime::<chrono::Utc>::from(self.now);
        match (as_written(moment), as_written(now)) {
            (Some(at_local), Some(now_local)) => {
                ncrs_ui_kit::format::stamp_short(at_local, now_local, lang)
            }
            _ => String::new(),
        }
    }

    /// [`Self::short_time`] without the clock: "Heute", "Gestern", "25.11.".
    pub fn short_day(&self, at: i64, lang: ncrs_i18n::Language) -> String {
        let stamp = self.short_time(at, lang);
        stamp
            .rsplit_once(' ')
            .map_or(stamp.clone(), |(day, _clock)| day.to_owned())
    }

    /// "14:02": the clock time of a moment.
    pub fn clock(&self, at: i64) -> String {
        use chrono::TimeZone as _;
        if self.utc_times {
            return chrono::DateTime::<chrono::Utc>::from_timestamp(at, 0)
                .map(|when| when.format("%H:%M").to_string())
                .unwrap_or_default();
        }
        chrono::Local
            .timestamp_opt(at, 0)
            .single()
            .map(|when| when.format("%H:%M").to_string())
            .unwrap_or_default()
    }

    pub fn time_text(&self, at: Option<std::time::SystemTime>) -> String {
        if !self.utc_times {
            return ncrs_ui_kit::format::time(at);
        }
        at.map(|moment| {
            chrono::DateTime::<chrono::Utc>::from(moment)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
    }

    pub fn loaded(&mut self, batches: Vec<ActivityBatch>) {
        self.reading = Reading::Loaded(batches);
    }

    pub fn failed(&mut self, detail: String) {
        self.reading = Reading::Failed(detail);
    }

    pub fn is_loading(&self) -> bool {
        self.reading == Reading::Loading
    }

    pub fn problem(&self) -> Option<&str> {
        match &self.reading {
            Reading::Failed(detail) => Some(detail),
            Reading::Loading | Reading::Loaded(_) => None,
        }
    }

    pub fn batches(&self) -> &[ActivityBatch] {
        match &self.reading {
            Reading::Loaded(batches) => batches,
            Reading::Loading | Reading::Failed(_) => &[],
        }
    }

    pub fn batch(&self, run: BatchId) -> Option<&ActivityBatch> {
        self.batches().iter().find(|batch| batch.run == run)
    }

    pub fn view(&self) -> ActivityView {
        self.view
    }

    pub fn switch_view(&mut self, view: ActivityView) {
        self.view = view;
        self.filter.clear();
        self.detail_focus = None;
    }

    pub fn detail_focus(&self) -> Option<usize> {
        self.detail_focus
    }

    pub fn set_detail_focus(&mut self, focus: Option<usize>) {
        self.detail_focus = focus;
    }

    /// The journal shows that row under the cursor next: the view switches, a shut day opens.
    pub fn reveal(&mut self, target: Reveal) {
        self.switch_view(ActivityView::Journal);
        if let Reveal::Run(run) = target {
            if let Some(at) = self.batch(run).map(|batch| batch.at) {
                self.set_day_open(self.day_of(at), true);
            }
        }
        self.reveal = Some(target);
    }

    pub fn take_reveal(&mut self) -> Option<Reveal> {
        self.reveal.take()
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn set_filter(&mut self, filter: String) {
        self.filter = filter;
    }

    /// The day a moment falls on, as a day number the days are told apart by.
    pub fn day_of(&self, at: i64) -> i64 {
        use chrono::{Datelike as _, TimeZone as _};
        let day = if self.utc_times {
            chrono::DateTime::<chrono::Utc>::from_timestamp(at, 0).map(|when| when.date_naive())
        } else {
            chrono::Local
                .timestamp_opt(at, 0)
                .single()
                .map(|when| when.date_naive())
        };
        day.map_or(0, |date| i64::from(date.num_days_from_ce()))
    }

    /// The newest days with runs: open when the page opens, the older ones shut.
    fn default_open_days(&self) -> Vec<i64> {
        let mut days: Vec<i64> = self
            .batches()
            .iter()
            .map(|batch| self.day_of(batch.at))
            .collect();
        days.sort_unstable_by(|first, second| second.cmp(first));
        days.dedup();
        days.truncate(OPEN_DAYS);
        days
    }

    /// A day is open when it is one of the newest, or the user opened it, unless the user shut it.
    pub fn day_is_open(&self, day: i64) -> bool {
        self.default_open_days().contains(&day) != self.day_toggles.contains(&day)
    }

    pub fn set_day_open(&mut self, day: i64, open: bool) {
        if self.day_is_open(day) == open {
            return;
        }
        match self.day_toggles.iter().position(|turned| *turned == day) {
            Some(at) => {
                self.day_toggles.remove(at);
            }
            None => self.day_toggles.push(day),
        }
    }

    pub fn toggle_day(&mut self, day: i64) {
        self.set_day_open(day, !self.day_is_open(day));
    }

    /// The question before a file goes back to a place that is taken opens.
    pub fn ask_put_back(&mut self, ask: PutBackAsk) {
        self.putting_back = Some(ask);
    }

    pub fn put_back_ask(&self) -> Option<&PutBackAsk> {
        self.putting_back.as_ref()
    }

    pub fn cancel_put_back(&mut self) -> bool {
        self.putting_back.take().is_some()
    }

    /// The run an undo just took back, for the line of its result in the detail.
    pub fn result_run(&self) -> Option<BatchId> {
        self.result_run
    }

    /// The rules whose mail the rule `rule` shares: the other rules that fit the same attachment.
    pub fn overlapping_rule_names(&self, rule: RuleId) -> Vec<&str> {
        self.rule_conflicts
            .iter()
            .filter_map(|(first, second)| {
                let other = if *first == rule {
                    *second
                } else if *second == rule {
                    *first
                } else {
                    return None;
                };
                self.stages
                    .iter()
                    .find(|stage| stage.rule == other)
                    .map(|stage| stage.name.as_str())
            })
            .collect()
    }

    /// "Rückgängig" on a run: the question with its preview opens.
    pub fn ask_undo(&mut self, run: BatchId) {
        if !self.undoing && self.batch(run).is_some_and(|batch| !batch.undone) {
            self.asking = Some(run);
            self.result = None;
        }
    }

    pub fn asked_batch(&self) -> Option<&ActivityBatch> {
        self.batch(self.asking?)
    }

    /// "Rückgängig" on one mail of a run that is still filed.
    pub fn ask_undo_mail(&mut self, run: BatchId, mail: DocumentId) {
        let is_filed = self
            .batch(run)
            .filter(|batch| !batch.undone)
            .and_then(|batch| batch.mail.as_ref())
            .and_then(|mail_run| mail_run.mails.iter().find(|listed| listed.mail == mail))
            .is_some_and(|listed| !listed.is_undone);
        if !self.undoing && is_filed {
            self.asking_mail = Some((run, mail));
            self.result = None;
        }
    }

    /// The mail the question before an undo of one mail is about.
    pub fn asked_mail(&self) -> Option<(&ActivityBatch, &ActivityMail)> {
        let (run, mail) = self.asking_mail?;
        let batch = self.batch(run)?;
        let listed = batch
            .mail
            .as_ref()?
            .mails
            .iter()
            .find(|listed| listed.mail == mail)?;
        Some((batch, listed))
    }

    /// The question about one mail was answered with yes.
    pub fn begin_undo_mail(&mut self) -> Option<(BatchId, DocumentId)> {
        let asked = self.asking_mail.take()?;
        self.undoing = true;
        Some(asked)
    }

    /// The question before an undo is closed. True when one was up.
    pub fn cancel_undo(&mut self) -> bool {
        let mail = self.asking_mail.take().is_some();
        self.asking.take().is_some() || mail
    }

    pub fn set_stages(&mut self, stages: Vec<ActivityRuleStage>) {
        self.stages = stages;
    }

    pub fn stages(&self) -> &[ActivityRuleStage] {
        &self.stages
    }

    /// The question was answered with yes: the run to take back.
    pub fn begin_undo(&mut self) -> Option<BatchId> {
        let run = self.asking.take()?;
        self.undoing = true;
        self.undoing_run = Some(run);
        Some(run)
    }

    pub fn is_undoing(&self) -> bool {
        self.undoing
    }

    /// The run the page is taking back right now.
    pub fn undoing_run(&self) -> Option<BatchId> {
        self.undoing_run
    }

    pub fn undone(&mut self, report: &ActivityUndo) {
        self.undoing = false;
        self.mark_taken_back(report);
        self.result = Some(UndoResult {
            stayed: report.stayed.clone(),
            mails_left: report.mails_left.len(),
            mail: match report.undone_mails.as_slice() {
                [only] => Some(only.clone()),
                _ => None,
            },
            trashed: report.undone,
        });
        self.questions
            .extend(report.ask_rules.iter().map(|asked| RuleQuestion {
                rule: asked.rule,
                name: asked.name.clone(),
                filed: asked.filed.clone(),
            }));
    }

    /// The row of the run shows "rückgängig gemacht" at once, before the runs
    /// are read again; a file that stayed does not keep the run open, only a
    /// mail that could not go back does.
    fn mark_taken_back(&mut self, report: &ActivityUndo) {
        let Some(run) = self.undoing_run.take() else {
            self.result_run = None;
            return;
        };
        self.result_run = Some(run);
        if !report.mails_left.is_empty() {
            return;
        }
        if let Reading::Loaded(batches) = &mut self.reading {
            if let Some(batch) = batches.iter_mut().find(|batch| batch.run == run) {
                batch.undone = true;
                if let Some(mail) = batch.mail.as_mut() {
                    for listed in &mut mail.mails {
                        listed.is_undone = true;
                    }
                }
            }
        }
    }

    pub fn undo_failed(&mut self) {
        self.undoing = false;
        self.undoing_run = None;
    }

    pub fn result(&self) -> Option<&UndoResult> {
        self.result.as_ref()
    }

    pub fn question(&self) -> Option<&RuleQuestion> {
        self.questions.front()
    }

    pub fn take_question(&mut self) -> Option<RuleQuestion> {
        self.questions.pop_front()
    }

    pub fn dialog_is_open(&self) -> bool {
        self.asking.is_some() || self.asking_mail.is_some() || self.putting_back.is_some()
    }

    /// Enter answers the question that is up with its default, "Abbrechen". Not while the
    /// keyboard is in the detail pane: there Enter presses the button it is on, and a question
    /// in a dialog still takes it.
    pub fn enter_cancels(&self) -> bool {
        self.putting_back.is_some()
            || ((self.asking.is_some() || self.asking_mail.is_some())
                && self.detail_focus.is_none())
    }
}

impl Default for ActivityPage {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use ncrs_filing::filing::AskedRule;
    use ncrs_index::BatchKind;

    use super::*;

    fn run(number: i64, undone: bool) -> ActivityBatch {
        ActivityBatch {
            kind: BatchKind::Hermes,
            run: BatchId::from_number(number),
            at: 0,
            undone,
            undone_at: None,
            moves: Vec::new(),
            stayed: Vec::new(),
            stayed_why: Vec::new(),
            name: None,
            mail: None,
        }
    }

    fn page() -> ActivityPage {
        let mut page = ActivityPage::new();
        page.loaded(vec![run(1, false), run(2, true)]);
        page
    }

    #[test]
    fn a_rule_that_fits_the_same_mail_as_another_names_it() {
        let (first, second) = (RuleId::from_number(1), RuleId::from_number(2));
        let mut page = page();
        page.set_stages(vec![
            stage_named(first, "Meyer Rechnungen"),
            stage_named(second, "Mahnungen"),
        ]);
        assert_eq!(page.conflicting_rule_name(first), None);
        page.set_rule_conflicts(vec![(first, second), (second, first)]);
        assert_eq!(page.conflicting_rule_name(first), Some("Mahnungen"));
        assert_eq!(page.conflicting_rule_name(second), Some("Meyer Rechnungen"));
    }

    fn stage_named(rule: RuleId, name: &str) -> ActivityRuleStage {
        ActivityRuleStage {
            rule,
            name: name.to_owned(),
            mail: ncrs_index::RuleMail {
                move_to_folder: None,
                stage: ncrs_index::RuleStage::WithOk,
                unchanged_oks: 0,
            },
            account: None,
            filed_mails: 0,
            taken_back: 0,
            automatic_since: None,
            spec: ncrs_index::RuleSpec::default(),
        }
    }

    #[test]
    fn only_a_run_that_is_not_undone_can_be_asked_about() {
        let mut page = page();
        page.ask_undo(BatchId::from_number(2));
        assert!(!page.dialog_is_open());
        page.ask_undo(BatchId::from_number(1));
        assert!(page.dialog_is_open());
        assert!(page.cancel_undo());
        assert!(!page.dialog_is_open());
    }

    fn report(stayed: Vec<PathBuf>, mails_left: Vec<(DocumentId, String)>) -> ActivityUndo {
        ActivityUndo {
            undone: 1,
            left: stayed.len(),
            mails_moved_back: 0,
            mails_left,
            stayed,
            undone_mails: Vec::new(),
            ask_rules: Vec::new(),
        }
    }

    #[test]
    fn a_run_is_undone_after_its_undo_even_when_a_file_stayed() {
        let mut page = page();
        let first = BatchId::from_number(1);
        page.ask_undo(first);
        assert_eq!(page.begin_undo(), Some(first));
        page.undone(&report(vec![PathBuf::from("/a/stayed.pdf")], Vec::new()));
        assert!(page.batch(first).is_some_and(|batch| batch.undone));
        assert!(page.result().is_some_and(|result| result.stayed.len() == 1));
        page.ask_undo(first);
        assert!(!page.dialog_is_open());
    }

    #[test]
    fn a_run_whose_mail_could_not_go_back_stays_open() {
        let mut page = page();
        let first = BatchId::from_number(1);
        page.ask_undo(first);
        page.begin_undo();
        page.undone(&report(
            Vec::new(),
            vec![(DocumentId::from_number(7), "offline".to_owned())],
        ));
        assert!(page.batch(first).is_some_and(|batch| !batch.undone));
    }

    #[test]
    fn an_undone_run_asks_per_rule_and_leaving_it_changes_nothing_else() {
        let mut page = page();
        page.ask_undo(BatchId::from_number(1));
        assert_eq!(page.begin_undo(), Some(BatchId::from_number(1)));
        let rule = RuleId::unused_in(&[]);
        page.undone(&ActivityUndo {
            undone: 1,
            left: 0,
            mails_moved_back: 1,
            mails_left: Vec::new(),
            stayed: Vec::new(),
            undone_mails: Vec::new(),
            ask_rules: vec![AskedRule {
                rule,
                name: "Rechnungen".to_owned(),
                filed: Some(UndoneFiling {
                    at: 1_764_000_000,
                    subject: "Auftragsbestätigung".to_owned(),
                    file: None,
                    kind: None,
                }),
            }],
        });
        assert!(!page.is_undoing());
        assert_eq!(page.question().map(|asked| asked.rule), Some(rule));
        assert_eq!(
            page.question()
                .and_then(|asked| asked.filed.as_ref())
                .map(|filed| filed.subject.as_str()),
            Some("Auftragsbestätigung")
        );
        assert_eq!(
            page.take_question().map(|asked| asked.name).as_deref(),
            Some("Rechnungen")
        );
        assert!(!page.dialog_is_open());
    }

    #[test]
    fn older_runs_known_to_exist_show_the_link_and_name_their_oldest_day() {
        let mut page = ActivityPage::new();
        let mut listed = run(1, false);
        listed.at = 5_000;
        page.loaded(vec![listed]);
        assert!(!page.has_older_runs());
        page.set_older_runs_until(Some(1_000));
        assert!(page.has_older_runs());
        assert_eq!(page.oldest_run_at(), Some(1_000));
        page.show_all();
        assert!(!page.has_older_runs());
    }
}
