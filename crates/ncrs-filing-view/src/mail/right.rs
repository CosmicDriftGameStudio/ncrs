//! The right half for a mailbox: a tree per target with the attachments that go there.

use std::collections::BTreeMap;
use std::path::PathBuf;

use iced::widget::{column, row};
use iced::Element;
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::shown_path;
use ncrs_ui_kit::hermes_kit::target_chip;
use ncrs_ui_kit::kit::dim_line;
use ncrs_ui_kit::plan_rows::{marked_row, new_file_row, pane_scroll, plan_side_line, NewFileRow};
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};

use super::message::MailMessage;
use super::state::MailSession;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::scroll::{RIGHT_ROW_ID, RIGHT_SCROLL_ID};
use crate::state::State;

/// What goes into one folder of a target: the new name, the name it had, and the mail.
type Arrivals = Vec<(String, Option<String>, ncrs_index::DocumentId)>;

fn arrivals(session: &MailSession, target: &ncrs_index::TargetId) -> BTreeMap<PathBuf, Arrivals> {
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

fn header<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let mut line = row![dim_line(
        ctx.lang.text(Msg::SortingPlanTargets).to_owned(),
        ctx.palette
    )];
    for (index, target) in session.source_targets() {
        let label = format!("{} {}", session.target_number(&target.id), target.name);
        line = line.push(target_chip(index, &label, ctx.palette));
    }
    plan_side_line(line.spacing(spacing::XS).into())
}

pub fn right<'a>(state: &State, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let Some(session) = state.mail.as_ref() else {
        return column![].into();
    };
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (_, target) in session.source_targets() {
        rows.push(tree_row(
            TreeRow {
                depth: 0,
                open: Some(true),
                label: format!(
                    "{} {} \u{b7} {}",
                    session.target_number(&target.id),
                    target.name,
                    shown_path(&target.path, ctx.home)
                ),
                chosen: false,
                dim: false,
                lead: None,
                trail: Vec::new(),
                on_press: Message::Mail(MailMessage::Noop),
            },
            ctx.palette,
        ));
        for (folder, files) in arrivals(session, &target.id) {
            let depth = if folder.as_os_str().is_empty() { 1 } else { 2 };
            if depth == 2 {
                rows.push(tree_row(
                    TreeRow {
                        depth: 2,
                        open: Some(true),
                        label: folder.display().to_string(),
                        chosen: false,
                        dim: false,
                        lead: None,
                        trail: Vec::new(),
                        on_press: Message::Mail(MailMessage::Noop),
                    },
                    ctx.palette,
                ));
            }
            for (new_name, old_name, mail) in files {
                let chosen = session.selected == Some(mail);
                let line = new_file_row(
                    NewFileRow {
                        depth: depth + 2,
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
        }
    }
    column![header(session, ctx), pane_scroll(RIGHT_SCROLL_ID, rows)].into()
}
