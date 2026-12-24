//! The plan in the panel beside the mail list: one column with the mails and where each goes, the
//! choice under the mail at the bar, the tree of targets folded under them and the buttons at the
//! bottom.

use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Element, Length};
use ncrs_core::Selection;
use ncrs_filing::sorting::PlannedFile;
use ncrs_i18n::Msg;
use ncrs_index::{DocumentId, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::choice_block::{choice_block, ChoiceOption};
use ncrs_ui_kit::file_row::RowClick;
use ncrs_ui_kit::format::shown_path;
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::info_card::{card_text, explain_link, info_card_closable, CardClose};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::mail_kit::{plan_mail_row, MailMarks, PlanInk, PlanMailRow};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::plan_rows::pane_scroll;
use ncrs_ui_kit::theme::{self, font_size, spacing};
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};

use super::filing::{files_counted, mails_counted};
use super::filing_tree::target_label;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{account_label, fill, folder_label, path_text};
use crate::update::{FilingAsk, FilingRow};

/// The room left of the choice block: where the text of a row starts.
const BLOCK_INDENT: f32 = 32.0;
const SCROLL_ID: &str = "mail-filing-plan";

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

/// The target and the path inside it down to the file, uncut: `Versicherung › 2026 › Datei.pdf`.
fn whole_path(planned: &PlannedFile, ctx: ViewCtx<'_>) -> String {
    match planned.file.strip_prefix(&planned.target_folder) {
        Ok(inside) => std::iter::once(target_label(ctx, &planned.target_name))
            .chain(
                inside
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned()),
            )
            .collect::<Vec<_>>()
            .join(" \u{203a} "),
        Err(_) => shown_path(&planned.file, ctx.home),
    }
}

fn ok_words(ctx: ViewCtx<'_>, stage: RuleStage, unchanged_oks: u32) -> String {
    match stage {
        RuleStage::Automatic => String::new(),
        RuleStage::WithOk => fill(
            ctx.lang,
            Msg::FilingViewMailStageOk,
            &[(
                "{done}",
                &unchanged_oks.min(UNCHANGED_OKS_FOR_AUTOMATIC).to_string(),
            )],
        ),
    }
}

/// What a mail with a rule says on its lines.
struct Words {
    what: String,
    ink: PlanInk,
    status: HermesFileState,
    ok: String,
    recognised: String,
}

/// The attachment of a mail no rule fits and what Hermes read in it; known once the mail is read.
fn attachment_line(state: &State, ctx: ViewCtx<'_>, mail: DocumentId) -> String {
    let Some(body) = state.body().filter(|body| body.id == mail) else {
        return String::new();
    };
    let Some(first) = body.attachments.first() else {
        return String::new();
    };
    let named = fill(
        ctx.lang,
        Msg::MailViewPlanAttachment,
        &[("{name}", &first.file_name)],
    );
    let read = body
        .filing
        .as_ref()
        .map(|filing| crate::texts::recognized_line_of(filing, ctx.lang))
        .filter(|line| !line.is_empty());
    [Some(named), read]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

fn words_of(ask: &FilingAsk, state: &State, ctx: ViewCtx<'_>, mail: DocumentId) -> Words {
    let mailboxes = state.mailboxes();
    let Some(option) = ask.option_of(mail).and_then(|at| ask.options.get(at)) else {
        return Words {
            what: ctx.lang.text(Msg::MailViewPlanNoRule).to_owned(),
            ink: PlanInk::Warn,
            status: HermesFileState::Inquiry,
            ok: String::new(),
            recognised: attachment_line(state, ctx, mail),
        };
    };
    let account = option.account();
    let folder = path_text(
        account_label(mailboxes, account),
        folder_label(mailboxes, account, &option.folder),
    );
    let after = fill(
        ctx.lang,
        Msg::MailViewPlanMailAfter,
        &[("{folder}", &folder)],
    );
    let rule = fill(
        ctx.lang,
        Msg::MailViewPlanRuleNamed,
        &[("{rule}", &option.rule_name)],
    );
    let ok = ok_words(ctx, option.stage, option.unchanged_oks);
    match option.files.iter().find(|(owner, _)| *owner == mail) {
        Some((_, planned)) => {
            let file = whole_path(planned, ctx);
            if planned.already_there {
                Words {
                    what: fill(ctx.lang, Msg::MailViewPlanFileThere, &[("{file}", &file)]),
                    ink: PlanInk::Dim,
                    status: HermesFileState::Planned,
                    ok,
                    recognised: [ctx.lang.text(Msg::MailViewPlanSameContent), &after, &rule]
                        .join(" \u{b7} "),
                }
            } else {
                Words {
                    what: fill(ctx.lang, Msg::MailViewPlanTargetFile, &[("{file}", &file)]),
                    ink: PlanInk::New,
                    status: HermesFileState::Planned,
                    ok,
                    recognised: [after, rule].join(" \u{b7} "),
                }
            }
        }
        None => Words {
            what: fill(
                ctx.lang,
                Msg::MailViewPlanTarget,
                &[("{rule}", &option.rule_name), ("{folder}", &folder)],
            ),
            ink: PlanInk::New,
            status: HermesFileState::Planned,
            ok,
            recognised: String::new(),
        },
    }
}

fn mail_row<'a>(
    ask: &FilingAsk,
    state: &'a State,
    ctx: ViewCtx<'a>,
    mail: DocumentId,
    at_the_bar: bool,
) -> Element<'a, Message> {
    let position = state.items().iter().position(|item| item.id == mail);
    let item = position.and_then(|index| state.items().get(index));
    let date = position
        .and_then(|index| state.shown.rows.get(index))
        .map_or_else(String::new, |shown| shown.date.clone());
    let words = words_of(ask, state, ctx, mail);
    plan_mail_row(
        PlanMailRow {
            marks: MailMarks {
                unread: false,
                answered: false,
                attachments: item.map_or(0, |found| found.attachments),
            },
            account: String::new(),
            sender: item.map_or_else(String::new, |found| found.sender.clone()),
            subject: item.map_or_else(|| ask.subject.clone(), |found| found.subject.clone()),
            what: words.what,
            what_ink: words.ink,
            ok: words.ok,
            ok_tip: String::new(),
            date,
            status: words.status,
            recognised: words.recognised,
            name_extra: String::new(),
            extra: Vec::new(),
            candidates: Vec::new(),
            actions: Vec::new(),
            left_alone: false,
            mark: Selection {
                tagged: false,
                cursor: at_the_bar,
            },
        },
        true,
        ctx.palette,
        move |_: RowClick| Message::PlanMail(mail),
    )
}

/// "Wohin damit?" under the mail at the bar: three choices, 1 to 3, the one the keyboard is on
/// outlined.
fn choices<'a>(
    ask: &FilingAsk,
    state: &State,
    ctx: ViewCtx<'a>,
    bar: DocumentId,
) -> Element<'a, Message> {
    let first = ask.options.len();
    let sender = state
        .items()
        .iter()
        .find(|item| item.id == bar)
        .map_or_else(String::new, |item| item.sender.clone());
    let option =
        |key: &'static str, label: Msg, detail: String, row: FilingRow, at: usize| ChoiceOption {
            key,
            label: ctx.lang.text(label).to_owned(),
            detail,
            danger: false,
            marked: ask.current_row() == row,
            on_press: Message::MenuRow(first + at),
        };
    // Without targets the chosen folder is for the marked mails of one account: a folder belongs
    // to its account, so marked mails of another one stay where they are.
    let (note, folder) = if ctx.targets.is_empty() && ask.mails.len() > 1 {
        ("", Msg::MailViewPlanChoiceFolderAll)
    } else {
        let note = ctx.lang.text(Msg::MailViewPlanChoiceNote);
        (note, Msg::MailViewPlanChoiceFolder)
    };
    choice_block(
        ctx.lang.text(Msg::MailViewPlanChoices),
        note,
        vec![
            option(
                "1",
                Msg::MailViewFilingChoose,
                ctx.lang.text(folder).to_owned(),
                FilingRow::Choose,
                0,
            ),
            option(
                "2",
                Msg::MailViewFilingMakeRule,
                fill(
                    ctx.lang,
                    Msg::MailViewPlanChoiceRule,
                    &[("{sender}", &sender)],
                ),
                FilingRow::RuleFromMail,
                1,
            ),
            option(
                "3",
                Msg::MailViewPlanLeave,
                ctx.lang.text(Msg::MailViewPlanChoiceLeave).to_owned(),
                FilingRow::Leave,
                2,
            ),
        ],
        BLOCK_INDENT,
        ctx.palette,
    )
}

fn explanation<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    info_card_closable(
        "",
        CardClose {
            label: ctx.lang.text(Msg::MailViewPlanExplainHide).to_owned(),
            on_press: Message::ToggleExplanation,
        },
        vec![
            card_text(ctx.lang.text(Msg::MailViewPlanExplainIntro), ctx.palette),
            card_text(ctx.lang.text(Msg::MailViewPlanExplainOk), ctx.palette),
        ],
        ctx.palette,
    )
}

fn places<'a>(ask: &'a FilingAsk, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let head = tree_row(
        TreeRow {
            depth: 0,
            open: Some(ask.tree_open),
            label: ctx.lang.text(Msg::MailViewPlanPlaces).to_owned(),
            chosen: false,
            dim: false,
            lead: None,
            trail: vec![(
                ctx.lang.text(Msg::MailViewPlanPlacesNote).replace(
                    "{key}",
                    &ncrs_ui_kit::format::menu_key_arrow_label('\u{2190}'),
                ),
                ctx.palette.dim_text,
            )],
            on_press: Message::ToggleTree,
        },
        ctx.palette,
    );
    if ask.tree_open {
        column![head, super::filing_tree::goals(ask, state, ctx)]
            .spacing(spacing::XS)
            .into()
    } else {
        head
    }
}

fn head<'a>(ask: &FilingAsk, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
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
    let mut line = row![
        text(title).size(font_size::BODY).color(palette.text),
        kit::dim(marked_scope(state, ask, ctx), palette),
        Space::new().width(Length::Fill),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if ctx.explanation_hidden {
        line = line.push(explain_link(
            ctx.lang.text(Msg::MailViewPlanExplainLink),
            Message::ToggleExplanation,
            palette,
        ));
    }
    let mut head = column![line].spacing(spacing::XS);
    if let Some(mail) = ask.mails.first().filter(|_| ask.mails.len() == 1) {
        head = head.push(
            row![
                kit::dim(ctx.lang.text(Msg::MailViewPlanSource), palette),
                text(path_text(
                    account_label(mailboxes, &mail.account),
                    folder_label(mailboxes, &mail.account, &mail.folder),
                ))
                .size(font_size::BODY)
                .color(palette.text),
            ]
            .spacing(spacing::M),
        );
    }
    head.into()
}

/// The plan in the panel beside the list: the mails with where each would go, the choice under
/// the mail at the bar, the tree of targets, and the counts with the buttons at the bottom.
pub fn plan_panel<'a>(
    ask: &'a FilingAsk,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let bar_mail = ask.mail_at_the_bar();
    let gap = |content: Element<'a, Message>| -> Element<'a, Message> {
        container(content).padding([spacing::XS, 0.0]).into()
    };
    let mut rows: Vec<Element<'a, Message>> = vec![gap(head(ask, state, ctx))];
    if !ctx.explanation_hidden {
        rows.push(gap(explanation(ctx)));
    }
    if ask.loading {
        rows.push(gap(kit::dim(
            ctx.lang.text(Msg::MailViewFilingLoading),
            palette,
        )));
    }
    let mut table = column![];
    for mail in &ask.mails {
        let at_the_bar = match bar_mail {
            Some(under) => under == mail.id,
            None => ask.row_of_mail(mail.id) == ask.cursor,
        };
        table = table.push(mail_row(ask, state, ctx, mail.id, at_the_bar));
        if let Some(bar) = bar_mail.filter(|bar| *bar == mail.id) {
            table = table.push(choices(ask, state, ctx, bar));
        }
    }
    rows.push(table.into());
    if !ask.options.is_empty() {
        rows.push(gap(places(ask, state, ctx)));
    }
    let covered = ask
        .mails
        .iter()
        .filter(|mail| ask.has_rule(mail.id))
        .count();
    let without = ask.mails.len() - covered;
    let files_written = ask
        .options
        .iter()
        .flat_map(|option| &option.files)
        .filter(|(_, planned)| !planned.already_there)
        .count();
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
            (!ask.loading).then_some(Message::key(PageKey::Enter)),
            Tone::Primary,
            palette,
        ));
    kit::panel_frame(
        column![
            container(pane_scroll(SCROLL_ID, rows))
                .padding(spacing::PANE_INSET)
                .height(Length::Fill),
            container(footer_line).padding([spacing::M, spacing::PANE_INSET]),
        ],
        palette,
    )
}
