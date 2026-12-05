//! The words of the form that are made of data. The kit's mail pieces hold strings by
//! reference, so they are kept in [`Shown`], which `refresh` keeps current.

use std::time::SystemTime;

use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format::{clock_minutes, size_compact};

use super::addresses::{parse_lenient, Recipient};
use super::open::accounts;
use super::state::{AccountChoice, Compose, Phase, SendFailureKind, Shown};
use crate::state::State;
use crate::texts::{fill, folder_shown, path_text, state_word, trouble_title};

pub(in crate::compose) fn account_label<'a>(state: &'a State, account: &'a str) -> &'a str {
    state
        .mailboxes
        .iter()
        .find(|mailbox| mailbox.account == account)
        .map_or(account, |mailbox| mailbox.account_label.as_str())
}

/// The first chip, or the address that is typed whole and not yet a chip.
fn first_recipient(form: &Compose) -> Option<Recipient> {
    form.to
        .first()
        .cloned()
        .or_else(|| parse_lenient(&form.to_input).into_iter().next())
}

/// Who the mail goes to, as the head names it: the recipients that are parsed,
/// never the half-typed rest of the field.
pub(in crate::compose) fn recipient_label(form: &Compose, lang: Language) -> String {
    match first_recipient(form) {
        Some(first) => first.name.unwrap_or(first.address),
        None => lang.text(Msg::MailViewComposeNobody).to_owned(),
    }
}

/// The address of the first recipient, as the line of a send names it.
fn recipient_address(form: &Compose, lang: Language) -> String {
    match first_recipient(form) {
        Some(first) => first.address,
        None => lang.text(Msg::MailViewComposeNobody).to_owned(),
    }
}

/// "Konto › Entwürfe": where the draft of a form lies, in the folder the server named, else the
/// word for drafts.
pub(in crate::compose) fn draft_place(
    state: &State,
    form: &Compose,
    folder: Option<&str>,
    lang: Language,
) -> String {
    let word = folder
        .map(|saved| folder_shown(&state.mailboxes, &form.account, saved, lang))
        .unwrap_or_else(|| lang.text(Msg::MailViewComposeDraftsWord).to_owned());
    path_text(account_label(state, &form.account), &word)
}

/// "Konto › Entwürfe", where a draft of the form lies.
pub fn drafts_path(state: &State, form: &Compose, lang: Language) -> String {
    draft_place(state, form, form.draft_saved_in.as_deref(), lang)
}

pub(in crate::compose) fn failure_reason(
    failure: &SendFailureKind,
    attachments_size: u64,
    lang: Language,
) -> String {
    match failure {
        SendFailureKind::PasswordRejected => {
            lang.text(Msg::MailViewComposePasswordRejected).to_owned()
        }
        SendFailureKind::SignInExpired => lang.text(Msg::MailViewStateSignIn).to_owned(),
        SendFailureKind::Unreachable(_) => lang.text(Msg::MailViewStateUnreachable).to_owned(),
        SendFailureKind::TooLarge => fill(
            lang,
            Msg::MailViewComposeTooLarge,
            &[("{size}", &size_compact(attachments_size, lang))],
        ),
        SendFailureKind::Rejected(reason) => {
            fill(lang, Msg::MailViewComposeRejected, &[("{reason}", reason)])
        }
        SendFailureKind::AccountMissing => lang.text(Msg::MailViewFailureAccountMissing).to_owned(),
        SendFailureKind::NoIndex => lang.text(Msg::MailViewNoIndexTitle).to_owned(),
        SendFailureKind::Interrupted => lang.text(Msg::MailViewFailureInterrupted).to_owned(),
        SendFailureKind::Other(reason) => reason.clone(),
    }
}

pub(in crate::compose) fn clock_of(at: i64) -> String {
    let seconds = u64::try_from(at).unwrap_or_default();
    clock_minutes(Some(
        SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds),
    ))
}

fn attachments_phrase(count: usize, lang: Language) -> String {
    if count == 1 {
        lang.text(Msg::MailViewComposeAttachmentsOne).to_owned()
    } else {
        fill(
            lang,
            Msg::MailViewComposeAttachmentsMany,
            &[("{count}", &count.to_string())],
        )
    }
}

fn files_detail(form: &Compose, lang: Language) -> String {
    fill(
        lang,
        Msg::MailViewComposeSendingDetail,
        &[
            ("{files}", &attachments_phrase(form.attachments.len(), lang)),
            ("{to}", &recipient_address(form, lang)),
        ],
    )
}

/// The heading and the detail after it while the form is edited.
fn editing_words(state: &State, form: &Compose, lang: Language) -> (String, String) {
    let to = recipient_label(form, lang);
    if form.is_reply() {
        let title = fill(lang, Msg::MailViewComposeTitleReply, &[("{name}", &to)]);
        let detail = format!(
            "{} · {}",
            account_label(state, &form.account),
            form.subject.trim()
        );
        return (title, detail);
    }
    let detail = if form.attachments.is_empty() {
        fill(lang, Msg::MailViewComposeHeadDetailPlain, &[("{to}", &to)])
    } else {
        fill(
            lang,
            Msg::MailViewComposeHeadDetail,
            &[
                ("{to}", &to),
                ("{files}", &attachments_phrase(form.attachments.len(), lang)),
                ("{size}", &size_compact(form.attachments_size(), lang)),
            ],
        )
    };
    (lang.text(Msg::MailViewComposeTitleNew).to_owned(), detail)
}

/// `(status, detail, right)` of the head for the phase the form is in.
fn head_words(state: &State, form: &Compose, lang: Language) -> (String, String, String) {
    match &form.phase {
        Phase::Editing => {
            let (_title, detail) = editing_words(state, form, lang);
            let right = match form.draft_at {
                Some(at) => fill(
                    lang,
                    Msg::MailViewComposeStatusDraft,
                    &[("{time}", &clock_minutes(Some(at)))],
                ),
                None => lang.text(Msg::MailViewComposeStatusUnsent).to_owned(),
            };
            (String::new(), detail, right)
        }
        Phase::Sending { done, total } => (
            fill(
                lang,
                Msg::MailViewComposeSending,
                &[
                    ("{done}", &size_compact(*done, lang)),
                    ("{total}", &size_compact(*total, lang)),
                ],
            ),
            files_detail(form, lang),
            String::new(),
        ),
        Phase::Sent { at, folder } => {
            let place = match folder {
                Some(sent) => folder_shown(&state.mailboxes, &form.account, sent, lang),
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
                files_detail(form, lang),
                String::new(),
            )
        }
        Phase::NotSent {
            failure,
            draft_folder,
        } => {
            let detail = match draft_folder {
                Some(folder) => fill(
                    lang,
                    if form.is_reply() {
                        Msg::MailViewComposeDraftLiesShort
                    } else {
                        Msg::MailViewComposeDraftLies
                    },
                    &[(
                        "{path}",
                        &draft_place(state, form, Some(folder.as_str()), lang),
                    )],
                ),
                None => lang.text(Msg::MailViewComposeStays).to_owned(),
            };
            (
                fill(
                    lang,
                    Msg::MailViewComposeNotSent,
                    &[(
                        "{reason}",
                        &failure_reason(failure, form.attachments_size(), lang),
                    )],
                ),
                detail,
                match form.draft_at {
                    Some(at) if form.is_reply() => fill(
                        lang,
                        Msg::MailViewComposeStatusDraft,
                        &[("{time}", &clock_minutes(Some(at)))],
                    ),
                    _ => String::new(),
                },
            )
        }
    }
}

fn suggestion_lines(form: &Compose, lang: Language) -> Vec<(String, String)> {
    form.suggestions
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
        .collect()
}

fn shown_of(state: &State, form: &Compose, lang: Language) -> Shown {
    let choices = accounts(state)
        .into_iter()
        .map(|mailbox| {
            let trouble = if mailbox.account == form.account {
                state_word(&state.account_state(&mailbox.account))
                    .map(|word| lang.text(word).to_owned())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            AccountChoice {
                account: mailbox.account.clone(),
                chip: mailbox.account_label.clone(),
                address: mailbox.address.clone(),
                provider: mailbox.provider.clone(),
                trouble,
            }
        })
        .collect();
    let unavailable = accounts(state)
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
    let (head_title, head_after_title) = editing_words(state, form, lang);
    let (head_status, head_detail, head_right) = head_words(state, form, lang);
    Shown {
        accounts: choices,
        suggestions: suggestion_lines(form, lang),
        head_title,
        head_after_title,
        head_status,
        head_detail,
        head_right,
        attachments_total: fill(
            lang,
            Msg::MailViewComposeAttachmentsTotal,
            &[
                ("{count}", &form.attachments.len().to_string()),
                ("{size}", &size_compact(form.attachments_size(), lang)),
            ],
        ),
        unavailable,
        hint_keys: fill(
            lang,
            Msg::MailViewComposeHintKeys,
            &[("{send}", &super::view::send_key_label())],
        ),
        hint_drafts: fill(
            lang,
            Msg::MailViewComposeHintDrafts,
            &[("{path}", &drafts_path(state, form, lang))],
        ),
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

/// `(heading, "Entwurf in Konto › Entwürfe")` for the status line while the form is open.
pub fn status_words(state: &State, lang: Language) -> Option<(String, String)> {
    let form = state.compose.as_ref()?;
    let account = account_label(state, &form.account);
    let heading = format!("{} · {account}", form.shown.head_title);
    let detail = match form.attachments.last() {
        Some(last) => fill(
            lang,
            Msg::MailViewComposeStatusAttached,
            &[
                ("{name}", &last.name),
                ("{size}", &size_compact(form.attachments_size(), lang)),
            ],
        ),
        None => fill(
            lang,
            Msg::MailViewComposeStatusDraftIn,
            &[("{path}", &drafts_path(state, form, lang))],
        ),
    };
    Some((heading, detail))
}
