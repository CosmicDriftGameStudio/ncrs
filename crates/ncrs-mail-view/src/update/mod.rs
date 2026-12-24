//! The mail tab: what a message does to the state, what is asked of the app, and the calls on
//! the mail source that run off the interface thread.

use std::collections::BTreeSet;

use iced::Task;
use ncrs_index::DocumentId;
use ncrs_ui_kit::page::keys::KeyMode as PageKeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::action::Action;
use crate::compose;
use crate::ctx::Ctx;
mod attachments;
mod filing_ask;
mod jobs;
mod moves;
mod page;
mod target_pick;
use attachments::{ask_save, ask_save_one};
pub use filing_ask::{FilingAsk, FilingOption, FilingRow};
pub use jobs::{job_task, run_job, Job};
use moves::{
    accept_delete, ask_delete, ask_move, can_act_on, move_mails, pick_folder, refusal,
    remember_undo, undo,
};
use ncrs_i18n::Msg;
use page::{earlier_reached, holds_hidden_keys, open_big, open_earlier, previewing};
pub use target_pick::TargetPick;

use crate::message::{Done, Message, Scope};
use crate::source::{AccountState, MailEvent, MailItem, MailRef, SourceError};
use crate::state::{Failure, Mode, MovePicker, Pane, PickerPurpose, State};
use crate::texts::account_label;

pub type Outcome = (Task<Message>, Vec<Action>);

/// The scrollable of the mail list.
pub const LIST_ID: &str = "mail-list";
/// The scrollable of the mail read big.
pub const READ_ID: &str = "mail-read";

/// The scrollable of the mail in the other panel.
pub const PREVIEW_ID: &str = "mail-preview";

pub fn quiet(task: Task<Message>) -> Outcome {
    (task, Vec::new())
}

pub fn nothing() -> Outcome {
    quiet(Task::none())
}

/// The source of the filing plan of the open folder, when the folder is set up as one.
fn plan_source(state: &State, ctx: &Ctx) -> Option<ncrs_intake::MailSortSource> {
    state.plan_among(&ctx.plan_sources).cloned()
}

pub fn ask(action: Action) -> Outcome {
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
    state.page.list_mut().move_to(mail.id);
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
    state.list_failed = None;
    job_task(ctx, list_job(state))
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
        account_label: account_label(&state.mailboxes, account).to_owned(),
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
    state.page.list_mut().move_to(mail.id);
    state.mode = Mode::Reading;
    state.back_to_list = true;
    outcome
}

pub fn choose_scope(state: &mut State, scope: Scope, ctx: &Ctx) -> Outcome {
    state.scope = scope;
    state.page.start_over();
    state.items.clear();
    state.items_changed();
    state.asked_for = None;
    state.body = None;
    state.sync = None;
    state.sync_started = None;
    state.failure = None;
    state.focus = Pane::List;
    state.preview_open = false;
    quiet(start_list(state, ctx))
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
            let before = state.current().map(|item| item.id);
            state.items = items;
            state.list_failed = None;
            let there: BTreeSet<DocumentId> = state.items.iter().map(|item| item.id).collect();
            state.page.list_mut().retain(|id| there.contains(id));
            state.items_changed();
            if state.page.list().key().is_none() {
                if let Some(first) = state.items.first() {
                    state.page.list_mut().move_to(first.id);
                }
            }
            if state.body.is_none() {
                state.asked_for = None;
            }
            if state.current().map(|item| item.id) == before {
                nothing()
            } else {
                quiet(state.page.into_view().map(Message::Page))
            }
        }
        Err(error) => {
            state.list_failed = Some(error.clone());
            note_error(state, None, error, ctx);
            nothing()
        }
    }
}

/// The mail is read: its row says so at once.
fn mark_seen_locally(state: &mut State, id: DocumentId) -> Option<MailRef> {
    let item = state
        .items
        .iter_mut()
        .find(|item| item.id == id && item.unread)?;
    item.unread = false;
    let reference = item.reference();
    state.items_revision += 1;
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
    if state.asked_for != Some(id) {
        return nothing();
    }
    match result {
        Ok(body) => {
            state.body = Some(body);
            state.earlier_cursor = None;
            match mark_seen_locally(state, id) {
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

/// The answers of one job for the mails it handled together. The failures come after the
/// successes: a success clears the failure shown, so one that came first would be wiped again.
fn finished(
    state: &mut State,
    what: Done,
    results: Vec<(MailRef, Result<(), SourceError>)>,
    ctx: &Ctx,
) -> Outcome {
    if what == Done::Seen {
        return nothing();
    }
    let mut succeeded = Vec::new();
    let mut failed = Vec::new();
    for (mail, result) in results {
        match result {
            Ok(()) => succeeded.push(mail),
            Err(error) => failed.push((mail, error)),
        }
    }
    let mut follow_up = Task::none();
    if !succeeded.is_empty() {
        state.failure = None;
        let after = if what == Done::Restored {
            state.notice = Some(ctx.lang.text(Msg::MailViewNoticeRestored).to_owned());
            start_list(state, ctx)
        } else {
            mails_left(state, &succeeded, what, ctx)
        };
        follow_up = Task::batch([job_task(ctx, Job::Boxes), after]);
    }
    for (mail, error) in failed {
        note_error(state, Some(&mail.account), error, ctx);
    }
    quiet(follow_up)
}

/// Deleted or moved mails leave the list; the cursor takes the row at its old place.
fn mails_left(state: &mut State, mails: &[MailRef], what: Done, ctx: &Ctx) -> Task<Message> {
    let gone: BTreeSet<DocumentId> = mails.iter().map(|mail| mail.id).collect();
    let unread: BTreeSet<DocumentId> = state
        .items
        .iter()
        .filter(|item| item.unread)
        .map(|item| item.id)
        .collect();
    for mail in mails {
        remember_undo(state, mail, what, ctx);
        if unread.contains(&mail.id) {
            count_one_less_unread(state, mail);
        }
    }
    state.items.retain(|item| !gone.contains(&item.id));
    state.page.list_mut().retain(|id| !gone.contains(id));
    state.items_changed();
    state.page.into_view().map(Message::Page)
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
            if state.mailboxes.is_empty() {
                state.list_failed = Some(error.clone());
            }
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
    let filter = state.page.filter().to_owned();
    let mail_before = (!is_background(&message)).then(|| state.current().map(|item| item.id));
    let (task, actions) = apply(state, message, ctx);
    let mut tasks = vec![task];
    if state.page.filter() != filter {
        state.rebuild_stops();
        tasks.push(state.page.into_view().map(Message::Page));
    }
    // A click moves the cursor by its mail alone: its place is noted before that mail can leave.
    state.page.settle(&state.stops);
    if mail_before.is_some_and(|before| before != state.current().map(|item| item.id)) {
        // It was about the mail the user has left.
        state.failure = None;
    }
    // Before the cursor is followed: while the filter has the keys no text is fetched.
    let field_shut = holds_hidden_keys(state).then(|| state.page.shut().map(Message::Page));
    tasks.push(follow_cursor(state, ctx));
    crate::texts::refresh(state, ctx);
    compose::refresh(state, ctx.lang);
    let batched = Task::batch(tasks);
    // Before the rest: a form that opened focuses its own field.
    let in_order = match field_shut {
        Some(shut) => shut.chain(batched),
        None => batched,
    };
    (in_order, actions)
}

/// The text of the mail under the cursor. While the filter is typed the cursor only passes by:
/// nothing is fetched, so no mail turns read.
fn follow_cursor(state: &mut State, ctx: &Ctx) -> Task<Message> {
    let current = state.current().map(|item| item.id);
    if current == state.asked_for {
        return Task::none();
    }
    state.body = None;
    state.stored_shown = false;
    state.attachment_cursor = 0;
    state.earlier_cursor = None;
    state.asked_for = current.filter(|_| state.page.mode() != PageKeyMode::Field);
    state
        .asked_for
        .map_or_else(Task::none, |id| job_task(ctx, Job::Body(id)))
}

fn targets(state: &State) -> Vec<MailItem> {
    state.targets().into_iter().cloned().collect()
}

/// The next or the previous mail, also while one is read big.
fn next_mail(state: &mut State, delta: isize) -> Outcome {
    state.page.list_mut().move_by(delta, &state.stops);
    quiet(state.page.into_view().map(Message::Page))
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
            | Message::Page(PageMessage::Sized(_) | PageMessage::MenuMeasured(_))
    )
}

fn show_which_mail(state: &mut State, mails: Vec<(MailRef, String)>) -> Outcome {
    if mails.len() > 1 {
        let named = mails
            .into_iter()
            .map(|(mail, line)| {
                let label = account_label(&state.mailboxes, &mail.account);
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

fn apply(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    if !is_background(&message) {
        state.notice = None;
    }
    match message {
        Message::Saved(result) => saved(state, result, ctx),
        Message::Page(paged) => page::page_message(state, paged, ctx),
        Message::OnRow(entry, id) => page::on_row(state, entry, id, ctx),
        Message::WhichMail(mails) => show_which_mail(state, mails),
        Message::NextMail => next_mail(state, 1),
        Message::PreviousMail => next_mail(state, -1),
        Message::Noop => nothing(),
        Message::OpenBig => open_big(state),
        Message::Delete => ask_delete(state, &targets(state)),
        Message::Move => ask_move(state, &targets(state)),
        Message::File => filing_ask::open(state, &targets(state), ctx),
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
        Message::SaveAttachments if previewing(state) => ask_save_one(state, ctx),
        Message::SaveAttachments => ask_save(state, &targets(state), ctx),
        Message::Reply => compose::open_reply(state, false, ctx),
        Message::ReplyAll => compose::open_reply(state, true, ctx),
        Message::Compose(inner) => compose::update(state, inner, ctx),
        Message::OutboxResend => compose::resend(state, ctx),
        Message::OutboxOpenDraft => compose::open_draft(state),
        Message::ShowActivity => ask(Action::ShowActivity),
        Message::OpenEarlier(place) => open_earlier(state, place),
        Message::EarlierReached => earlier_reached(state),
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
            if state.body.is_none() {
                state.asked_for = None;
            }
            // Without mailboxes the answer to `Job::Boxes` starts the list.
            let failed = state.list_failed.take().is_some();
            let list = if failed && !state.mailboxes.is_empty() {
                start_list(state, ctx)
            } else {
                Task::none()
            };
            (
                Task::batch([job_task(ctx, Job::Boxes), list]),
                vec![Action::RestartSync],
            )
        }
        Message::ConfirmAccept => accept_delete(state, ctx),
        Message::ConfirmCancel => {
            state.confirm = None;
            nothing()
        }
        Message::TargetPick(inner) => target_pick::update(state, inner),
        Message::TargetFoldersListed(listed) => target_pick::folders_listed(state, listed),
        Message::FiledOnce { mail, result } => target_pick::filed(state, &mail, result, ctx),
        Message::MenuCursor(_)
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
        Message::MenuCursor(index) => {
            if let Some(picker) = state.move_picker.as_mut() {
                picker.cursor = index.min(picker.folders.len().saturating_sub(1));
            }
            nothing()
        }
        Message::MenuPicked(folder) => pick_folder(state, folder, ctx),
        Message::CloseMenu => {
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
        Message::Finished { mail, what, result } => {
            finished(state, what, vec![(mail, result)], ctx)
        }
        Message::FinishedMany { what, results } => finished(state, what, results, ctx),
    }
}
