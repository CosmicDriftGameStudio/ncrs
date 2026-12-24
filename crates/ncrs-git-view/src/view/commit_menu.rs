//! The question before a hard reset and the dialog that asks for a tag name.

use iced::widget::column;
use iced::Element;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::frame::{DialogSize, EnterKey, Frame};
use ncrs_ui_kit::kit::{dim, error_line, paragraph, text_field, Tone};
use ncrs_ui_kit::page::question::Question as Buttons;
use ncrs_ui_kit::theme::spacing;

use crate::actions::{Question, TagDraft};
use crate::ctx::ViewCtx;
use crate::message::Message;

use super::overlay::{asking, Asked};

pub const TAG_ID: &str = "git-tag-name";

/// The question before a hard reset.
pub fn reset_dialog<'a>(
    question: &'a Question,
    buttons: Buttons,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let Question::ResetHard {
        branch,
        sha,
        commits,
        changed_files,
    } = question
    else {
        return column![].into();
    };
    let lang = ctx.lang;
    let short: String = sha.chars().take(7).collect();
    let text = fill_template(
        lang.text(Msg::GitViewAskResetHardText),
        &[
            ("{branch}", branch),
            ("{sha}", &short),
            ("{commits}", &commits.to_string()),
            ("{files}", &changed_files.to_string()),
        ],
    );
    asking(
        Asked {
            title: fill_template(
                lang.text(Msg::GitViewAskResetHardTitle),
                &[("{branch}", branch)],
            ),
            body: text,
            list: None,
            confirm: lang.text(Msg::GitViewAskResetHardButton),
            tone: Tone::Danger,
        },
        buttons,
        ctx,
    )
}

pub fn tag_dialog<'a>(draft: &'a TagDraft, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let short: String = draft.sha.chars().take(7).collect();
    let mut name_field = column![
        paragraph(lang.text(Msg::GitViewTagName), palette),
        text_field(
            lang.text(Msg::GitViewTagNamePlaceholder),
            &draft.name,
            TAG_ID,
            Some(Message::TagNameChanged),
            Message::CreateTag,
            palette,
        ),
    ]
    .spacing(spacing::XS);
    if let Some(problem) = &draft.problem {
        name_field = name_field.push(error_line(problem.as_str(), palette));
    }
    let content = column![
        name_field,
        dim(
            fill_template(lang.text(Msg::GitViewTagAt), &[("{sha}", &short)]),
            palette
        ),
    ]
    .spacing(spacing::M);
    let ready = draft.problem.is_none() && !draft.name.trim().is_empty();
    Frame::new(
        lang.text(Msg::GitViewTagTitle),
        content,
        DialogSize::Medium,
        ctx.window,
        lang,
        palette,
    )
    .ask(
        Msg::GitViewDialogCancel,
        Message::CloseDialog,
        (
            lang.text(Msg::GitViewTagCreate),
            ready.then_some(Message::CreateTag),
            Tone::Primary,
        ),
        EnterKey::Cap,
    )
    .into_element()
}
