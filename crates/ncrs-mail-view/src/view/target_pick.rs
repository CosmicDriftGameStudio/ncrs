//! "Ziel wählen…": the targets of the filing as a tree, the check that moves the mail afterwards
//! and the folders it can go to.

use iced::widget::{column, row, Column};
use iced::Element;
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::shown_path;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, checkbox, Check, Tone};
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::tree_list::{tree_row, TreeRow};

use crate::ctx::{FilingTarget, ViewCtx};
use crate::message::{Message, TargetPickMessage};
use crate::texts::fill;
use crate::update::TargetPick;

/// A line of the tree: a folder on the way to a target, or a target itself.
#[derive(Debug, PartialEq, Eq)]
struct Node {
    depth: usize,
    label: String,
    /// The place of the target in `TargetPick::targets`; `None` for a folder on the way.
    target: Option<usize>,
}

/// The pieces of a shown path, `~/Documents` kept together as the first one.
fn pieces(shown: &str) -> Vec<String> {
    let mut parts: Vec<String> = shown
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if shown.starts_with('/') {
        if let Some(first) = parts.first_mut() {
            first.insert(0, '/');
        }
    } else if parts.first().is_some_and(|first| first == "~") && parts.len() > 1 {
        let second = parts.remove(1);
        if let Some(first) = parts.first_mut() {
            first.push('/');
            first.push_str(&second);
        }
    }
    parts
}

/// The targets by path, with the folders above them that no target stands for.
fn nodes(targets: &[FilingTarget], home: &std::path::Path) -> Vec<Node> {
    let mut shown_before: Vec<String> = Vec::new();
    let mut nodes = Vec::new();
    for (index, target) in targets.iter().enumerate() {
        let parts = pieces(&shown_path(&target.path, home));
        let last = parts.len().saturating_sub(1);
        for (depth, part) in parts.iter().enumerate() {
            let is_target = depth == last;
            if !is_target && shown_before.get(depth) == Some(part) {
                continue;
            }
            shown_before.truncate(depth);
            shown_before.push(part.clone());
            nodes.push(Node {
                depth,
                label: part.clone(),
                target: is_target.then_some(index),
            });
        }
    }
    nodes
}

fn tree<'a>(pick: &'a TargetPick, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let mut list = Column::new();
    for node in nodes(&pick.targets, ctx.home) {
        let (chosen, trail, on_press) = match node.target {
            Some(index) => (
                index == pick.cursor && pick.subfolder.is_none(),
                pick.targets
                    .get(index)
                    .filter(|target| target.name != node.label)
                    .map(|target| vec![(target.name.clone(), ctx.palette.dim_text)])
                    .unwrap_or_default(),
                Message::TargetPick(TargetPickMessage::Cursor(index)),
            ),
            None => (false, Vec::new(), Message::Noop),
        };
        let node_target = node.target;
        list = list.push(tree_row(
            TreeRow {
                depth: node.depth,
                open: Some(
                    node.target
                        .is_none_or(|index| !pick.below_target(index).is_empty()),
                ),
                label: node.label,
                chosen,
                dim: false,
                lead: None,
                trail,
                on_press,
            },
            ctx.palette,
        ));
        if let Some(index) = node_target {
            for (place, folder) in pick.below_target(index).iter().enumerate() {
                list = list.push(subfolder_row(pick, (index, place), folder, node.depth, ctx));
            }
        }
    }
    list.into()
}

fn subfolder_row<'a>(
    pick: &TargetPick,
    (target, place): (usize, usize),
    folder: &std::path::Path,
    target_depth: usize,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let label = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    tree_row(
        TreeRow {
            depth: target_depth + folder.components().count(),
            open: None,
            label,
            chosen: target == pick.cursor && pick.subfolder.as_deref() == Some(folder),
            dim: false,
            lead: None,
            trail: Vec::new(),
            on_press: Message::TargetPick(TargetPickMessage::Subfolder {
                target,
                folder: place,
            }),
        },
        ctx.palette,
    )
}

fn folders<'a>(pick: &'a TargetPick, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let mut list = Column::new();
    for (index, (_, label)) in pick.folders.iter().enumerate() {
        list = list.push(tree_row(
            TreeRow {
                depth: 0,
                open: None,
                label: label.clone(),
                chosen: false,
                dim: !pick.move_after,
                lead: (pick.move_after && index == pick.folder_cursor)
                    .then(|| ("\u{2713}".to_owned(), ctx.palette.text)),
                trail: Vec::new(),
                on_press: Message::TargetPick(TargetPickMessage::Folder(index)),
            },
            ctx.palette,
        ));
    }
    list.into()
}

pub fn dialog<'a>(pick: &'a TargetPick, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let folder = pick
        .current()
        .map(|target| {
            let place = match &pick.subfolder {
                Some(below) => target.path.join(below),
                None => target.path.clone(),
            };
            shown_path(&place, ctx.home)
        })
        .unwrap_or_default();
    let intro = match &pick.file_name {
        Some(file) => fill(
            ctx.lang,
            Msg::MailViewTargetIntroFile,
            &[("{file}", file), ("{folder}", &folder)],
        ),
        None => fill(ctx.lang, Msg::MailViewTargetIntro, &[("{folder}", &folder)]),
    };
    let mut body = column![kit::dim(intro, palette)].spacing(spacing::M);
    body = body.push(tree(pick, ctx));
    if !pick.folders.is_empty() {
        let check = row![
            checkbox(
                if pick.move_after {
                    Check::On
                } else {
                    Check::Off
                },
                Some(Message::TargetPick(TargetPickMessage::ToggleMove)),
                palette,
            ),
            kit::paragraph(ctx.lang.text(Msg::MailViewTargetMoveAfter), palette),
        ]
        .spacing(spacing::XS)
        .align_y(iced::alignment::Vertical::Center);
        body = body.push(check).push(folders(pick, ctx));
    }
    Frame::new(
        ctx.lang.text(Msg::MailViewTargetTitle),
        body,
        DialogSize::Large,
        ctx.window,
        ctx.lang,
        palette,
    )
    .subtitle(pick.subject.clone())
    .buttons(vec![
        kit::button(
            ctx.lang.text(Msg::MailViewTargetLeave),
            Some(Message::CloseMenu),
            Tone::Secondary,
            palette,
        ),
        kit::enter_button(
            ctx.lang.text(if pick.move_after {
                Msg::MailViewTargetFileAndMove
            } else {
                Msg::MailViewTargetFile
            }),
            Some(Message::MenuEnter),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(Message::CloseMenu)
    .hints(KeyHints {
        enter: true,
        tab: false,
    })
    .into_element()
}
