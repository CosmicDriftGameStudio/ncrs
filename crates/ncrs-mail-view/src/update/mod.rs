//! The mail tab: what a message does to the state, what is asked of the app, and the calls on
//! the mail source that run off the interface thread.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use iced::{Subscription, Task};
use ncrs_index::DocumentId;
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page_scroll::{scroll_page_by, scroll_page_to_edge};
use ncrs_ui_kit::row_scroll::{focused_row_into_view, row_in_window, FOCUSED_ROW_ID};

use crate::action::Action;
use crate::compose::{self, Message as ComposeMessage};
use crate::ctx::Ctx;
mod filing_ask;
pub use filing_ask::{FilingAsk, FilingOption, FilingRow};
use ncrs_i18n::Msg;

use crate::menu::{menu_items, next_enabled, MenuItem};
use crate::message::{Done, Message, RowEntry, Scope};
use crate::source::{MailEvent, MailItem, MailRef, MailSource, SourceError};
use crate::state::{
    DeleteAsk, Failure, Mode, MovePicker, Pane, PickerPurpose, RowMenu, SaveConflict, State, Undo,
    CONFLICT_KEEP_BOTH, CONFLICT_REPLACE, CONFLICT_SKIP,
};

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
fn plan_source(scope: &Scope, ctx: &Ctx) -> Option<ncrs_intake::MailSortSource> {
    let Scope::Folder { account, folder } = scope else {
        return None;
    };
    ctx.plan_sources
        .iter()
        .find(|source| source.account == *account && source.folder == *folder)
        .cloned()
}

fn ask(action: Action) -> Outcome {
    (Task::none(), vec![action])
}

/// One call on the mail source, run off the interface thread.
#[derive(Debug, Clone)]
pub enum Job {
    Boxes,
    List {
        generation: u64,
        /// `(account, folder)` of every folder the list shows.
        folders: Vec<(String, String)>,
    },
    Body(DocumentId),
    Delete(MailRef),
    Move(MailRef, String),
    /// Puts a mail back; the second is where it lies now, `None` for the trash.
    Restore(MailRef, Option<String>),
    Seen(MailRef),
    /// Proposals for the address typed in the form.
    Suggest(String),
    /// The rules of the filing that would move these mails.
    Filing {
        round: u64,
        mails: Vec<MailRef>,
        facts: crate::source::FilingFacts,
    },
    /// "Als Entwurf": the mail of the form goes to the drafts folder.
    Draft {
        outgoing: ncrs_mail::Outgoing,
        then_close: bool,
    },
}

/// Runs a job and says what came of it. The tab runs it on a worker; a test runs it in place.
pub fn run_job(source: &dyn MailSource, job: Job) -> Message {
    match job {
        Job::Boxes => Message::BoxesLoaded(source.mailboxes()),
        Job::List {
            generation,
            folders,
        } => Message::Listed {
            generation,
            result: list_folders(source, &folders),
        },
        Job::Body(id) => Message::BodyLoaded {
            id,
            result: source.read(id).map(Box::new),
        },
        Job::Delete(mail) => {
            let result = source.delete(&mail);
            Message::Finished {
                mail,
                what: Done::Deleted,
                result,
            }
        }
        Job::Move(mail, folder) => {
            let result = source.move_to(&mail, &folder);
            Message::Finished {
                mail,
                what: Done::Moved,
                result,
            }
        }
        Job::Restore(mail, now_in) => {
            let result = source.restore(&mail, now_in.as_deref());
            Message::Finished {
                mail,
                what: Done::Restored,
                result,
            }
        }
        Job::Seen(mail) => {
            let result = source.mark_seen(&mail);
            Message::Finished {
                mail,
                what: Done::Seen,
                result,
            }
        }
        Job::Filing {
            round,
            mails,
            facts,
        } => Message::FilingSuggested {
            round,
            result: source.suggest_filing(&mails, &facts),
        },
        Job::Suggest(prefix) => {
            let hints = source.address_suggestions(&prefix).unwrap_or_default();
            Message::Compose(ComposeMessage::Suggested { prefix, hints })
        }
        Job::Draft {
            outgoing,
            then_close,
        } => Message::Compose(ComposeMessage::DraftSaved {
            result: source.save_draft(&outgoing),
            then_close,
        }),
    }
}

/// The mails of the folders together, the newest first. A folder that cannot be read is
/// left out as long as another one can.
fn list_folders(
    source: &dyn MailSource,
    folders: &[(String, String)],
) -> Result<Vec<MailItem>, SourceError> {
    let mut items: Vec<MailItem> = Vec::new();
    let mut first_error: Option<SourceError> = None;
    let mut any_read = folders.is_empty();
    for (account, folder) in folders {
        match source.list(account, folder) {
            Ok(mut listed) => {
                any_read = true;
                items.append(&mut listed);
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match (any_read, first_error) {
        (false, Some(error)) => Err(error),
        _ => {
            items.sort_by_key(|mail| std::cmp::Reverse(mail.sent_at));
            Ok(items)
        }
    }
}

fn failed_message(job: &Job, error: SourceError) -> Message {
    match job {
        Job::Boxes => Message::BoxesLoaded(Err(error)),
        Job::List { generation, .. } => Message::Listed {
            generation: *generation,
            result: Err(error),
        },
        Job::Body(id) => Message::BodyLoaded {
            id: *id,
            result: Err(error),
        },
        Job::Delete(mail) => finished_with(mail, Done::Deleted, error),
        Job::Move(mail, _) => finished_with(mail, Done::Moved, error),
        Job::Seen(mail) => finished_with(mail, Done::Seen, error),
        Job::Restore(mail, _) => finished_with(mail, Done::Restored, error),
        Job::Filing { round, .. } => Message::FilingSuggested {
            round: *round,
            result: Err(error),
        },
        Job::Suggest(prefix) => Message::Compose(ComposeMessage::Suggested {
            prefix: prefix.clone(),
            hints: Vec::new(),
        }),
        Job::Draft { then_close, .. } => Message::Compose(ComposeMessage::DraftSaved {
            result: Err(error),
            then_close: *then_close,
        }),
    }
}

fn finished_with(mail: &MailRef, what: Done, error: SourceError) -> Message {
    Message::Finished {
        mail: mail.clone(),
        what,
        result: Err(error),
    }
}

pub fn job_task(ctx: &Ctx, job: Job) -> Task<Message> {
    let source = Arc::clone(&ctx.source);
    let fallback = failed_message(&job, SourceError::Interrupted);
    Task::perform(
        async move { tokio::task::spawn_blocking(move || run_job(source.as_ref(), job)).await },
        move |joined| joined.unwrap_or_else(|_| fallback.clone()),
    )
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

#[derive(Clone)]
struct Watch {
    account: String,
    folder: String,
    round: u32,
    source: Arc<dyn MailSource>,
}

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.account.hash(state);
        self.folder.hash(state);
        self.round.hash(state);
    }
}

fn watch_stream(watch: &Watch) -> BoxStream<'static, Message> {
    watch
        .source
        .watch(&watch.account, &watch.folder)
        .map(Message::Event)
        .boxed()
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

/// One watch per folder the list shows; it restarts exactly when the list goes elsewhere.
pub fn subscription(state: &State, ctx: &Ctx) -> Subscription<Message> {
    Subscription::batch(scope_folders(state).into_iter().map(|(account, folder)| {
        Subscription::run_with(
            Watch {
                account,
                folder,
                round: state.watch_round,
                source: Arc::clone(&ctx.source),
            },
            watch_stream,
        )
    }))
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
    if state.boxes_open {
        let last = state.scopes().len().saturating_sub(1);
        state.boxes_cursor = state.boxes_cursor.saturating_add_signed(delta).min(last);
        return nothing();
    }
    let target = state.cursor.saturating_add_signed(delta);
    set_cursor(state, target, ctx)
}

fn jump(state: &mut State, to_end: bool, ctx: &Ctx) -> Outcome {
    if state.boxes_open {
        state.boxes_cursor = if to_end {
            state.scopes().len().saturating_sub(1)
        } else {
            0
        };
        return nothing();
    }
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

/// The mail is on the server and its account answers: it can be deleted or moved.
fn can_act_on(state: &State, item: &MailItem) -> bool {
    item.gone_since.is_none() && state.account_state(&item.account).is_ready()
}

/// Why nothing happens to a mail that cannot be acted on.
fn refusal(state: &State, item: &MailItem) -> Failure {
    if item.gone_since.is_some() {
        return Failure::Source(SourceError::NotFound);
    }
    offline_failure(state, &item.account).unwrap_or(Failure::Source(SourceError::NotFound))
}

fn ask_delete(state: &mut State) -> Outcome {
    let targets: Vec<MailItem> = state.targets().into_iter().cloned().collect();
    let actionable: Vec<&MailItem> = targets
        .iter()
        .filter(|item| can_act_on(state, item))
        .collect();
    let Some(first) = actionable.first() else {
        state.failure = targets.first().map(|item| refusal(state, item));
        return nothing();
    };
    let question = DeleteAsk {
        mails: actionable.iter().map(|item| item.reference()).collect(),
        subject: first.subject.clone(),
        account_label: first.account_label.clone(),
        focus: ConfirmFocus::Cancel,
    };
    state.failure = None;
    state.confirm = Some(question);
    nothing()
}

fn ask_move(state: &mut State) -> Outcome {
    let targets: Vec<MailItem> = state.targets().into_iter().cloned().collect();
    let Some(first) = targets.iter().find(|item| can_act_on(state, item)) else {
        state.failure = targets.first().map(|item| refusal(state, item));
        return nothing();
    };
    let mails: Vec<MailRef> = targets
        .iter()
        .filter(|item| item.account == first.account && can_act_on(state, item))
        .map(MailItem::reference)
        .collect();
    let folders: Vec<(String, String)> = state
        .mailboxes
        .iter()
        .filter(|mailbox| mailbox.account == first.account && mailbox.folder != first.folder)
        .map(|mailbox| (mailbox.folder.clone(), mailbox.folder_label.clone()))
        .collect();
    if folders.is_empty() {
        return nothing();
    }
    let picker = MovePicker {
        purpose: PickerPurpose::Move(mails),
        folders,
        cursor: 0,
    };
    state.failure = None;
    state.move_picker = Some(picker);
    nothing()
}

fn accept_delete(state: &mut State, ctx: &Ctx) -> Outcome {
    match state.confirm.take() {
        Some(ask) => {
            state.undo = Some(Undo {
                what: Done::Deleted,
                mails: Vec::new(),
                now_in: None,
            });
            quiet(Task::batch(
                ask.mails
                    .into_iter()
                    .map(|mail| job_task(ctx, Job::Delete(mail))),
            ))
        }
        None => nothing(),
    }
}

/// The key that takes back a delete or move, as the notice names it.
fn undo_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "\u{2318}Z"
    } else {
        "Ctrl+Z"
    }
}

/// ⌘Z: every mail of the last delete or move goes back to the folder it came from.
fn undo(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(last) = state.undo.take() else {
        return nothing();
    };
    quiet(Task::batch(last.mails.into_iter().map(|mail| {
        job_task(ctx, Job::Restore(mail, last.now_in.clone()))
    })))
}

/// A delete or move went through: the mail is part of what ⌘Z takes back, and the notice says so.
fn remember_undo(state: &mut State, mail: &MailRef, what: Done, ctx: &Ctx) {
    let Some(last) = state.undo.as_mut().filter(|last| last.what == what) else {
        return;
    };
    last.mails.push(mail.clone());
    let notice = match &last.now_in {
        None => crate::texts::fill(
            ctx.lang,
            Msg::MailViewNoticeDeleted,
            &[("{key}", undo_key())],
        ),
        Some(folder) => {
            let label = crate::texts::folder_label(&state.mailboxes, &mail.account, folder);
            crate::texts::fill(
                ctx.lang,
                Msg::MailViewNoticeMoved,
                &[("{folder}", label), ("{key}", undo_key())],
            )
        }
    };
    state.notice = Some(notice);
}

/// The mails go to `folder`; the undo notice knows where they went.
fn move_mails(state: &mut State, mails: Vec<MailRef>, folder: String, ctx: &Ctx) -> Outcome {
    state.undo = Some(Undo {
        what: Done::Moved,
        mails: Vec::new(),
        now_in: Some(folder.clone()),
    });
    quiet(Task::batch(
        mails
            .into_iter()
            .map(|mail| job_task(ctx, Job::Move(mail, folder.clone()))),
    ))
}

/// An entry of the menu over the list was chosen; what it means depends on what the menu asked.
fn pick_folder(state: &mut State, key: String, ctx: &Ctx) -> Outcome {
    let Some(picker) = state.move_picker.take() else {
        return nothing();
    };
    match picker.purpose {
        PickerPurpose::Move(mails) => move_mails(state, mails, key, ctx),
        PickerPurpose::SaveConflict(conflict) => resolve_conflict(conflict, &key),
        PickerPurpose::WhichMail(mails) => show_chosen_mail(state, mails, &key, ctx),
    }
}

fn resolve_conflict(conflict: SaveConflict, choice: &str) -> Outcome {
    let SaveConflict {
        mail,
        parts: all_parts,
        existing,
        clashing_parts,
    } = conflict;
    let (parts, replace) = match choice {
        CONFLICT_REPLACE => (all_parts, existing),
        CONFLICT_SKIP => (
            all_parts
                .into_iter()
                .filter(|part| !clashing_parts.contains(part))
                .collect(),
            Vec::new(),
        ),
        _ => (all_parts, Vec::new()),
    };
    if parts.is_empty() {
        return nothing();
    }
    ask(Action::SaveAttachments {
        mail,
        parts,
        replace,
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
    state.mode == Mode::List && state.focus == Pane::Preview && !state.boxes_open
}

/// The keys of the list scroll the mail in the other panel while it has the focus.
fn scroll_preview(message: &Message, ctx: &Ctx) -> Outcome {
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

fn switch_pane(state: &mut State) -> Outcome {
    if state.mode == Mode::List && !state.boxes_open && state.current().is_some() {
        state.focus = match state.focus {
            Pane::List => Pane::Preview,
            Pane::Preview => Pane::List,
        };
    }
    nothing()
}

fn toggle_mark(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.mode != Mode::List || state.boxes_open {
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
    state.boxes_open = false;
    state.items.clear();
    state.cursor = 0;
    state.body = None;
    state.sync = None;
    state.failure = None;
    state.pending_cursor = None;
    state.marked.clear();
    state.focus = Pane::List;
    quiet(start_list(state, ctx))
}

fn show_boxes_cursor_scope(state: &State) -> Option<Scope> {
    state.scopes().into_iter().nth(state.boxes_cursor)
}

fn enter(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.boxes_open {
        return match show_boxes_cursor_scope(state) {
            Some(scope) => choose_scope(state, scope, ctx),
            None => nothing(),
        };
    }
    let has_mail = state.current().is_some();
    match (state.mode, has_mail) {
        (Mode::List, true) => open_big(state),
        (Mode::List, false) => plan_source(&state.scope, ctx)
            .map_or_else(nothing, |source| ask(Action::OpenFilingPlan(source))),
        _ => nothing(),
    }
}

fn escape(state: &mut State) -> Outcome {
    if state.compose.is_some() {
        return compose::escape(state);
    }
    if state.confirm.take().is_some()
        || filing_ask::close(state)
        || state.move_picker.take().is_some()
        || state.row_menu.take().is_some()
    {
        return nothing();
    }
    if state.boxes_open {
        state.boxes_open = false;
        return nothing();
    }
    if state.mode == Mode::Reading && state.back_to_list {
        state.mode = Mode::List;
        state.back_to_list = false;
        return nothing();
    }
    ask(Action::Closed)
}

/// F5: the marked mails hand over all their attachments; one mail hands over the parts Hermes
/// can read, and asks first when a file with the name of one is in the folder already.
fn save_attachments(state: &mut State, ctx: &Ctx) -> Outcome {
    if !state.marked.is_empty() {
        let actions: Vec<Action> = state
            .targets()
            .into_iter()
            .filter(|item| item.attachments > 0 && item.gone_since.is_none())
            .map(|item| Action::SaveAttachments {
                mail: item.reference(),
                parts: Vec::new(),
                replace: Vec::new(),
            })
            .collect();
        return (Task::none(), actions);
    }
    let (Some(item), Some(body)) = (state.current(), state.body()) else {
        return nothing();
    };
    let wanted: Vec<&crate::source::AttachmentItem> = body
        .attachments
        .iter()
        .filter(|attachment| attachment.problem.is_none())
        .collect();
    if wanted.is_empty() {
        return nothing();
    }
    let parts: Vec<String> = wanted
        .iter()
        .map(|attachment| attachment.part.clone())
        .collect();
    let clashing: Vec<(String, std::path::PathBuf)> =
        ctx.save_folder.as_ref().map_or_else(Vec::new, |folder| {
            wanted
                .iter()
                .map(|attachment| {
                    (
                        attachment.part.clone(),
                        folder.join(crate::live::clean_attachment_name(&attachment.file_name)),
                    )
                })
                .filter(|(_, path)| path.exists())
                .collect()
        });
    let mail = item.reference();
    if clashing.is_empty() {
        return ask(Action::SaveAttachments {
            mail,
            parts,
            replace: Vec::new(),
        });
    }
    let name = clashing
        .first()
        .and_then(|(_, path)| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (clashing_parts, existing): (Vec<String>, Vec<std::path::PathBuf>) =
        clashing.into_iter().unzip();
    let label = |msg: Msg| crate::texts::fill(ctx.lang, msg, &[("{name}", &name)]);
    state.move_picker = Some(MovePicker {
        purpose: PickerPurpose::SaveConflict(SaveConflict {
            mail,
            parts,
            existing,
            clashing_parts,
        }),
        folders: vec![
            (
                CONFLICT_REPLACE.to_owned(),
                label(Msg::MailViewConflictReplace),
            ),
            (
                CONFLICT_KEEP_BOTH.to_owned(),
                label(Msg::MailViewConflictKeepBoth),
            ),
            (CONFLICT_SKIP.to_owned(), label(Msg::MailViewConflictSkip)),
        ],
        cursor: 0,
    });
    nothing()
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
    if let Some(mailbox) = state
        .mailboxes
        .iter_mut()
        .find(|mailbox| mailbox.account == reference.account && mailbox.folder == reference.folder)
    {
        mailbox.unread = mailbox.unread.saturating_sub(1);
    }
    Some(reference)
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
            state.items.retain(|item| item.id != mail.id);
            state.marked.retain(|id| *id != mail.id);
            state.cursor = state.cursor.min(state.items.len().saturating_sub(1));
            let reload = job_task(ctx, Job::Boxes);
            quiet(Task::batch([reload, load_body(state, ctx)]))
        }
    }
}

fn reads_folder(state: &State, account: &str, folder: &str) -> bool {
    scope_folders(state)
        .iter()
        .any(|(read_account, read_folder)| read_account == account && read_folder == folder)
}

fn event(state: &mut State, event: MailEvent, ctx: &Ctx) -> Outcome {
    match event {
        MailEvent::Progress(progress) => {
            if reads_folder(state, &progress.account, &progress.folder) {
                state.sync = (progress.done < progress.of).then_some(progress);
            }
            nothing()
        }
        MailEvent::Changed { account, folder } => {
            let boxes = job_task(ctx, Job::Boxes);
            if reads_folder(state, &account, &folder) {
                quiet(Task::batch([boxes, start_list(state, ctx)]))
            } else {
                quiet(boxes)
            }
        }
        MailEvent::Failed { account, error } => {
            note_error(state, Some(&account), error, ctx);
            nothing()
        }
    }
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
            state.account_states.clear();
            if first {
                quiet(start_list(state, ctx))
            } else {
                nothing()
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

fn row_menu_items(state: &State, ctx: &Ctx) -> Vec<MenuItem> {
    menu_items(state.current(), plan_source(&state.scope, ctx).is_some())
}

fn open_row_menu(state: &mut State, ctx: &Ctx) -> Outcome {
    let free = state.mode == Mode::List
        && !state.boxes_open
        && state.confirm.is_none()
        && state.move_picker.is_none();
    if !free || state.current().is_none() {
        return nothing();
    }
    let items = row_menu_items(state, ctx);
    let cursor = items.iter().position(|item| item.enabled).unwrap_or(0);
    state.row_menu = Some(RowMenu { cursor, row: None });
    quiet(measure_row())
}

fn measure_row() -> Task<Message> {
    row_in_window(LIST_ID, FOCUSED_ROW_ID).map(Message::RowMeasured)
}

fn step_row_menu(state: &mut State, step: isize, ctx: &Ctx) {
    let items = row_menu_items(state, ctx);
    if let Some(menu) = state.row_menu.as_mut() {
        menu.cursor = next_enabled(&items, menu.cursor, step);
    }
}

fn pick_row_entry(state: &mut State, entry: RowEntry, ctx: &Ctx) -> Outcome {
    state.row_menu = None;
    match (entry.command(), state.current()) {
        (Some(command), _) => apply(state, command, ctx),
        (None, Some(item)) => ask(Action::RuleFromMail(item.reference())),
        (None, None) => nothing(),
    }
}

fn enter_row_menu(state: &mut State, ctx: &Ctx) -> Outcome {
    let cursor = state.row_menu.map_or(0, |menu| menu.cursor);
    let picked = row_menu_items(state, ctx)
        .into_iter()
        .nth(cursor)
        .filter(|item| item.enabled)
        .map(|item| item.entry);
    match picked {
        Some(entry) => pick_row_entry(state, entry, ctx),
        None => nothing(),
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
            | Message::Listed { .. }
            | Message::BodyLoaded { .. }
            | Message::Finished { .. }
            | Message::Saved(_)
            | Message::MeasureRow
            | Message::RowMeasured(_)
    )
}

fn apply(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    if !is_background(&message) {
        state.notice = None;
    }
    match message {
        Message::Saved(result) => {
            match result {
                Ok(files) => state.notice = Some(crate::texts::saved_text(&files, ctx.lang)),
                Err(error) => state.failure = Some(Failure::Source(error)),
            }
            nothing()
        }
        Message::Up
        | Message::Down
        | Message::PageUp
        | Message::PageDown
        | Message::First
        | Message::Last
            if previewing(state) =>
        {
            scroll_preview(&message, ctx)
        }
        Message::WhichMail(mails) => {
            if mails.len() > 1 {
                state.move_picker = Some(which_mail_picker(mails));
            }
            nothing()
        }
        Message::SwitchPane => switch_pane(state),
        Message::ToggleMark => toggle_mark(state, ctx),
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
        Message::RowOpened(index) => {
            let (task, _) = set_cursor(state, index, ctx);
            (task, open_big(state).1)
        }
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
        Message::LoadImagesAlways => {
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
        Message::SaveAttachments => save_attachments(state, ctx),
        Message::Reply => compose::open_reply(state, false, ctx),
        Message::ReplyAll => compose::open_reply(state, true, ctx),
        Message::Compose(inner) => compose::update(state, inner, ctx),
        Message::ComposeEnterAsk => compose::enter_ask(state, ctx),
        Message::ComposeSwitchAsk => compose::switch_ask_focus(state),
        Message::AskHermes => ask(Action::AskHermes(state.current().map(MailItem::reference))),
        Message::StartHermes => ask(Action::AskHermes(None)),
        Message::ToggleBoxes => {
            state.boxes_open = !state.boxes_open;
            state.focus = Pane::List;
            state.boxes_cursor = state
                .scopes()
                .iter()
                .position(|scope| *scope == state.scope)
                .unwrap_or_default();
            nothing()
        }
        Message::ChooseScope(scope) => choose_scope(state, scope, ctx),
        Message::OpenAccounts => ask(Action::OpenAccounts {
            account: state.trouble().map(|(account, _)| account),
        }),
        Message::ShowPlan => plan_source(&state.scope, ctx)
            .map_or_else(nothing, |source| ask(Action::OpenFilingPlan(source))),
        Message::ShowFile(path) => ask(Action::ShowFile(path)),
        Message::ReadStored => {
            state.stored_shown = true;
            nothing()
        }
        Message::Retry => {
            state.failure = None;
            state.account_states.clear();
            state.watch_round += 1;
            quiet(job_task(ctx, Job::Boxes))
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
        Message::MenuUp | Message::MenuDown | Message::MenuCursor(_) | Message::MenuEnter
            if state.filing.is_some() =>
        {
            filing_ask::menu_key(state, &message, ctx)
        }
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
        Message::CloseMenu => {
            state.row_menu = None;
            state.filing = None;
            state.move_picker = None;
            nothing()
        }
        Message::Event(mail_event) => event(state, mail_event, ctx),
        Message::BoxesLoaded(result) => boxes_loaded(state, result, ctx),
        Message::Listed { generation, result } => listed(state, generation, result, ctx),
        Message::BodyLoaded { id, result } => body_loaded(state, id, result.map(|body| *body), ctx),
        Message::Finished { mail, what, result } => finished(state, &mail, what, result, ctx),
    }
}
