//! Hermes writes the text of a mail: the person says in a few words what it
//! should say, the model writes it, and the card shows it. Nothing is sent
//! from here: "Open in send form" hands the text back to the mail tab, where it
//! is edited and sent.

use iced::Task;
use ncrs_ai::{DraftRequest, LocalModelStatus, ModelProblem, LOCAL_MODEL};
use ncrs_i18n::Msg;
use ncrs_ui_kit::format;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::Message;
use crate::state::{Chip, ChipReply, Entry, MailCard, Part, State, Step};
use crate::texts::{fill, problem_text, text};
use crate::update::{chip, drop_working, hermes, is_busy, restart_conversation_empty, say};

/// What the send form tells Hermes about the mail it writes the text for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailDraftFacts {
    /// The id of the sending account.
    pub account: String,
    /// The sending account, as the form shows it.
    pub from: String,
    /// The recipients, as the form shows them.
    pub to: String,
    pub subject: String,
    /// The text of the mail that is answered; `None` for a mail with files.
    pub replied_text: Option<String>,
    pub attachment_names: Vec<String>,
    /// The form already holds text of the person.
    pub has_text: bool,
}

/// The mail Hermes writes for, and how far it is.
#[derive(Debug, Clone)]
pub struct MailSession {
    facts: MailDraftFacts,
    wish: Option<String>,
    draft: Option<String>,
    /// Hermes asked for the model or the AI setting and goes on when it is there.
    waits_for_model: bool,
}

/// The name of the person a mail goes to: the part before the address.
fn name_of(to: &str) -> String {
    let named = match to.split_once('<') {
        Some((name, _)) => name.trim(),
        None => to.trim(),
    };
    if named.is_empty() {
        to.trim_matches(['<', '>', ' ']).to_owned()
    } else {
        named.to_owned()
    }
}

fn open_form_chip(ctx: &Ctx) -> Chip {
    chip(
        ctx,
        Msg::HermesChatMailOpenForm,
        ChipReply::MailBackToForm,
        false,
    )
}

/// Opens a chat of its own for the mail and asks what it should say.
pub fn start_mail_draft(state: &mut State, facts: MailDraftFacts, ctx: &Ctx) -> Task<Message> {
    let thinking = state.thinking.take();
    if is_busy(state) {
        state.thinking = thinking;
        state.chats.show_live();
        return Task::none();
    }
    drop(thinking);
    restart_conversation_empty(state, ctx);
    state.open = true;
    let is_reply = facts.replied_text.is_some();
    let name = name_of(&facts.to);
    let (title, ask) = if is_reply {
        (Msg::HermesChatMailTitleReply, Msg::HermesChatMailAskReply)
    } else {
        (Msg::HermesChatMailTitleNew, Msg::HermesChatMailAskNew)
    };
    state
        .chats
        .set_live_title(fill(ctx.lang, title, &[("name", &name)]));
    state.session.mail = Some(MailSession {
        facts,
        wish: None,
        draft: None,
        waits_for_model: false,
    });
    state.step = Step::MailWish;
    say(state, text(ctx.lang, ask), vec![open_form_chip(ctx)]);
    state.sync_chats(ctx);
    crate::view::focus_input()
}

/// The words the person typed are what the mail should say.
pub fn wish(state: &mut State, ctx: &Ctx, typed: &str) -> Option<Action> {
    let session = state.session.mail.as_mut()?;
    session.wish = Some(typed.to_owned());
    ask_model(state, ctx)
}

/// Hermes asked for the model or the AI setting and it is there now.
pub fn waits_for_model(state: &State) -> bool {
    state
        .session
        .mail
        .as_ref()
        .is_some_and(|session| session.waits_for_model)
}

pub fn resume(state: &mut State, ctx: &Ctx) -> Option<Action> {
    ask_model(state, ctx)
}

/// Says why the model cannot write now, with the way to go on without it.
fn model_missing(
    state: &mut State,
    ctx: &Ctx,
    waits: bool,
    question: String,
    mut chips: Vec<Chip>,
) {
    if let Some(session) = state.session.mail.as_mut() {
        session.waits_for_model = waits;
    }
    chips.push(open_form_chip(ctx));
    say(state, question, chips);
}

fn ask_model(state: &mut State, ctx: &Ctx) -> Option<Action> {
    let session = state.session.mail.as_mut()?;
    session.waits_for_model = false;
    let wish = session.wish.clone()?;
    let facts = session.facts.clone();
    let Some(model) = ctx.model.as_ref() else {
        model_missing(
            state,
            ctx,
            false,
            text(ctx.lang, Msg::HermesChatMailNoModel),
            Vec::new(),
        );
        return None;
    };
    if !ctx.ai_on {
        model_missing(
            state,
            ctx,
            true,
            text(ctx.lang, Msg::HermesChatAiOff),
            vec![
                chip(ctx, Msg::HermesChatTurnOnAi, ChipReply::TurnOnAi, true),
                chip(ctx, Msg::HermesChatLater, ChipReply::Later, false),
            ],
        );
        return None;
    }
    let status = model.status();
    let waking = !matches!(status, LocalModelStatus::Loaded { .. });
    match status {
        LocalModelStatus::NotDownloaded => {
            model_missing(
                state,
                ctx,
                true,
                fill(
                    ctx.lang,
                    Msg::HermesChatModelMissing,
                    &[("size", &format::megabytes(LOCAL_MODEL.size))],
                ),
                vec![
                    chip(
                        ctx,
                        Msg::HermesChatModelDownload,
                        ChipReply::DownloadModel,
                        true,
                    ),
                    chip(ctx, Msg::HermesChatLater, ChipReply::Later, false),
                ],
            );
            return None;
        }
        LocalModelStatus::Failed(reason) => {
            model_missing(
                state,
                ctx,
                false,
                problem_text(ctx.lang, ModelProblem::NotLoaded(reason)),
                Vec::new(),
            );
            return None;
        }
        _ => {}
    }
    let line = if waking {
        Msg::HermesChatWaking
    } else {
        Msg::HermesChatThinking
    };
    state.thread.push(Entry::Working(text(ctx.lang, line)));
    state.drafting = Some(DraftRequest {
        from_name: facts.from,
        to: facts.to,
        subject: facts.subject,
        replied_text: facts.replied_text,
        attachment_names: facts.attachment_names,
        wish,
        lang: ctx.lang.kind_language(),
    });
    state.fresh_draft = true;
    None
}

/// The task that asks the model on a blocking thread.
pub fn launch(state: &mut State, ctx: &Ctx) -> Task<Message> {
    if !std::mem::take(&mut state.fresh_draft) {
        return Task::none();
    }
    let Some(request) = state.drafting.clone() else {
        return Task::none();
    };
    let Some(model) = ctx.model.clone() else {
        state.drafting = None;
        drop_working(state);
        return Task::none();
    };
    Task::perform(
        async move { tokio::task::spawn_blocking(move || model.draft_mail(&request)).await },
        |joined| {
            Message::MailDrafted(match joined {
                Ok(Ok(written)) => Ok(written),
                Ok(Err(error)) => Err(ModelProblem::from(&error)),
                Err(_join) => Err(ModelProblem::Internal),
            })
        },
    )
}

/// The card with the text, or why there is none.
pub fn drafted(state: &mut State, ctx: &Ctx, result: Result<String, ModelProblem>) {
    if state.drafting.take().is_none() {
        return;
    }
    drop_working(state);
    let Some(session) = state.session.mail.as_mut() else {
        return;
    };
    match result {
        Ok(written) => {
            session.draft = Some(written.clone());
            let is_reply = session.facts.replied_text.is_some();
            let (intro, title) = if is_reply {
                (
                    Msg::HermesChatMailCardIntroReply,
                    Msg::HermesChatMailCardTitleReply,
                )
            } else {
                (
                    Msg::HermesChatMailCardIntroNew,
                    Msg::HermesChatMailCardTitleNew,
                )
            };
            let facts = &session.facts;
            let mut lines = vec![
                (
                    text(ctx.lang, Msg::HermesChatMailCardFrom),
                    facts.from.clone(),
                ),
                (text(ctx.lang, Msg::HermesChatMailCardTo), facts.to.clone()),
            ];
            if !facts.attachment_names.is_empty() {
                lines.push((
                    text(ctx.lang, Msg::HermesChatMailCardAttachment),
                    facts.attachment_names.join(", "),
                ));
            }
            let card = MailCard {
                title: fill(ctx.lang, title, &[("subject", &facts.subject)]),
                facts: lines,
                text: written,
            };
            hermes(
                state,
                vec![Part::Text(text(ctx.lang, intro)), Part::MailDraft(card)],
                vec![
                    chip(
                        ctx,
                        Msg::HermesChatMailOpenCompose,
                        ChipReply::MailUseText,
                        true,
                    ),
                    chip(ctx, Msg::HermesChatCancel, ChipReply::MailBackToForm, false),
                ],
            );
        }
        Err(problem) => say(
            state,
            problem_text(ctx.lang, problem),
            vec![open_form_chip(ctx)],
        ),
    }
}

/// The buttons under the card and under the question about the form's text.
pub fn reply(state: &mut State, ctx: &Ctx, pressed: &ChipReply) -> Option<Action> {
    let session = state.session.mail.as_ref()?;
    match pressed {
        ChipReply::MailUseText => {
            let written = session.draft.clone()?;
            if session.facts.has_text {
                say(
                    state,
                    text(ctx.lang, Msg::HermesChatMailReplaceQuestion),
                    vec![
                        chip(
                            ctx,
                            Msg::HermesChatMailReplace,
                            ChipReply::MailReplaceText,
                            true,
                        ),
                        chip(
                            ctx,
                            Msg::HermesChatMailKeep,
                            ChipReply::MailBackToForm,
                            false,
                        ),
                    ],
                );
                return None;
            }
            Some(finish(state, Some(written)))
        }
        ChipReply::MailReplaceText => {
            let written = session.draft.clone()?;
            Some(finish(state, Some(written)))
        }
        _ => Some(finish(state, None)),
    }
}

fn finish(state: &mut State, written: Option<String>) -> Action {
    state.session.mail = None;
    state.step = Step::Idle;
    Action::OpenCompose { text: written }
}
