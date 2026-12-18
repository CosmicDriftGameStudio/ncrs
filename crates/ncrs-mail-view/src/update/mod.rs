//! The mail tab: what a message does to the state, what is asked of the app, and the calls on
//! the mail source that run off the interface thread.

use iced::Task;
use ncrs_index::DocumentId;
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page_scroll::{scroll_page_by, scroll_page_to_edge};
use ncrs_ui_kit::row_scroll::focused_row_into_view;

use crate::action::Action;
use crate::compose;
use crate::ctx::Ctx;
mod attachments;
mod filing_ask;
mod jobs;
mod moves;
mod row_menu;
mod target_pick;
use attachments::{ask_save, conflict_side, conflict_toggle_all};
pub use filing_ask::{FilingAsk, FilingOption, FilingRow};
pub use jobs::{job_task, run_job, Job};
use moves::{
    accept_delete, ask_delete, ask_move, can_act_on, move_mails, pick_folder, refusal,
    remember_undo, undo,
};
use ncrs_i18n::Msg;
use row_menu::{enter_row_menu, measure_row, open_row_menu, pick_row_entry, step_row_menu};
pub use target_pick::TargetPick;

use crate::message::{Done, Message, Scope};
use crate::source::{AccountState, MailEvent, MailItem, MailRef, SourceError};
use crate::state::{Failure, Mode, MovePicker, Pane, PickerPurpose, State};

pub type Outcome = (Task<Message>, Vec<Action>);

/// The scrollable of the mail list.
pub const LIST_ID: &str = "mail-list";
/// The scrollable of the mail read big.
pub const READ_ID: &str = "mail-read";

/// The scrollable of the mail in the other panel.
pub const PREVIEW_ID: &str = "mail-preview";

const PAGE_ROWS: usize = 12;
const SCROLL_STEP: f32 = 48.0;

fn quiet(task: Task<Message>) -> Outcome {
    (task, Vec::new())
}

fn nothing() -> Outcome {
    quiet(Task::none())
}

/// The source of the filing plan of the open folder, when the folder is set up as one.
fn plan_source(state: &State, ctx: &Ctx) -> Option<ncrs_intake::MailSortSource> {
    state.plan_among(&ctx.plan_sources).cloned()
}

fn ask(action: Action) -> Outcome {
    (Task::none(), vec![action])
}

/// The tab on `scope`: the mailboxes are read first, the list follows.
pub fn open(scope: Scope, ctx: &Ctx) -> (State, Task<Message>) {
    let state = State::new(scope, Mode::List);
    (state, job_task(ctx, Job::Boxes))
}

/// The tab that reads `mail` big, with the list of its folder behind it for ⌥↓ and ⌥↑.
pub fn open_reading(mail: MailRef, ctx: &Ctx) -> (State, Task<Message>) {
    let mut state = State::new(
        Scope::Folder {
            account: mail.account.clone(),
            folder: mail.folder.clone(),
        },
        Mode::Reading,
    );
    state.pending_cursor = Some(mail.id);
    state.back_to_list = true;
    (state, job_task(ctx, Job::Boxes))
}

/// The menu for a file that came and left by mail: which of its mails to show. Each mail comes
/// with the line that names it.
fn which_mail_picker(mails: Vec<(MailRef, String)>) -> MovePicker {
    MovePicker {
        purpose: PickerPurpose::WhichMail(mails.iter().map(|(mail, _)| mail.clone()).collect()),
        folders: mails
            .into_iter()
            .map(|(mail, line)| (mail.id.number().to_string(), line))
            .collect(),
        cursor: 0,
    }
}

fn scope_folders(state: &State) -> Vec<(String, String)> {
    match &state.scope {
        Scope::AllInboxes => state
            .mailboxes
            .iter()
            .filter(|mailbox| mailbox.is_inbox)
            .map(|mailbox| (mailbox.account.clone(), mailbox.folder.clone()))
            .collect(),
        Scope::Folder { account, folder } => vec![(account.clone(), folder.clone())],
    }
}

/// The call that reads the list the state is waiting for.
pub fn list_job(state: &State) -> Job {
    Job::List {
        generation: state.generation,
        folders: scope_folders(state),
    }
}

fn start_list(state: &mut State, ctx: &Ctx) -> Task<Message> {
    state.generation += 1;
    state.loading = true;
    job_task(ctx, list_job(state))
}

fn scroll_to_cursor() -> Task<Message> {
    focused_row_into_view(LIST_ID)
}

fn load_body(state: &mut State, ctx: &Ctx) -> Task<Message> {
    state.attachment_cursor = 0;
    state.earlier_cursor = 0;
    state.body = None;
    state.stored_shown = false;
    match state.current() {
        Some(item) => Task::batch([job_task(ctx, Job::Body(item.id)), scroll_to_cursor()]),
        None => Task::none(),
    }
}

fn set_cursor(state: &mut State, index: usize, ctx: &Ctx) -> Outcome {
    let last = state.items.len().saturating_sub(1);
    let target = index.min(last);
    if target == state.cursor && state.body.is_some() {
        return nothing();
    }
    state.cursor = target;
    quiet(load_body(state, ctx))
}

fn move_cursor(state: &mut State, delta: isize, ctx: &Ctx) -> Outcome {
    let target = state.cursor.saturating_add_signed(delta);
    set_cursor(state, target, ctx)
}

fn jump(state: &mut State, to_end: bool, ctx: &Ctx) -> Outcome {
    let target = if to_end {
        state.items.len().saturating_sub(1)
    } else {
        0
    };
    set_cursor(state, target, ctx)
}

pub fn note_error(state: &mut State, account: Option<&str>, error: SourceError, ctx: &Ctx) {
    let named = account.map(str::to_owned).or_else(|| {
        state
            .scope_accounts()
            .first()
            .map(|first| (*first).to_owned())
    });
    if let Some(named_account) = named {
        let after = state.account_state(&named_account).after(&error, ctx.now);
        state.account_states.insert(named_account, after);
    }
    match error {
        SourceError::PasswordRejected
        | SourceError::SignInExpired
        | SourceError::KeychainRefused
        | SourceError::Unreachable { .. } => {}
        SourceError::NoIndex => state.no_index = true,
        SourceError::NotFound | SourceError::Failed(_) | SourceError::Interrupted => {
            state.failure = Some(Failure::Source(error));
        }
    }
}

/// The account cannot be reached: nothing is done and nothing is queued.
fn offline_failure(state: &State, account: &str) -> Option<Failure> {
    (!state.account_state(account).is_ready()).then(|| Failure::Offline {
        account_label: state
            .mailboxes
            .iter()
            .find(|mailbox| mailbox.account == account)
            .map_or_else(
                || account.to_owned(),
                |mailbox| mailbox.account_label.clone(),
            ),
    })
}

fn show_chosen_mail(state: &mut State, mails: Vec<MailRef>, key: &str, ctx: &Ctx) -> Outcome {
    let Some(mail) = mails
        .into_iter()
        .find(|mail| mail.id.number().to_string() == key)
    else {
        return nothing();
    };
    let outcome = choose_scope(
        state,
        Scope::Folder {
            account: mail.account.clone(),
            folder: mail.folder.clone(),
        },
        ctx,
    );
    state.pending_cursor = Some(mail.id);
    state.mode = Mode::Reading;
    state.back_to_list = true;
    outcome
}

fn previewing(state: &State) -> bool {
    state.mode == Mode::List && state.focus == Pane::Preview
}

/// The keys of the list scroll the mail in the other panel while it has the focus.
fn scroll_preview(state: &mut State, message: &Message, ctx: &Ctx) -> Outcome {
    let attachments = state.body().map_or(0, |body| body.attachments.len());
    if attachments > 0 {
        match message {
            Message::Up => {
                state.attachment_cursor = state.attachment_cursor.saturating_sub(1);
                return nothing();
            }
            Message::Down => {
                state.attachment_cursor = (state.attachment_cursor + 1).min(attachments - 1);
                return nothing();
            }
            _ => {}
        }
    }
    let page = (ctx.window.height * 0.7).max(SCROLL_STEP);
    quiet(match message {
        Message::Up => scroll_page_by(PREVIEW_ID, -SCROLL_STEP),
        Message::Down => scroll_page_by(PREVIEW_ID, SCROLL_STEP),
        Message::PageUp => scroll_page_by(PREVIEW_ID, -page),
        Message::PageDown => scroll_page_by(PREVIEW_ID, page),
        Message::First => scroll_page_to_edge(PREVIEW_ID, false),
        _ => scroll_page_to_edge(PREVIEW_ID, true),
    })
}

fn switch_pane() -> Outcome {
    ask(Action::SwitchPanel)
}

fn toggle_mark(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.mode != Mode::List {
        return nothing();
    }
    let Some(id) = state.current().map(|item| item.id) else {
        return nothing();
    };
    match state.marked.iter().position(|marked| *marked == id) {
        Some(place) => {
            state.marked.remove(place);
        }
        None => state.marked.push(id),
    }
    move_cursor(state, 1, ctx)
}

/// Enter on a mail: its content opens in the other panel, which keeps its folder underneath, and
/// the keys go there.
fn open_preview(state: &mut State) -> Outcome {
    if state.current().is_none() {
        return nothing();
    }
    state.preview_open = true;
    state.focus = Pane::Preview;
    state.attachment_cursor = 0;
    ask(Action::OpenedPreview)
}

/// Enter or F3 on a mail: it is read big, and Esc comes back to this list on this mail.
fn open_big(state: &mut State) -> Outcome {
    if state.current().is_some() {
        state.mode = Mode::Reading;
        state.back_to_list = true;
        state.focus = Pane::List;
    }
    nothing()
}

pub fn choose_scope(state: &mut State, scope: Scope, ctx: &Ctx) -> Outcome {
    state.scope = scope;
    state.items.clear();
    state.cursor = 0;
    state.body = None;
    state.sync = None;
    state.sync_started = None;
    state.failure = None;
    state.pending_cursor = None;
    state.marked.clear();
    state.focus = Pane::List;
    state.preview_open = false;
    quiet(start_list(state, ctx))
}

fn enter(state: &mut State, ctx: &Ctx) -> Outcome {
    let has_mail = state.current().is_some();
    match (state.mode, has_mail) {
        (Mode::List, true) if previewing(state) => open_big(state),
        (Mode::List, true) => open_preview(state),
        (Mode::List, false) => plan_source(state, ctx)
            .map_or_else(nothing, |source| ask(Action::OpenFilingPlan(source))),
        (Mode::Reading, _) => open_earlier(state, state.earlier_cursor),
        _ => nothing(),
    }
}

/// The page of a mail read big shows the table of earlier mails: the arrows walk it.
fn reading_earlier(state: &State) -> bool {
    state.mode == Mode::Reading && state.body().is_some_and(|body| !body.earlier.is_empty())
}

fn move_earlier(state: &mut State, delta: isize) -> Outcome {
    let last = state
        .body()
        .map_or(0, |body| body.earlier.len().saturating_sub(1));
    state.earlier_cursor = state.earlier_cursor.saturating_add_signed(delta).min(last);
    nothing()
}

/// The earlier mail of the sender at `place` is read in this tab.
fn open_earlier(state: &State, place: usize) -> Outcome {
    state
        .body()
        .and_then(|body| body.earlier.get(place))
        .map_or_else(nothing, |earlier| ask(Action::ShowMail(earlier.id)))
}

fn escape(state: &mut State) -> Outcome {
    if state.compose.is_some() {
        return compose::escape(state);
    }
    if state.confirm.take().is_some()
        || filing_ask::close(state)
        || state.target_pick.take().is_some()
        || state.move_picker.take().is_some()
        || state.row_menu.take().is_some()
    {
        return nothing();
    }
    if state.preview_open && state.mode == Mode::List {
        state.preview_open = false;
        state.focus = Pane::List;
        return ask(Action::ClosedPreview);
    }
    if state.mode == Mode::Reading && state.back_to_list {
        state.mode = Mode::List;
        state.back_to_list = false;
        return nothing();
    }
    ask(Action::Closed)
}

fn listed(
    state: &mut State,
    generation: u64,
    result: Result<Vec<MailItem>, SourceError>,
    ctx: &Ctx,
) -> Outcome {
    if generation != state.generation {
        return nothing();
    }
    state.loading = false;
    match result {
        Ok(items) => {
            let keep = state
                .pending_cursor
                .take()
                .or_else(|| state.current().map(|item| item.id));
            let before = state.current().map(|item| item.id);
            state.items = items;
            let kept: Vec<DocumentId> = state
                .marked
                .iter()
                .copied()
                .filter(|id| state.items.iter().any(|item| item.id == *id))
                .collect();
            state.marked = kept;
            state.cursor = keep
                .and_then(|id| state.items.iter().position(|item| item.id == id))
                .unwrap_or_else(|| state.cursor.min(state.items.len().saturating_sub(1)));
            let after = state.current().map(|item| item.id);
            if after != before || state.body.is_none() {
                quiet(load_body(state, ctx))
            } else {
                nothing()
            }
        }
        Err(error) => {
            note_error(state, None, error, ctx);
            nothing()
        }
    }
}

fn mark_seen_locally(state: &mut State) -> Option<MailRef> {
    let item = state.items.get_mut(state.cursor)?;
    if !item.unread {
        return None;
    }
    item.unread = false;
    let reference = item.reference();
    count_one_less_unread(state, &reference);
    Some(reference)
}

/// The mailbox of `reference` has one unread mail less, until the next read of the boxes says it.
fn count_one_less_unread(state: &mut State, reference: &MailRef) {
    if let Some(mailbox) = state
        .mailboxes
        .iter_mut()
        .find(|mailbox| mailbox.account == reference.account && mailbox.folder == reference.folder)
    {
        mailbox.unread = mailbox.unread.saturating_sub(1);
    }
}

fn body_loaded(
    state: &mut State,
    id: DocumentId,
    result: Result<crate::source::MailBody, SourceError>,
    ctx: &Ctx,
) -> Outcome {
    let account = state
        .items
        .iter()
        .find(|item| item.id == id)
        .map(|item| item.account.clone());
    if state.current().map(|item| item.id) != Some(id) {
        return nothing();
    }
    match result {
        Ok(body) => {
            state.body = Some(body);
            state.earlier_cursor = 0;
            match mark_seen_locally(state) {
                Some(mail) => quiet(job_task(ctx, Job::Seen(mail))),
                None => nothing(),
            }
        }
        Err(error) => {
            note_error(state, account.as_deref(), error, ctx);
            nothing()
        }
    }
}

fn finished(
    state: &mut State,
    mail: &MailRef,
    what: Done,
    result: Result<(), SourceError>,
    ctx: &Ctx,
) -> Outcome {
    match (what, result) {
        (Done::Seen, _) => nothing(),
        (Done::Restored, Ok(())) => {
            state.failure = None;
            state.notice = Some(ctx.lang.text(Msg::MailViewNoticeRestored).to_owned());
            quiet(Task::batch([
                job_task(ctx, Job::Boxes),
                start_list(state, ctx),
            ]))
        }
        (Done::Deleted | Done::Moved | Done::Restored, Err(error)) => {
            note_error(state, Some(&mail.account), error, ctx);
            nothing()
        }
        (Done::Deleted | Done::Moved, Ok(())) => {
            state.failure = None;
            remember_undo(state, mail, what, ctx);
            if state
                .items
                .iter()
                .any(|item| item.id == mail.id && item.unread)
            {
                count_one_less_unread(state, mail);
            }
            state.items.retain(|item| item.id != mail.id);
            state.marked.retain(|id| *id != mail.id);
            state.cursor = state.cursor.min(state.items.len().saturating_sub(1));
            let reload = job_task(ctx, Job::Boxes);
            quiet(Task::batch([reload, load_body(state, ctx)]))
        }
    }
}

/// The answers of one job for several mails, each handled as if it came alone. The follow-up
/// (reload of the counts and of the mail under the cursor) is the one of the last mail that
/// went through: it sees the list after all of them, so the others would only repeat it.
/// The failures are handled after the successes: a success clears the failure shown, so one
/// that came first would be wiped again.
fn finished_many(
    state: &mut State,
    what: Done,
    results: Vec<(MailRef, Result<(), SourceError>)>,
    ctx: &Ctx,
) -> Outcome {
    let mut follow_up = Task::none();
    let mut actions = Vec::new();
    let (succeeded, failed): (Vec<_>, Vec<_>) = results
        .into_iter()
        .partition(|(_mail, result)| result.is_ok());
    for (mail, result) in succeeded.into_iter().chain(failed) {
        let went_through = result.is_ok();
        let (task, mut more) = finished(state, &mail, what, result, ctx);
        if went_through {
            follow_up = task;
        }
        actions.append(&mut more);
    }
    (follow_up, actions)
}

fn reads_account(state: &State, account: &str) -> bool {
    scope_folders(state)
        .iter()
        .any(|(read_account, _folder)| read_account == account)
}

/// The background sync of `account` stopped: the account carries the reason until the sync is
/// online again, and the list of mailboxes does not wipe it.
pub fn note_watch_failure(state: &mut State, account: &str, error: SourceError, ctx: &Ctx) {
    let after = match &error {
        SourceError::Failed(reason) => AccountState::SyncFailing {
            reason: reason.clone(),
            since: ctx.now,
        },
        other => state.account_state(account).after(other, ctx.now),
    };
    if !after.is_ready() {
        state.account_states.insert(account.to_owned(), after);
        state.watch_states.insert(account.to_owned());
    }
    if error == SourceError::NoIndex {
        state.no_index = true;
    }
}

fn event(state: &mut State, event: MailEvent, ctx: &Ctx) -> Outcome {
    match event {
        MailEvent::Progress(progress) => {
            if reads_account(state, &progress.account) {
                if state.sync.is_none() {
                    state.sync_started = Some(ctx.now);
                }
                let shown = scope_folders(state).iter().any(|(account, folder)| {
                    *account == progress.account && *folder == progress.folder
                });
                state.sync = (progress.done < progress.of).then_some(progress);
                // The first read stores the newest mails first, so the list shows them as they
                // arrive. A reload still running is not replaced: a slow one would never land.
                if shown && !state.loading {
                    return quiet(start_list(state, ctx));
                }
            }
            nothing()
        }
        MailEvent::Changed { account, .. } => {
            state.synced_at = Some(ctx.now);
            let boxes = job_task(ctx, Job::Boxes);
            if reads_account(state, &account) {
                quiet(Task::batch([boxes, start_list(state, ctx)]))
            } else {
                quiet(boxes)
            }
        }
        MailEvent::Failed { account, error } => {
            note_watch_failure(state, &account, error, ctx);
            nothing()
        }
        MailEvent::Online { account } => {
            state.account_states.remove(&account);
            state.watch_states.remove(&account);
            nothing()
        }
    }
}

/// Local midnight of the day of `now`.
fn start_of_day(now: std::time::SystemTime) -> std::time::SystemTime {
    use chrono::{DateTime, Local};
    let local: DateTime<Local> = now.into();
    local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|midnight| midnight.and_local_timezone(Local).earliest())
        .map_or(now, std::time::SystemTime::from)
}

fn boxes_loaded(
    state: &mut State,
    result: Result<Vec<crate::source::Mailbox>, SourceError>,
    ctx: &Ctx,
) -> Outcome {
    match result {
        Ok(mailboxes) => {
            state.no_index = false;
            let first = state.mailboxes.is_empty();
            state.mailboxes = mailboxes;
            let watched = &state.watch_states;
            state
                .account_states
                .retain(|account, _state| watched.contains(account));
            let filed = job_task(ctx, Job::FiledToday(start_of_day(ctx.now)));
            if first {
                quiet(Task::batch([start_list(state, ctx), filed]))
            } else {
                quiet(filed)
            }
        }
        Err(SourceError::NoIndex) => {
            state.no_index = true;
            nothing()
        }
        Err(error) => {
            state.failure = Some(Failure::Source(error));
            nothing()
        }
    }
}

/// The address of a sender as the head writes it: `Name <a@b.example>` or just `a@b.example`.
pub fn sender_address(from: &str) -> String {
    let inner = from
        .rsplit_once('<')
        .and_then(|(_, rest)| rest.split_once('>'))
        .map_or(from, |(address, _)| address);
    inner.trim().to_lowercase()
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    for (account, error) in &ctx.sync_failures {
        if !state.watch_states.contains(account) {
            note_watch_failure(state, account, error.clone(), ctx);
        }
    }
    for sender in &ctx.images_always {
        if !state.images_always.contains(sender) {
            state.images_always.push(sender.clone());
        }
    }
    let outcome = apply(state, message, ctx);
    crate::texts::refresh(state, ctx);
    compose::refresh(state, ctx.lang);
    outcome
}

fn is_background(message: &Message) -> bool {
    matches!(
        message,
        Message::Event(_)
            | Message::BoxesLoaded(_)
            | Message::FiledToday(_)
            | Message::FiledByPlan(_)
            | Message::Listed { .. }
            | Message::BodyLoaded { .. }
            | Message::Finished { .. }
            | Message::FinishedMany { .. }
            | Message::FiledOnce { .. }
            | Message::Saved(_)
            | Message::MeasureRow
            | Message::RowMeasured(_)
    )
}

fn show_which_mail(state: &mut State, mails: Vec<(MailRef, String)>) -> Outcome {
    if mails.len() > 1 {
        let named = mails
            .into_iter()
            .map(|(mail, line)| {
                let label = state
                    .mailboxes()
                    .iter()
                    .find(|mailbox| mailbox.account == mail.account)
                    .map_or(mail.account.as_str(), |mailbox| {
                        mailbox.account_label.as_str()
                    });
                let labelled = format!("{line} · {label}");
                (mail, labelled)
            })
            .collect();
        state.move_picker = Some(which_mail_picker(named));
    }
    nothing()
}

fn allow_images_always(state: &mut State) -> Outcome {
    let address = state.body().map(|body| sender_address(&body.from));
    match address.filter(|sender| !sender.is_empty()) {
        Some(sender) => {
            if !state.images_always.contains(&sender) {
                state.images_always.push(sender.clone());
            }
            ask(Action::AllowImagesFrom(sender))
        }
        None => nothing(),
    }
}

fn saved(
    state: &mut State,
    result: Result<Vec<std::path::PathBuf>, SourceError>,
    ctx: &Ctx,
) -> Outcome {
    match result {
        Ok(files) => state.notice = Some(crate::texts::saved_text(&files, ctx.lang)),
        Err(error) => state.failure = Some(Failure::Source(error)),
    }
    nothing()
}

fn open_row(state: &mut State, index: usize, ctx: &Ctx) -> Outcome {
    let (load, _) = set_cursor(state, index, ctx);
    (load, open_preview(state).1)
}

fn apply(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    if !is_background(&message) {
        state.notice = None;
    }
    match message {
        Message::Saved(result) => saved(state, result, ctx),
        Message::Up
        | Message::Down
        | Message::PageUp
        | Message::PageDown
        | Message::First
        | Message::Last
            if previewing(state) =>
        {
            scroll_preview(state, &message, ctx)
        }
        Message::WhichMail(mails) => show_which_mail(state, mails),
        Message::SwitchPane => switch_pane(),
        Message::ToggleMark => toggle_mark(state, ctx),
        Message::Up if reading_earlier(state) => move_earlier(state, -1),
        Message::Down if reading_earlier(state) => move_earlier(state, 1),
        Message::Up | Message::PreviousMail => move_cursor(state, -1, ctx),
        Message::Down | Message::NextMail => move_cursor(state, 1, ctx),
        Message::PageUp => move_cursor(state, -(PAGE_ROWS as isize), ctx),
        Message::PageDown => move_cursor(state, PAGE_ROWS as isize, ctx),
        Message::First => jump(state, false, ctx),
        Message::Last => jump(state, true, ctx),
        Message::Enter => enter(state, ctx),
        Message::Escape => escape(state),
        Message::Noop => nothing(),
        Message::RowPressed(index) => {
            state.focus = Pane::List;
            set_cursor(state, index, ctx)
        }
        Message::RowOpened(index) => open_row(state, index, ctx),
        Message::OpenBig => open_big(state),
        Message::Delete => ask_delete(state),
        Message::Move => ask_move(state),
        Message::File => filing_ask::open(state, ctx),
        Message::FilingSuggested { round, result } => {
            filing_ask::suggested(state, round, result, ctx)
        }
        Message::SuggestRule => state
            .current()
            .map(MailItem::reference)
            .map_or_else(nothing, |mail| ask(Action::RuleFromMail(mail))),
        Message::ShowRule => state
            .body()
            .and_then(|body| body.filing.as_ref())
            .and_then(|filing| filing.rule)
            .map_or_else(nothing, |rule| ask(Action::OpenRule(rule))),
        Message::Undo => undo(state, ctx),
        Message::ShowSource(shown) => {
            state.show_source = shown;
            nothing()
        }
        Message::LoadImagesOnce => {
            state.images_once = state.current().map(|item| item.id);
            nothing()
        }
        Message::LoadImagesAlways => allow_images_always(state),
        Message::SaveAttachments => ask_save(state, ctx),
        Message::Reply => compose::open_reply(state, false, ctx),
        Message::ReplyAll => compose::open_reply(state, true, ctx),
        Message::Compose(inner) => compose::update(state, inner, ctx),
        Message::ComposeEnterAsk => compose::enter_ask(state, ctx),
        Message::OutboxResend => compose::resend(state, ctx),
        Message::OutboxOpenDraft => compose::open_draft(state),
        Message::ComposeSwitchAsk => compose::switch_ask_focus(state),
        Message::ShowActivity => ask(Action::ShowActivity),
        Message::OpenEarlier(place) => open_earlier(state, place),
        Message::OpenSpace => ask(Action::OpenSpace),
        Message::StartHermes => ask(Action::StartHermes),
        Message::OpenMailboxes => ask(Action::OpenMailboxMenu),
        Message::ChooseScope(scope) => choose_scope(state, scope, ctx),
        Message::OpenAccounts => ask(Action::OpenAccounts {
            account: state
                .trouble_of_current_mail()
                .or_else(|| state.trouble())
                .map(|(account, _)| account),
        }),
        Message::ShowPlan => plan_source(state, ctx)
            .map_or_else(nothing, |source| ask(Action::OpenFilingPlan(source))),
        Message::ShowFile(path) => ask(Action::ShowFile(path)),
        Message::ReadStored => {
            state.stored_shown = true;
            nothing()
        }
        Message::Retry => {
            state.failure = None;
            state.account_states.clear();
            state.watch_states.clear();
            (job_task(ctx, Job::Boxes), vec![Action::RestartSync])
        }
        Message::ConfirmAccept => accept_delete(state, ctx),
        Message::ConfirmCancel => {
            state.confirm = None;
            nothing()
        }
        Message::ConfirmSwitchFocus => {
            if let Some(confirm) = state.confirm.as_mut() {
                confirm.focus = match confirm.focus {
                    ConfirmFocus::Cancel => ConfirmFocus::Confirm,
                    ConfirmFocus::Confirm => ConfirmFocus::Cancel,
                };
            }
            nothing()
        }
        Message::ConfirmEnter => match state.confirm.as_ref().map(|confirm| confirm.focus) {
            Some(ConfirmFocus::Confirm) => accept_delete(state, ctx),
            Some(ConfirmFocus::Cancel) => {
                state.confirm = None;
                nothing()
            }
            None => nothing(),
        },
        Message::OpenMenuKey => open_row_menu(state, ctx),
        Message::OpenMenuAt(index) => {
            let (task, actions) = set_cursor(state, index, ctx);
            let opened = open_row_menu(state, ctx).0;
            // The marked row moves with the next layout, so it is measured after it.
            let measured = if state.row_menu.is_some() {
                Task::done(Message::MeasureRow)
            } else {
                Task::none()
            };
            (Task::batch([task, opened.discard(), measured]), actions)
        }
        Message::RowMenuPicked(entry) => pick_row_entry(state, entry, ctx),
        Message::MeasureRow => quiet(measure_row()),
        Message::RowMeasured(row) => {
            if let Some(menu) = state.row_menu.as_mut() {
                menu.row = row;
            }
            nothing()
        }
        Message::MenuUp | Message::MenuDown if state.row_menu.is_some() => {
            step_row_menu(
                state,
                if matches!(message, Message::MenuUp) {
                    -1
                } else {
                    1
                },
                ctx,
            );
            nothing()
        }
        Message::MenuCursor(index) if state.row_menu.is_some() => {
            if let Some(menu) = state.row_menu.as_mut() {
                menu.cursor = index;
            }
            nothing()
        }
        Message::MenuEnter if state.row_menu.is_some() => enter_row_menu(state, ctx),
        Message::TargetPick(inner) => target_pick::update(state, inner),
        Message::TargetFoldersListed(listed) => target_pick::folders_listed(state, listed),
        Message::FiledOnce { mail, result } => target_pick::filed(state, &mail, result, ctx),
        Message::MenuUp | Message::MenuDown | Message::MenuEnter if state.target_pick.is_some() => {
            target_pick::key(state, &message)
        }
        Message::MenuUp
        | Message::MenuDown
        | Message::MenuCursor(_)
        | Message::MenuEnter
        | Message::MenuRow(_)
        | Message::PlanMail(_)
        | Message::MenuChoice(_)
        | Message::ToggleTree
            if state.filing.is_some() =>
        {
            filing_ask::menu_key(state, &message, ctx)
        }
        Message::ToggleExplanation if state.filing.is_some() => (
            Task::none(),
            vec![Action::SetExplanationHidden(!ctx.explanation_hidden)],
        ),
        Message::MenuRow(_)
        | Message::MenuChoice(_)
        | Message::PlanMail(_)
        | Message::ToggleTree
        | Message::ToggleExplanation => nothing(),
        Message::MenuUp | Message::MenuDown => {
            if let Some(picker) = state.move_picker.as_mut() {
                let last = picker.folders.len().saturating_sub(1);
                let delta = if matches!(message, Message::MenuUp) {
                    -1
                } else {
                    1
                };
                picker.cursor = picker.cursor.saturating_add_signed(delta).min(last);
            }
            nothing()
        }
        Message::MenuCursor(index) => {
            if let Some(picker) = state.move_picker.as_mut() {
                picker.cursor = index.min(picker.folders.len().saturating_sub(1));
            }
            nothing()
        }
        Message::MenuEnter => {
            let chosen = state
                .move_picker
                .as_ref()
                .and_then(|picker| picker.folders.get(picker.cursor))
                .map(|(folder, _)| folder.clone());
            match chosen {
                Some(folder) => pick_folder(state, folder, ctx),
                None => nothing(),
            }
        }
        Message::MenuPicked(folder) => pick_folder(state, folder, ctx),
        Message::MenuSide(delta) => conflict_side(state, delta),
        Message::MenuSpace => conflict_toggle_all(state),
        Message::CloseMenu => {
            state.row_menu = None;
            state.filing = None;
            state.target_pick = None;
            state.move_picker = None;
            nothing()
        }
        Message::Event(mail_event) => event(state, mail_event, ctx),
        Message::BoxesLoaded(result) => boxes_loaded(state, result, ctx),
        Message::FiledToday(count) => {
            state.filed_today = count;
            nothing()
        }
        Message::FiledByPlan(count) => {
            state.filed_by_plan = Some((count, ctx.now));
            nothing()
        }
        Message::Listed { generation, result } => listed(state, generation, result, ctx),
        Message::BodyLoaded { id, result } => body_loaded(state, id, result.map(|body| *body), ctx),
        Message::Finished { mail, what, result } => finished(state, &mail, what, result, ctx),
        Message::FinishedMany { what, results } => finished_many(state, what, results, ctx),
    }
}
