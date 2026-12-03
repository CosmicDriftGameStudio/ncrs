//! "Einsortieren…": the places the filing would take the marked mails to, and the ways out.

use iced::widget::{column, container, row, text, Column, Space};
use iced::Element;
use iced::{alignment, Length};
use ncrs_filing::sorting::PlannedFile;
use ncrs_i18n::Msg;
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton, ConfirmFocus};
use ncrs_ui_kit::format::shown_path;
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::plan_rows::{plan_action_row, plan_header, PlanActionRow, PlanFileRow, PlanLink};
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::theme::{self, font_size};
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};
use std::path::Path;

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{account_label, fill, folder_label, path_text};
use crate::update::{FilingAsk, FilingOption, FilingRow};
use ncrs_index::{RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};

const ESCAPE_KEY: &str = "Esc";

/// The plan beside the mail list: the table of the mails takes this share of the panel, the tree of
/// targets the rest.
const LEFT_PORTION: u16 = 5;
const RIGHT_PORTION: u16 = 3;
const LEFT_SHARE: f32 = 0.625;

/// The width the "Ziele" tree has beside the table: the panel is half the window, set in by the
/// padding of the body, the tree takes its portion less its own padding and the rule.
pub(in crate::view) fn goals_width(ctx: ViewCtx<'_>) -> f32 {
    let portions = f32::from(LEFT_PORTION + RIGHT_PORTION);
    (ctx.window.width / 2.0 - 2.0 * spacing::L) * f32::from(RIGHT_PORTION) / portions
        - 2.0 * spacing::M
        - 1.0
}

/// Behind the heading of a plan for several mails: the list they were marked in and how many.
/// Empty for one mail, whose source stands in its own line.
fn marked_scope(state: &State, ask: &FilingAsk, ctx: ViewCtx<'_>) -> String {
    if ask.mails.len() < 2 {
        return String::new();
    }
    fill(
        ctx.lang,
        Msg::MailViewPlanMarked,
        &[
            ("{list}", &super::list::title_and_counts(state, ctx).0),
            ("{count}", &ask.mails.len().to_string()),
        ],
    )
}

/// The folder a planned file goes to as the plan names it: the target, then the path inside it.
/// The file name stands in the tree of the targets already.
fn target_path(planned: &PlannedFile, home: &Path) -> String {
    let folder = planned.file.parent().unwrap_or(&planned.target_folder);
    match folder.strip_prefix(&planned.target_folder) {
        Ok(inside) if inside.as_os_str().is_empty() => planned.target_name.clone(),
        Ok(inside) => format!("{}/{}", planned.target_name, inside.display()),
        Err(_) => shown_path(folder, home),
    }
}

fn counted(ctx: ViewCtx<'_>, one: Msg, many: Msg, count: usize) -> String {
    let msg = if count == 1 { one } else { many };
    fill(ctx.lang, msg, &[("{count}", &count.to_string())])
}

fn mails_counted(ctx: ViewCtx<'_>, count: usize) -> String {
    counted(
        ctx,
        Msg::MailViewCountMailsOne,
        Msg::MailViewCountMails,
        count,
    )
}

fn files_counted(ctx: ViewCtx<'_>, count: usize) -> String {
    counted(
        ctx,
        Msg::MailViewCountFilesOne,
        Msg::MailViewCountFiles,
        count,
    )
}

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
                    "{left}",
                    &UNCHANGED_OKS_FOR_AUTOMATIC
                        .saturating_sub(option.unchanged_oks)
                        .to_string(),
                ),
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
    for (index, row) in ask.rows().into_iter().enumerate() {
        let (label, trail, count) = match row {
            FilingRow::Suggestion(at) => {
                let Some(option) = ask.options.get(at) else {
                    continue;
                };
                (
                    path_text(
                        account_label(state.mailboxes(), option.account()),
                        folder_label(state.mailboxes(), option.account(), &option.folder),
                    ),
                    vec![trust_text(option, ctx)],
                    Some(format!("+{}", mails_counted(ctx, option.mails.len()))),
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
    let many = ask.mails.len() > 1;
    let source = ask.mails.first().filter(|_| !many).map(|mail| {
        path_text(
            account_label(mailboxes, &mail.account),
            folder_label(mailboxes, &mail.account, &mail.folder),
        )
    });
    let mut head = column![row![
        text(title).size(font_size::BODY).color(palette.text),
        kit::dim(marked_scope(state, ask, ctx), palette),
    ]
    .spacing(spacing::M)]
    .spacing(spacing::XS);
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
    let split = !ask.options.is_empty();
    let body_width = ctx.window.width / 2.0 - 2.0 * spacing::L;
    let line_width = if split {
        body_width * LEFT_SHARE
    } else {
        body_width
    };
    let mut table = Column::new();
    for mail in &ask.mails {
        let name = state
            .items()
            .iter()
            .find(|item| item.id == mail.id)
            .map_or_else(
                || ask.subject.clone(),
                |item| format!("{} \u{b7} {}", item.subject, item.sender),
            );
        let (what, notes, color, at, links) = match ask
            .options
            .iter()
            .position(|option| option.mails.iter().any(|fitted| fitted.id == mail.id))
            .and_then(|at| ask.options.get(at).map(|option| (at, option)))
        {
            Some((at, option)) => {
                let account = option.account();
                let account_label = account_label(mailboxes, account);
                let folder = folder_label(mailboxes, account, &option.folder);
                let after = fill(
                    ctx.lang,
                    Msg::MailViewPlanMailAfter,
                    &[("{folder}", &path_text(account_label, folder))],
                );
                let (what, notes) = match option.files.iter().find(|(owner, _)| *owner == mail.id) {
                    Some((_, planned)) => {
                        let file = target_path(planned, ctx.home);
                        let what = if planned.already_there {
                            fill(ctx.lang, Msg::MailViewPlanFileThere, &[("{file}", &file)])
                        } else {
                            fill(
                                ctx.lang,
                                Msg::MailViewPlanTargetFile,
                                &[("{rule}", &option.rule_name), ("{file}", &file)],
                            )
                        };
                        (what, vec![after])
                    }
                    None => (
                        fill(
                            ctx.lang,
                            Msg::MailViewPlanTarget,
                            &[
                                ("{rule}", &option.rule_name),
                                ("{folder}", &path_text(account_label, folder)),
                            ],
                        ),
                        Vec::new(),
                    ),
                };
                (
                    what,
                    notes,
                    theme::hermes_state_color(palette, HermesFileState::Filed),
                    at,
                    Vec::new(),
                )
            }
            None => (
                ctx.lang.text(Msg::MailViewPlanNoRule).to_owned(),
                Vec::new(),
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
                    notes,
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
    let files_written = ask
        .options
        .iter()
        .flat_map(|option| &option.files)
        .filter(|(_, planned)| !planned.already_there)
        .count();
    let mut left = column![
        head,
        plan_header(
            ctx.lang.text(Msg::MailViewPlanColumnMail),
            ctx.lang.text(Msg::MailViewPlanColumnTarget),
            palette,
        ),
        table,
        kit::section(
            ctx.lang.text(Msg::MailViewPlanChoices),
            rows(ask, state, ctx),
            palette
        ),
    ]
    .spacing(spacing::M);
    if let Some(words) = note {
        left = left.push(kit::dim(words, palette));
    }
    let body: Element<'a, Message> = if split {
        row![
            container(left).width(Length::FillPortion(LEFT_PORTION)),
            theme::vertical_rule(palette.border_inactive),
            container(kit::section(
                ctx.lang.text(Msg::MailViewPlanPlaces),
                super::filing_tree::goals(ask, state, ctx),
                palette,
            ))
            .padding([0.0, spacing::M])
            .width(Length::FillPortion(RIGHT_PORTION)),
        ]
        .into()
    } else {
        left.into()
    };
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
            &if files_written > 0 {
                fill(
                    ctx.lang,
                    Msg::MailViewPlanFileAndMove,
                    &[
                        ("{files}", &files_counted(ctx, files_written)),
                        ("{mails}", &mails_counted(ctx, covered)),
                    ],
                )
            } else {
                fill(
                    ctx.lang,
                    Msg::MailViewPlanMove,
                    &[("{mails}", &mails_counted(ctx, covered))],
                )
            },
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
