//! "Einsortieren…": the places the filing would take the marked mails to, and the ways out.

use iced::widget::{column, container, row, text, Column, Space};
use iced::Element;
use iced::{alignment, Length};
use ncrs_i18n::Msg;
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton, ConfirmFocus};
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::plan_rows::{plan_action_row, plan_header, PlanActionRow, PlanFileRow, PlanLink};
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::theme::{self, font_size};
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{fill, folder_label, path_text};
use crate::update::{FilingAsk, FilingOption, FilingRow};
use ncrs_index::{RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};

const ESCAPE_KEY: &str = "Esc";

fn trust_text(option: &FilingOption, ctx: ViewCtx<'_>) -> String {
    match option.stage {
        RuleStage::Automatic => fill(
            ctx.lang,
            Msg::MailViewFilingAutomatic,
            &[("{name}", &option.rule_name)],
        ),
        RuleStage::WithOk => fill(
            ctx.lang,
            Msg::MailViewFilingTrust,
            &[
                ("{name}", &option.rule_name),
                (
                    "{count}",
                    &option
                        .unchanged_oks
                        .min(UNCHANGED_OKS_FOR_AUTOMATIC)
                        .to_string(),
                ),
                ("{total}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string()),
            ],
        ),
    }
}

fn row_of<'a>(
    index: usize,
    ask: &FilingAsk,
    label: String,
    trail: Vec<String>,
    count: Option<String>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    tree_row(
        TreeRow {
            depth: 0,
            open: None,
            label,
            chosen: index == ask.cursor,
            dim: false,
            lead: None,
            trail: count
                .map(|plus| (plus, ctx.palette.success))
                .into_iter()
                .chain(trail.into_iter().map(|text| (text, ctx.palette.dim_text)))
                .collect(),
            on_press: Message::MenuCursor(index),
        },
        ctx.palette,
    )
}

fn rows<'a>(ask: &FilingAsk, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let mut list = Column::new().spacing(spacing::XS / 2.0);
    let account = ask.mails.first().map_or("", |mail| mail.account.as_str());
    for (index, row) in ask.rows().into_iter().enumerate() {
        let (label, trail, count) = match row {
            FilingRow::Suggestion(at) => {
                let Some(option) = ask.options.get(at) else {
                    continue;
                };
                (
                    folder_label(state.mailboxes(), account, &option.folder).to_owned(),
                    vec![trust_text(option, ctx)],
                    Some(format!("+{}", option.mails.len())),
                )
            }
            FilingRow::Choose => (
                ctx.lang.text(Msg::MailViewFilingChoose).to_owned(),
                Vec::new(),
                None,
            ),
            FilingRow::RuleFromMail => (
                ctx.lang.text(Msg::MailViewFilingMakeRule).to_owned(),
                Vec::new(),
                None,
            ),
        };
        list = list.push(row_of(index, ask, label, trail, count, ctx));
    }
    list.into()
}

pub fn dialog<'a>(ask: &'a FilingAsk, state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let body = if ask.loading {
        ctx.lang.text(Msg::MailViewFilingLoading).to_owned()
    } else if ask.options.is_empty() {
        ctx.lang.text(Msg::MailViewFilingNone).to_owned()
    } else if ask.mails.len() > 1 {
        fill(
            ctx.lang,
            Msg::MailViewFilingBodyMany,
            &[("{count}", &ask.mails.len().to_string())],
        )
    } else {
        fill(
            ctx.lang,
            Msg::MailViewFilingBody,
            &[("{subject}", &ask.subject)],
        )
    };
    confirm_dialog(
        Confirm {
            title: ctx.lang.text(Msg::MailViewFilingTitle).to_owned(),
            body,
            list: Some(rows(ask, state, ctx)),
            cancel: ConfirmButton {
                label: ctx.lang.text(Msg::DialogCancel),
                key: Some(ESCAPE_KEY.to_owned()),
            },
            confirm: ConfirmButton {
                label: ctx.lang.text(Msg::MailViewFilingConfirm),
                key: None,
            },
            tone: Tone::Primary,
            focus: ConfirmFocus::Confirm,
            on_cancel: Message::CloseMenu,
            on_confirm: Message::MenuEnter,
            window: ctx.window,
            lang: ctx.lang,
            size: DialogSize::Large,
            hint: None,
        },
        ctx.palette,
    )
}

/// The plan in the panel beside the list: the mails with where each would go, the places to
/// choose from, and the counts with the buttons at the bottom.
pub fn plan_panel<'a>(
    ask: &'a FilingAsk,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mailboxes = state.mailboxes();
    let account = ask.mails.first().map_or("", |mail| mail.account.as_str());
    let title = if ask.mails.len() > 1 {
        fill(
            ctx.lang,
            Msg::MailViewFilingPlanMany,
            &[("{count}", &ask.mails.len().to_string())],
        )
    } else {
        fill(
            ctx.lang,
            Msg::MailViewFilingPlanOne,
            &[("{subject}", &ask.subject)],
        )
    };
    let source = ask.mails.first().map(|mail| {
        let account_label = mailboxes
            .iter()
            .find(|mailbox| mailbox.account == mail.account)
            .map_or(mail.account.as_str(), |mailbox| {
                mailbox.account_label.as_str()
            });
        path_text(
            account_label,
            folder_label(mailboxes, &mail.account, &mail.folder),
        )
    });
    let mut head =
        column![text(title).size(font_size::BODY).color(palette.text)].spacing(spacing::XS);
    if let Some(place) = source {
        head = head.push(
            row![
                kit::dim(ctx.lang.text(Msg::MailViewPlanSource), palette),
                text(place).size(font_size::BODY).color(palette.text),
            ]
            .spacing(spacing::M),
        );
    }
    let note = if ask.loading {
        Some(ctx.lang.text(Msg::MailViewFilingLoading))
    } else if ask.options.is_empty() {
        Some(ctx.lang.text(Msg::MailViewFilingNone))
    } else {
        None
    };
    let line_width = ctx.window.width / 2.0;
    let mut table = Column::new();
    for mail in &ask.mails {
        let name = state
            .items()
            .iter()
            .find(|item| item.id == mail.id)
            .map_or_else(
                || ask.subject.clone(),
                |item| format!("{} \u{b7} {}", item.sender, item.subject),
            );
        let (what, color, at, links) = match ask
            .options
            .iter()
            .position(|option| option.mails.iter().any(|fitted| fitted.id == mail.id))
            .and_then(|at| ask.options.get(at).map(|option| (at, option)))
        {
            Some((at, option)) => (
                fill(
                    ctx.lang,
                    Msg::MailViewPlanTarget,
                    &[
                        ("{rule}", &option.rule_name),
                        ("{folder}", folder_label(mailboxes, account, &option.folder)),
                    ],
                ),
                theme::hermes_state_color(palette, HermesFileState::Filed),
                at,
                Vec::new(),
            ),
            None => (
                ctx.lang.text(Msg::MailViewPlanNoRule).to_owned(),
                theme::hermes_state_color(palette, HermesFileState::Inquiry),
                ask.options.len(),
                vec![
                    PlanLink {
                        label: ctx.lang.text(Msg::MailViewFilingChoose).to_owned(),
                        on_press: Message::MenuRow(ask.options.len()),
                    },
                    PlanLink {
                        label: ctx.lang.text(Msg::MailViewFilingMakeRule).to_owned(),
                        on_press: Message::MenuRow(ask.options.len() + 1),
                    },
                    PlanLink {
                        label: ctx.lang.text(Msg::MailViewPlanLeave).to_owned(),
                        on_press: Message::CloseMenu,
                    },
                ],
            ),
        };
        table = table.push(plan_action_row(
            PlanActionRow {
                file: PlanFileRow {
                    name,
                    what,
                    what_color: color,
                    chip: None,
                    chosen: ask.cursor == at,
                    on_press: Message::MenuCursor(at),
                },
                links,
                marked_link: None,
            },
            line_width,
            palette,
        ));
    }
    let covered = ask
        .mails
        .iter()
        .filter(|mail| {
            ask.options
                .iter()
                .any(|option| option.mails.iter().any(|fitted| fitted.id == mail.id))
        })
        .count();
    let without = ask.mails.len() - covered;
    let mut body = column![
        head,
        plan_header(
            ctx.lang.text(Msg::MailViewPlanColumnMail),
            ctx.lang.text(Msg::MailViewPlanColumnTarget),
            palette,
        ),
        table,
        kit::section(
            ctx.lang.text(Msg::MailViewPlanPlaces),
            rows(ask, state, ctx),
            palette
        ),
    ]
    .spacing(spacing::M);
    if let Some(words) = note {
        body = body.push(kit::dim(words, palette));
    }
    let count_text =
        |msg: Msg, count: usize| fill(ctx.lang, msg, &[("{count}", &count.to_string())]);
    let mut footer = row![
        text(ctx.lang.text(Msg::MailViewPlanFooterTitle))
            .size(font_size::SMALL)
            .color(palette.accent),
        kit::dim(count_text(Msg::MailViewPlanRead, ask.mails.len()), palette),
        text(count_text(Msg::MailViewPlanByRule, covered))
            .size(font_size::SMALL)
            .color(theme::hermes_state_color(palette, HermesFileState::Filed)),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if without > 0 {
        footer = footer.push(
            text(count_text(Msg::MailViewPlanWithoutRule, without))
                .size(font_size::SMALL)
                .color(theme::hermes_state_color(palette, HermesFileState::Inquiry)),
        );
    }
    let footer_line = footer
        .push(Space::new().width(Length::Fill))
        .push(kit::button(
            ctx.lang.text(Msg::DialogCancel),
            Some(Message::CloseMenu),
            Tone::Secondary,
            palette,
        ))
        .push(kit::enter_button(
            &count_text(Msg::MailViewPlanMove, covered),
            (!ask.loading).then_some(Message::MenuEnter),
            Tone::Primary,
            palette,
        ));
    kit::panel_frame(
        column![
            container(body).padding(spacing::L).height(Length::Fill),
            theme::horizontal_rule(palette.border_inactive),
            container(footer_line).padding(spacing::M),
        ],
        palette,
    )
}
