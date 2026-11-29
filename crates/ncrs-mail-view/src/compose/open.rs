//! Opening the form: an answer to the mail under the cursor, or files to send.

use std::path::{Path, PathBuf};

use iced::widget::text_editor;
use iced::Task;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format::{clock_minutes, day_with_weekday};

use super::addresses::{bare_address, parse_lenient, shown_recipient, Recipient};
use super::message::Message as ComposeMessage;
use super::state::{Attachment, Compose, Editor, Phase, Quote};
use crate::ctx::Ctx;
use crate::message::{Message, Scope};
use crate::source::Mailbox;
use crate::state::{Mode, State};
use crate::texts::fill;
use crate::update::{job_task, Job, Outcome};

const REPLY_PREFIX: &str = "Re:";

fn nothing() -> Outcome {
    (Task::none(), Vec::new())
}

/// The focus goes into the form once it is drawn.
fn focus_start() -> Task<Message> {
    Task::done(Message::Compose(ComposeMessage::FocusStart))
}

/// The first mailbox of every account, in the order of the mailbox list.
pub(in crate::compose) fn accounts(state: &State) -> Vec<&Mailbox> {
    let mut found: Vec<&Mailbox> = Vec::new();
    for mailbox in &state.mailboxes {
        if !found.iter().any(|known| known.account == mailbox.account) {
            found.push(mailbox);
        }
    }
    found
}

/// The account a new mail leaves from: the one that is open and works, else the first that
/// works, else the first.
pub(in crate::compose) fn default_account(state: &State) -> String {
    let all = accounts(state);
    let works = |account: &str| state.account_state(account).is_ready();
    state
        .scope_accounts()
        .into_iter()
        .find(|account| works(account))
        .map(str::to_owned)
        .or_else(|| {
            all.iter()
                .find(|mailbox| works(&mailbox.account))
                .map(|mailbox| mailbox.account.clone())
        })
        .or_else(|| all.first().map(|mailbox| mailbox.account.clone()))
        .unwrap_or_default()
}

fn reply_subject(subject: &str) -> String {
    format!("{REPLY_PREFIX} {}", subject_without_reply_prefix(subject))
}

/// The subject without a leading "Re:", trimmed.
pub(in crate::compose) fn subject_without_reply_prefix(subject: &str) -> &str {
    let trimmed = subject.trim();
    let has_prefix = trimmed
        .get(..REPLY_PREFIX.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(REPLY_PREFIX));
    if has_prefix {
        trimmed[REPLY_PREFIX.len()..].trim_start()
    } else {
        trimmed
    }
}

fn quote_header(lang: Language, sent_at: Option<std::time::SystemTime>, sender: &str) -> String {
    match sent_at {
        Some(at) => fill(
            lang,
            Msg::MailViewComposeQuoteHeader,
            &[
                ("{date}", &day_with_weekday(Some(at), lang)),
                ("{time}", &clock_minutes(Some(at))),
                ("{sender}", sender),
            ],
        ),
        None => fill(
            lang,
            Msg::MailViewComposeQuoteHeaderUndated,
            &[("{sender}", sender)],
        ),
    }
}

pub(in crate::compose) fn recipients_text(found: &[Recipient]) -> String {
    found
        .iter()
        .map(|parsed| shown_recipient(parsed.name.as_deref().unwrap_or_default(), &parsed.address))
        .collect::<Vec<_>>()
        .join(", ")
}

/// ⌘R and ⌘⇧R: the form for an answer to the mail under the cursor.
pub fn open_reply(state: &mut State, all: bool, ctx: &Ctx) -> Outcome {
    if state.compose.is_some() {
        return nothing();
    }
    let Some(item) = state.current() else {
        return nothing();
    };
    let body = state.body().filter(|loaded| loaded.id == item.id);
    let sender_text = body.map_or(item.sender.as_str(), |loaded| loaded.from.as_str());
    let senders = parse_lenient(sender_text);
    let own: Vec<String> = state
        .mailboxes
        .iter()
        .map(|mailbox| bare_address(&mailbox.address))
        .collect();
    let sender_address = senders
        .first()
        .map(|sender| sender.address.to_lowercase())
        .unwrap_or_default();
    let others: Vec<Recipient> = match (all, body) {
        (true, Some(loaded)) => parse_lenient(&loaded.to)
            .into_iter()
            .filter(|parsed| {
                let address = parsed.address.to_lowercase();
                address != sender_address && !own.contains(&address)
            })
            .collect(),
        _ => Vec::new(),
    };
    let sender_name = senders.first().map_or_else(
        || sender_text.to_owned(),
        |sender| shown_recipient(sender.name.as_deref().unwrap_or_default(), &sender.address),
    );
    let mut form = Compose::new(state.mode);
    form.reply_to = Some(item.reference());
    form.account = item.account.clone();
    if senders.is_empty() {
        form.to_input = sender_text.to_owned();
    } else {
        form.to = senders.into_iter().take(1).collect();
    }
    form.show_cc = !others.is_empty();
    form.cc = recipients_text(&others);
    form.subject = reply_subject(&item.subject);
    if let Some(loaded) = body {
        form.quote = Some(Quote {
            header: quote_header(ctx.lang, loaded.sent_at, &sender_name),
            body: loaded.text.clone(),
        });
        form.replied_text = Some(loaded.text.clone());
        form.in_reply_to = loaded.message_id.clone();
        form.references = loaded
            .references
            .iter()
            .cloned()
            .chain(loaded.message_id.clone())
            .collect();
    }
    state.compose = Some(form);
    state.mode = Mode::Compose;
    state.failure = None;
    (focus_start(), Vec::new())
}

fn add_files(form: &mut Compose, files: Vec<PathBuf>) {
    for path in files {
        if form.attachments.iter().any(|known| known.path == path) {
            continue;
        }
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        form.attachments.push(Attachment {
            path,
            name,
            size: metadata.len(),
            by_f5: false,
            filed_in: None,
        });
    }
}

pub(in crate::compose) fn add_file(form: &mut Compose, path: &Path) {
    add_files(form, vec![path.to_path_buf()]);
    form.dirty = true;
    if matches!(form.phase, Phase::NotSent { .. }) {
        form.phase = Phase::Editing;
    }
}

/// "Per Mail senden…": these files go into the form, which opens when it is not open.
pub fn start_files(state: &mut State, files: Vec<PathBuf>, _ctx: &Ctx) -> Task<Message> {
    if let Some(form) = state.compose.as_mut() {
        add_files(form, files);
        form.dirty = true;
        return Task::none();
    }
    let mut form = Compose::new(state.mode);
    form.account = default_account(state);
    add_files(&mut form, files);
    form.dirty = !form.attachments.is_empty();
    state.compose = Some(form);
    state.mode = Mode::Compose;
    state.failure = None;
    focus_start()
}

/// The tab opened on the form for these files: the mailboxes are read first, the form is
/// there at once.
pub fn open_files(files: Vec<PathBuf>, ctx: &Ctx) -> (State, Task<Message>) {
    let mut state = State::new(Scope::AllInboxes, Mode::List);
    let focus = start_files(&mut state, files, ctx);
    let boxes = job_task(ctx, Job::Boxes);
    (state, Task::batch([boxes, focus]))
}

/// What Hermes needs to write the text of the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposeFacts {
    pub account: String,
    /// The account as the user knows it: name and address.
    pub from: String,
    pub to: String,
    pub subject: String,
    pub replied_text: Option<String>,
    pub attachment_names: Vec<String>,
    /// The text field already holds something the user wrote.
    pub has_text: bool,
}

pub fn compose_facts(state: &State) -> Option<ComposeFacts> {
    let form = state.compose.as_ref()?;
    let from = state
        .mailboxes
        .iter()
        .find(|mailbox| mailbox.account == form.account)
        .map_or_else(
            || form.account.clone(),
            |mailbox| format!("{} {}", mailbox.account_label, mailbox.address),
        );
    Some(ComposeFacts {
        account: form.account.clone(),
        from,
        to: [recipients_text(&form.to), form.to_input.trim().to_owned()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        subject: form.subject.trim().to_owned(),
        replied_text: form.replied_text.clone(),
        attachment_names: form
            .attachments
            .iter()
            .map(|file| file.name.clone())
            .collect(),
        has_text: form.has_text(),
    })
}

/// Hermes' text goes into the text field.
pub fn set_compose_text(state: &mut State, text: String) {
    let Some(form) = state.compose.as_mut() else {
        return;
    };
    form.editor = Editor(text_editor::Content::with_text(&text));
    form.dirty = true;
    if matches!(form.phase, Phase::NotSent { .. }) {
        form.phase = Phase::Editing;
    }
}
