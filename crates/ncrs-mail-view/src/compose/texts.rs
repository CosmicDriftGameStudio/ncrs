//! The words of the form that are made of data. The kit's mail pieces hold strings by
//! reference, so they are kept in [`Shown`], which `refresh` keeps current.

use std::time::{Duration, SystemTime};

use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format::{clock_minutes, size_shown};

use super::addresses::parse_lenient;
use super::open::accounts;
use super::state::{Compose, Phase, SendFailureKind, Shown};
use crate::state::State;
use crate::texts::{fill, folder_label, path_text, state_word, trouble_title};

const BYTES_PER_KB: u64 = 1024;

fn account_label<'a>(state: &'a State, account: &'a str) -> &'a str {
    state
        .mailboxes
        .iter()
        .find(|mailbox| mailbox.account == account)
        .map_or(account, |mailbox| mailbox.account_label.as_str())
}

/// Who the mail goes to, as the head names it: the recipients that are parsed,
/// never the half-typed rest of the field.
pub(in crate::compose) fn recipient_label(form: &Compose, lang: Language) -> String {
    match parse_lenient(&form.to).into_iter().next() {
        Some(first) => first.name.unwrap_or(first.address),
        None => lang.text(Msg::MailViewComposeNobody).to_owned(),
    }
}

/// "Konto › Entwürfe", where a draft of the form lies.
pub fn drafts_path(state: &State, form: &Compose, lang: Language) -> String {
    let folder = form
        .draft_saved_in
        .as_deref()
        .map(|saved| folder_label(&state.mailboxes, &form.account, saved).to_owned())
        .unwrap_or_else(|| lang.text(Msg::MailViewComposeDraftsWord).to_owned());
    path_text(account_label(state, &form.account), &folder)
}

fn failure_reason(failure: &SendFailureKind, lang: Language) -> String {
    match failure {
        SendFailureKind::PasswordRejected => lang.text(Msg::MailViewStatePassword).to_owned(),
        SendFailureKind::SignInExpired => lang.text(Msg::MailViewStateSignIn).to_owned(),
        SendFailureKind::Unreachable(_) => lang.text(Msg::MailViewStateUnreachable).to_owned(),
        SendFailureKind::TooLarge => lang.text(Msg::MailViewComposeTooLarge).to_owned(),
        SendFailureKind::Rejected(reason) => {
            fill(lang, Msg::MailViewComposeRejected, &[("{reason}", reason)])
        }
        SendFailureKind::AccountMissing => lang.text(Msg::MailViewFailureAccountMissing).to_owned(),
        SendFailureKind::NoIndex => lang.text(Msg::MailViewNoIndexTitle).to_owned(),
        SendFailureKind::Interrupted => lang.text(Msg::MailViewFailureInterrupted).to_owned(),
        SendFailureKind::Other(reason) => reason.clone(),
    }
}

fn clock_of(at: i64) -> String {
    let seconds = u64::try_from(at).unwrap_or_default();
    clock_minutes(Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)))
}

fn files_phrase(count: usize, lang: Language) -> String {
    if count == 1 {
        lang.text(Msg::MailViewFilesOne).to_owned()
    } else {
        fill(
            lang,
            Msg::MailViewFilesMany,
            &[("{count}", &count.to_string())],
        )
    }
}

fn files_detail(form: &Compose, lang: Language, to: &str) -> String {
    fill(
        lang,
        Msg::MailViewComposeSendingDetail,
        &[
            ("{files}", &files_phrase(form.attachments.len(), lang)),
            ("{to}", to),
        ],
    )
}

/// What the head says while the form is edited; it stays above the progress of a send.
fn editing_words(form: &Compose, lang: Language) -> (String, String) {
    let to = recipient_label(form, lang);
    let title = if form.is_reply() {
        fill(
            lang,
            Msg::MailViewComposeTitleReply,
            &[(
                "{subject}",
                super::open::subject_without_reply_prefix(&form.subject),
            )],
        )
    } else {
        lang.text(Msg::MailViewComposeTitleNew).to_owned()
    };
    let detail = if form.attachments.is_empty() {
        fill(lang, Msg::MailViewComposeHeadDetailPlain, &[("{to}", &to)])
    } else {
        fill(
            lang,
            Msg::MailViewComposeHeadDetail,
            &[
                ("{to}", &to),
                ("{files}", &files_phrase(form.attachments.len(), lang)),
                ("{size}", &size_shown(form.attachments_size(), lang)),
            ],
        )
    };
    (title, detail)
}

/// Title and detail of the head for the phase the form is in.
fn head_words(state: &State, form: &Compose, lang: Language) -> (String, String) {
    let to = recipient_label(form, lang);
    match &form.phase {
        Phase::Editing => editing_words(form, lang),
        Phase::Sending { done, total } => (
            fill(
                lang,
                Msg::MailViewComposeSending,
                &[
                    ("{done}", &(done / BYTES_PER_KB).to_string()),
                    ("{total}", &total.div_ceil(BYTES_PER_KB).to_string()),
                ],
            ),
            files_detail(form, lang, &to),
        ),
        Phase::Sent { at, folder } => {
            let place = match folder {
                Some(sent) => folder_label(&state.mailboxes, &form.account, sent).to_owned(),
                None => lang.text(Msg::MailViewComposeSentWord).to_owned(),
            };
            (
                fill(
                    lang,
                    Msg::MailViewComposeSent,
                    &[
                        ("{time}", &clock_of(*at)),
                        (
                            "{path}",
                            &path_text(account_label(state, &form.account), &place),
                        ),
                    ],
                ),
                files_detail(form, lang, &to),
            )
        }
        Phase::NotSent {
            failure,
            draft_folder,
        } => {
            let detail = match draft_folder {
                Some(folder) => fill(
                    lang,
                    Msg::MailViewComposeDraftLies,
                    &[(
                        "{path}",
                        &path_text(
                            account_label(state, &form.account),
                            folder_label(&state.mailboxes, &form.account, folder),
                        ),
                    )],
                ),
                None => lang.text(Msg::MailViewComposeStays).to_owned(),
            };
            (
                fill(
                    lang,
                    Msg::MailViewComposeNotSent,
                    &[("{reason}", &failure_reason(failure, lang))],
                ),
                detail,
            )
        }
    }
}

fn shown_of(state: &State, form: &Compose, lang: Language) -> Shown {
    let accounts = accounts(state)
        .into_iter()
        .map(|mailbox| {
            let mut label = format!("{} · {}", mailbox.account_label, mailbox.address);
            if let Some(word) = state_word(&state.account_state(&mailbox.account)) {
                label.push_str(" · ");
                label.push_str(lang.text(word));
            }
            (mailbox.account.clone(), label)
        })
        .collect();
    let suggestions = form
        .suggestions
        .iter()
        .map(|hint| {
            let name = if hint.name.is_empty() {
                hint.address.as_str()
            } else {
                hint.name.as_str()
            };
            let count = hint.mails.to_string();
            let line = if hint.mails == 1 {
                fill(lang, Msg::MailViewComposeSuggestionOne, &[("{name}", name)])
            } else {
                fill(
                    lang,
                    Msg::MailViewComposeSuggestionMany,
                    &[("{name}", name), ("{count}", &count)],
                )
            };
            (line, hint.address.clone())
        })
        .collect();
    let unavailable = super::open::accounts(state)
        .into_iter()
        .filter_map(|mailbox| {
            let account_state = state.account_state(&mailbox.account);
            (!account_state.is_ready()).then(|| {
                (
                    mailbox.account_label.clone(),
                    trouble_title(&account_state, lang),
                )
            })
        })
        .collect();
    let (head_title, head_detail) = head_words(state, form, lang);
    let (form_title, form_detail) = editing_words(form, lang);
    let account_state = state.account_state(&form.account);
    let trouble = if account_state.is_ready() {
        String::new()
    } else {
        format!(
            "{}: {}",
            account_label(state, &form.account),
            trouble_title(&account_state, lang)
        )
    };
    Shown {
        accounts,
        suggestions,
        head_title,
        head_detail,
        form_title,
        form_detail,
        attachments_total: fill(
            lang,
            Msg::MailViewComposeAttachmentsTotal,
            &[
                ("{files}", &files_phrase(form.attachments.len(), lang)),
                ("{size}", &size_shown(form.attachments_size(), lang)),
            ],
        ),
        trouble,
        unavailable,
    }
}

pub fn refresh(state: &mut State, lang: Language) {
    let shown = state
        .compose
        .as_ref()
        .map(|form| shown_of(state, form, lang));
    if let (Some(form), Some(words)) = (state.compose.as_mut(), shown) {
        form.shown = words;
    }
}
