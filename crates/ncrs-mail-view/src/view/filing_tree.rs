//! The "Ziele" tree of the plan beside the mail list: the folders the attachments of the marked
//! mails come into, each with the count of files that arrive, and the mail folders the mails go to.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iced::widget::{column, Column};
use iced::Element;
use ncrs_filing::sorting::PlannedFile;
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::{estimated_width, fit_end};
use ncrs_ui_kit::kit::SCROLL_LANE;
use ncrs_ui_kit::theme::{font_size, spacing};
use ncrs_ui_kit::tree_list::{
    tree_legend, tree_row, TreeRow, LABEL_LEAD, LEAD_WIDTH, SIGN_NEW, SIGN_OLD_NAME,
    SIGN_SAME_CONTENT, TREE_INDENT,
};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{account_label, folder_label, path_text};
use crate::update::FilingAsk;

/// A file below a target, and the line of the plan it belongs to.
struct Arriving<'a> {
    planned: &'a PlannedFile,
    option: usize,
}

/// One line of the tree.
struct Line {
    depth: usize,
    open: Option<bool>,
    label: String,
    lead: Option<&'static str>,
    trail: Vec<(String, iced::Color)>,
    dim: bool,
}

/// The label, ending with "…" where the pane has no room for it beside the lead and the trail.
fn fitted_label(line: &Line, ctx: ViewCtx<'_>) -> String {
    let trail: f32 = line
        .trail
        .iter()
        .map(|(shown, _)| estimated_width(shown, font_size::SMALL) + spacing::XS)
        .sum::<f32>()
        + if line.trail.is_empty() {
            0.0
        } else {
            spacing::XS
        };
    let lead = if line.lead.is_some() {
        LEAD_WIDTH + spacing::XS
    } else {
        0.0
    };
    let room = super::filing::goals_width(ctx)
        - 2.0 * spacing::CELL_PADDING_X
        - SCROLL_LANE
        - TREE_INDENT * line.depth as f32
        - LABEL_LEAD
        - lead
        - trail;
    fit_end(&line.label, room.max(0.0), font_size::BODY)
}

fn row_of<'a>(line: Line, option: usize, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let label = fitted_label(&line, ctx);
    tree_row(
        TreeRow {
            depth: line.depth,
            open: line.open,
            label,
            chosen: false,
            dim: line.dim,
            lead: line.lead.map(|mark| (mark.to_owned(), ctx.palette.text)),
            trail: line.trail,
            on_press: Message::MenuCursor(option),
        },
        ctx.palette,
    )
}

/// `Z3 Versicherung`: the target with the number it has in the filing tab.
pub(in crate::view) fn target_label(ctx: ViewCtx<'_>, name: &str) -> String {
    match ctx
        .targets
        .iter()
        .position(|setting| setting.target.name == name)
    {
        Some(at) => format!(
            "{} {name}",
            ncrs_ui_kit::format::target_number(at, ctx.lang)
        ),
        None => name.to_owned(),
    }
}

fn plus(count: usize, ctx: ViewCtx<'_>) -> (String, iced::Color) {
    (format!("+{count}"), ctx.palette.success)
}

fn last_part(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |part| part.to_string_lossy().into_owned())
}

/// The folders between `root` and `file`, outermost first.
fn folders_between(root: &Path, file: &Path) -> Vec<PathBuf> {
    let Some(parent) = file.parent().and_then(|dir| dir.strip_prefix(root).ok()) else {
        return Vec::new();
    };
    let mut folders = Vec::new();
    let mut walked = root.to_path_buf();
    for part in parent.components() {
        walked.push(part);
        folders.push(walked.clone());
    }
    folders
}

fn target_rows<'a>(
    ask: &'a FilingAsk,
    ctx: ViewCtx<'a>,
    mut list: Column<'a, Message>,
) -> Column<'a, Message> {
    let mut targets: BTreeMap<&Path, (&str, Vec<Arriving<'a>>)> = BTreeMap::new();
    for (option_at, option) in ask.options.iter().enumerate() {
        for (_, planned) in &option.files {
            targets
                .entry(planned.target_folder.as_path())
                .or_insert_with(|| (planned.target_name.as_str(), Vec::new()))
                .1
                .push(Arriving {
                    planned,
                    option: option_at,
                });
        }
    }
    for (folder, (name, mut files)) in targets {
        files.sort_by(|left, right| left.planned.file.cmp(&right.planned.file));
        let first = files.first().map_or(0, |arriving| arriving.option);
        let root = Line {
            depth: 0,
            open: Some(true),
            label: format!(
                "{} \u{b7} {}",
                target_label(ctx, name),
                ncrs_ui_kit::format::shown_path(folder, ctx.home)
            ),
            lead: None,
            trail: vec![plus(files.len(), ctx)],
            dim: false,
        };
        list = list.push(row_of(root, first, ctx));
        let mut shown: Vec<PathBuf> = Vec::new();
        for arriving in &files {
            let folders = folders_between(folder, &arriving.planned.file);
            for (depth, inner) in folders.iter().enumerate() {
                if shown.contains(inner) {
                    continue;
                }
                shown.push(inner.clone());
                let inside = files
                    .iter()
                    .filter(|other| other.planned.file.starts_with(inner))
                    .count();
                let line = Line {
                    depth: depth + 1,
                    open: Some(true),
                    label: last_part(inner),
                    lead: None,
                    trail: vec![plus(inside, ctx)],
                    dim: false,
                };
                list = list.push(row_of(line, arriving.option, ctx));
            }
            let there = arriving.planned.already_there;
            let leaf = Line {
                depth: folders.len() + 1,
                open: None,
                label: last_part(&arriving.planned.file),
                lead: Some(if there { SIGN_SAME_CONTENT } else { SIGN_NEW }),
                trail: Vec::new(),
                dim: there,
            };
            list = list.push(row_of(leaf, arriving.option, ctx));
        }
    }
    list
}

fn mail_folder_rows<'a>(
    ask: &'a FilingAsk,
    state: &State,
    ctx: ViewCtx<'a>,
    mut list: Column<'a, Message>,
) -> Column<'a, Message> {
    let mailboxes = state.mailboxes();
    let mut folders: Vec<(usize, &str, &str)> = Vec::new();
    for (at, option) in ask.options.iter().enumerate() {
        let account = option.account();
        if !folders
            .iter()
            .any(|(_, held, folder)| *held == account && *folder == option.folder)
        {
            folders.push((at, account, option.folder.as_str()));
        }
    }
    for (first, account, folder) in folders {
        let mails: Vec<_> = ask
            .options
            .iter()
            .filter(|option| option.account() == account && option.folder == folder)
            .flat_map(|option| option.mails.iter())
            .collect();
        let head = Line {
            depth: 0,
            open: Some(true),
            label: path_text(
                account_label(mailboxes, account),
                folder_label(mailboxes, account, folder),
            ),
            lead: None,
            trail: vec![plus(mails.len(), ctx)],
            dim: false,
        };
        list = list.push(row_of(head, first, ctx));
        for mail in mails {
            let subject = state
                .items()
                .iter()
                .find(|item| item.id == mail.id)
                .map_or_else(|| ask.subject.clone(), |item| item.subject.clone());
            let from = format!(
                "{SIGN_OLD_NAME} {}",
                folder_label(mailboxes, &mail.account, &mail.folder)
            );
            let leaf = Line {
                depth: 1,
                open: None,
                label: subject,
                lead: Some(SIGN_NEW),
                trail: vec![(from, ctx.palette.dim_text)],
                dim: false,
            };
            list = list.push(row_of(leaf, first, ctx));
        }
    }
    list
}

/// The tree: the targets with the folders and files that come into them, then the mail folders.
pub fn goals<'a>(ask: &'a FilingAsk, state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let list = target_rows(ask, ctx, Column::new());
    let rows = mail_folder_rows(ask, state, ctx, list);
    column![
        rows,
        tree_legend(
            &[
                (SIGN_NEW, ctx.lang.text(Msg::MailViewPlanLegendNew)),
                (
                    SIGN_SAME_CONTENT,
                    ctx.lang.text(Msg::MailViewPlanLegendSame)
                ),
                (SIGN_OLD_NAME, ctx.lang.text(Msg::MailViewPlanLegendOldName)),
            ],
            ctx.palette
        )
    ]
    .spacing(spacing::M)
    .into()
}
