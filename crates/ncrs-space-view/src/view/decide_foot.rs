//! The foot of the decide pane: what goes to the trash and what it means, the choice to empty
//! the trash afterwards, how far the choice gets, and the buttons.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Element, Length};
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::size_compact_gb;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::page_text::{ellipsis_line, page_wrapped, CutAt};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::ctx::ViewCtx;
use crate::decide::{DecideMessage, DecideNotice, DecideState};
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::state::State;
use crate::texts::{fill_count_size, fill_plural};

fn notice_line<'a>(pane: &'a DecideState, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let text = match pane.notice()? {
        DecideNotice::Trashed {
            count,
            bytes,
            emptied: true,
        } => fill_count_size(Msg::SpaceDecideTrashedEmptied, count, bytes, ctx.lang),
        DecideNotice::Trashed { count, bytes, .. } => fill_plural(
            Msg::SpaceDecideTrashedOne,
            Msg::SpaceDecideTrashed,
            count,
            bytes,
            ctx.lang,
        ),
        DecideNotice::Undone { count } => fill_plural(
            Msg::SpaceDecideUndoneOne,
            Msg::SpaceDecideUndone,
            count,
            0,
            ctx.lang,
        ),
    };
    Some(kit::paragraph(text, ctx.palette))
}

const NOTE_BAR: f32 = 3.0;
/// The height of the bordered note line.
const NOTE_HEIGHT: f32 = 34.0;

fn note<'a>(pane: &'a DecideState, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut line = row![ellipsis_line(
        ctx.lang.text(Msg::SpaceDecideTrashNote).to_owned(),
        font_size::SMALL,
        ncrs_ui_kit::APP_FONT,
        palette.text,
        CutAt::End,
    )]
    .spacing(spacing::XL)
    .align_y(alignment::Vertical::Center);
    if ctx.trash_can_purge {
        line = line.push(
            row![
                kit::labelled_checkbox(
                    if pane.empty_after() {
                        Check::On
                    } else {
                        Check::Off
                    },
                    Some(Message::Decide(DecideMessage::ToggleEmptyTrash)),
                    Some(ctx.lang.text(Msg::SpaceDecideEmptyTrash)),
                    palette,
                ),
                kit::key_cap(&ctx.keys.label(Shortcut::EmptyTrash), palette),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        );
    }
    let bordered = row![
        container("")
            .width(NOTE_BAR)
            .height(NOTE_HEIGHT)
            .style(theme::line(theme::space::worktrees())),
        container(line)
            .padding([0.0, spacing::M])
            .height(NOTE_HEIGHT)
            .align_y(alignment::Vertical::Center)
            .width(Length::Fill)
            .clip(true),
    ];
    // The bar hangs in the margin so the words start on the page edge like the rest.
    let hanging = container(bordered).padding(iced::Padding {
        top: 0.0,
        right: spacing::PAGE_INSET,
        bottom: 0.0,
        left: spacing::PAGE_INSET - NOTE_BAR - spacing::M,
    });
    let mut lines = column![hanging].spacing(spacing::XS);
    if let Some(notice) = notice_line(pane, ctx) {
        lines = lines.push(container(notice).padding([0.0, spacing::PAGE_INSET]));
    }
    lines.width(Length::Fill).into()
}

fn summary(pane: &DecideState, state: &State, ctx: ViewCtx<'_>) -> String {
    let free = state.volume_now().map_or(0, |volume| {
        volume.available.saturating_add(pane.chosen_bytes())
    });
    ncrs_i18n::fill_template(
        ctx.lang.text(Msg::SpaceDecideSummary),
        &[
            ("{chosen}", &pane.groups_chosen().to_string()),
            ("{groups}", &pane.groups().len().to_string()),
            ("{free}", &size_compact_gb(free, ctx.lang)),
        ],
    )
}

pub fn view<'a>(pane: &'a DecideState, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let trash_label = fill_plural(
        Msg::SpaceDecideTrashButtonOne,
        Msg::SpaceDecideTrashButton,
        pane.chosen_count(),
        pane.chosen_bytes(),
        ctx.lang,
    );
    let buttons = row![
        Space::new().width(Length::Fill),
        kit::key_button(
            ctx.lang.text(Msg::DialogCancel),
            "Esc",
            Some(Message::Escape),
            Tone::Secondary,
            palette,
        ),
        kit::key_button(
            &trash_label,
            &ctx.keys.label(Shortcut::Trash),
            (pane.chosen_count() > 0 && !pane.is_trashing())
                .then_some(Message::Decide(DecideMessage::Trash)),
            Tone::Primary,
            palette,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    // The sentence is long: it gets the whole width above the buttons, not a strip beside them.
    let foot = column![
        page_wrapped(
            summary(pane, state, ctx),
            font_size::SMALL,
            palette.dim_text
        ),
        buttons,
    ]
    .spacing(spacing::M);
    column![
        note(pane, ctx),
        container(foot)
            .padding([spacing::M, spacing::PAGE_INSET])
            .width(Length::Fill),
    ]
    .into()
}
