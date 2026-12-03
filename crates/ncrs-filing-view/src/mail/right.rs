//! The right half for a mailbox: a tree per target with the attachments that go there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use iced::widget::{column, container, row};
use iced::{alignment, Element, Length};
use ncrs_i18n::Msg;
use ncrs_index::TargetId;
use ncrs_ui_kit::format::shown_path;
use ncrs_ui_kit::hermes_kit::target_chip_tight;
use ncrs_ui_kit::kit::{checkbox, dim_line, one_line, Check};
use ncrs_ui_kit::plan_rows::{marked_row, new_file_row, pane_scroll, plan_side_line, NewFileRow};
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};

use super::message::MailMessage;
use super::state::MailSession;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::scroll::{RIGHT_ROW_ID, RIGHT_SCROLL_ID};
use crate::state::State;
use crate::texts::count;

/// The steps of the tree a level is set in by.
const LEVEL: usize = 2;

/// How many of the names that lie in a target folder already are listed, then the count of the rest.
const MAIL_EXISTING_SHOWN: usize = 8;

/// What goes into one folder of a target: the new name, the name it had, and the mail.
type Arrivals = Vec<(String, Option<String>, ncrs_index::DocumentId)>;

fn arrivals(session: &MailSession, target: &TargetId) -> BTreeMap<PathBuf, Arrivals> {
    let mut folders: BTreeMap<PathBuf, Arrivals> = BTreeMap::new();
    for row in session.listed_rows() {
        for attachment in &row.attachments {
            for (id, relative) in session.places_of(row, attachment) {
                if id != *target {
                    continue;
                }
                let name = relative
                    .file_name()
                    .map(|part| part.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let old = (name != attachment.file_name).then(|| attachment.file_name.clone());
                let folder = relative.parent().map(PathBuf::from).unwrap_or_default();
                folders
                    .entry(folder)
                    .or_default()
                    .push((name, old, row.mail));
            }
        }
    }
    folders
}

/// The green `+3` at the end of a heading: how many files come new.
fn new_trail(news: usize, ctx: ViewCtx<'_>) -> Vec<(String, iced::Color)> {
    if news == 0 {
        return Vec::new();
    }
    vec![(format!("+{news}"), ctx.palette.success)]
}

fn header<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let mut chips = row![dim_line(
        ctx.lang.text(Msg::SortingPlanTargets).to_owned(),
        ctx.palette
    )];
    for (index, target) in session.source_targets() {
        let label = format!(
            "{} {}",
            session.target_number(&target.id, ctx.lang),
            target.name
        );
        chips = chips.push(target_chip_tight(index, &label, ctx.palette));
    }
    // The chips keep their room; the words of the checkbox give way at the edge.
    let only_new = row![
        checkbox(
            if session.only_new {
                Check::On
            } else {
                Check::Off
            },
            Some(Message::Mail(MailMessage::ToggleOnlyNew)),
            ctx.palette,
        ),
        one_line(
            ctx.lang.text(Msg::FilingViewOnlyNew).to_owned(),
            ctx.palette,
        ),
    ]
    .spacing(spacing::XS)
    .align_y(alignment::Vertical::Center);
    let bar = row![
        chips
            .spacing(spacing::XS / 2.0)
            .align_y(alignment::Vertical::Center),
        container(only_new).width(Length::Fill).clip(true),
    ]
    .spacing(spacing::XS)
    .align_y(alignment::Vertical::Center);
    plan_side_line(bar.into())
}

/// The folders of a target that are listed: the ones that get something, the root, and with
/// the checkbox off every folder of the target.
fn folders_listed(
    session: &MailSession,
    target: &TargetId,
    new: &BTreeMap<PathBuf, Arrivals>,
) -> BTreeSet<PathBuf> {
    let others = session
        .target_folders
        .iter()
        .filter(|(id, _)| !session.only_new && id == target)
        .map(|(_, folder)| folder.clone());
    new.keys()
        .cloned()
        .chain(others)
        .chain([PathBuf::new()])
        .collect()
}

fn there_rows<'a>(
    session: &MailSession,
    target: &TargetId,
    folder: &Path,
    depth: usize,
    ctx: ViewCtx<'_>,
) -> Vec<Element<'a, Message>> {
    let names = session
        .existing
        .get(&(target.clone(), folder.to_path_buf()))
        .map_or(&[][..], Vec::as_slice);
    let dim_row = |label: String| {
        tree_row(
            TreeRow {
                depth,
                open: None,
                label,
                chosen: false,
                dim: true,
                lead: None,
                trail: Vec::new(),
                on_press: Message::Mail(MailMessage::Noop),
            },
            ctx.palette,
        )
    };
    let mut rows: Vec<Element<'a, Message>> = names
        .iter()
        .take(MAIL_EXISTING_SHOWN)
        .map(|name| dim_row(name.clone()))
        .collect();
    if names.len() > MAIL_EXISTING_SHOWN {
        rows.push(dim_row(count(
            ctx.lang,
            Msg::FilingViewMoreThere,
            names.len() - MAIL_EXISTING_SHOWN,
        )));
    }
    rows
}

pub fn right<'a>(state: &State, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let Some(session) = state.mail.as_ref() else {
        return column![].into();
    };
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (_, target) in session.source_targets() {
        let new = arrivals(session, &target.id);
        let news: usize = new.values().map(Vec::len).sum();
        let open = (news > 0) != session.flipped_targets.contains(&target.id);
        rows.push(tree_row(
            TreeRow {
                depth: 0,
                open: Some(open),
                label: format!(
                    "{} {} \u{b7} {}",
                    session.target_number(&target.id, ctx.lang),
                    target.name,
                    shown_path(&target.path, ctx.home)
                ),
                chosen: false,
                dim: false,
                lead: None,
                trail: new_trail(news, ctx),
                on_press: Message::Mail(MailMessage::ToggleTarget(target.id.clone())),
            },
            ctx.palette,
        ));
        if !open {
            continue;
        }
        let listed = folders_listed(session, &target.id, &new);
        let mut unplaced = new;
        for folder in listed {
            let files = unplaced.remove(&folder).unwrap_or_default();
            let in_folder = !folder.as_os_str().is_empty();
            let file_depth = if in_folder { 2 * LEVEL } else { LEVEL };
            if in_folder {
                rows.push(tree_row(
                    TreeRow {
                        depth: LEVEL,
                        open: Some(true),
                        label: folder.display().to_string(),
                        chosen: false,
                        dim: false,
                        lead: None,
                        trail: new_trail(files.len(), ctx),
                        on_press: Message::Mail(MailMessage::Noop),
                    },
                    ctx.palette,
                ));
            }
            for (new_name, old_name, mail) in files {
                let chosen = session.selected == Some(mail);
                let line = new_file_row(
                    NewFileRow {
                        depth: file_depth,
                        new_name,
                        old_name,
                        chosen,
                        on_press: Message::Mail(MailMessage::Select(mail)),
                        on_double_press: Message::Mail(MailMessage::Select(mail)),
                    },
                    ctx.palette,
                );
                rows.push(if chosen {
                    marked_row(line, RIGHT_ROW_ID)
                } else {
                    line
                });
            }
            rows.extend(there_rows(session, &target.id, &folder, file_depth, ctx));
        }
    }
    column![header(session, ctx), pane_scroll(RIGHT_SCROLL_ID, rows)].into()
}
