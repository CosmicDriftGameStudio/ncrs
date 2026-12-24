//! The right half for a mailbox: a tree per target with the attachments that go there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use iced::widget::{column, container, row};
use iced::{alignment, Element, Length};
use ncrs_filing::sorting::{AttachmentRow, MailPlanRow, NameAnswer, RowState};
use ncrs_i18n::Msg;
use ncrs_index::{DocumentId, TargetId};
use ncrs_ui_kit::format::shown_path;
use ncrs_ui_kit::hermes_kit::target_chip_tight;
use ncrs_ui_kit::kit::{checkbox, dim_line, one_line, Check};
use ncrs_ui_kit::plan_rows::{marked_row, new_file_row, pane_scroll, plan_side_line, NewFileRow};
use ncrs_ui_kit::theme::spacing;
use ncrs_ui_kit::tree_list::{
    tree_legend, tree_row, TreeRow, SIGN_DONE, SIGN_NEW, SIGN_OF_THE_MAIL, SIGN_OLD_NAME,
    SIGN_SAME_CONTENT, SIGN_WAITING,
};

use super::message::MailMessage;
use super::row_words::target_label;
use super::state::{candidates, kind_of, Change, Kind, MailSession};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::run::file_name;
use crate::scroll::{RIGHT_ROW_ID, RIGHT_SCROLL_ID};
use crate::state::State;
use crate::texts::{count, open_color, say};

/// The steps of the tree a level is set in by.
const LEVEL: usize = 2;

/// How many of the names that lie in a target folder already are listed, then the count of the rest.
const MAIL_EXISTING_SHOWN: usize = 8;

/// A file that goes into a folder of a target, or is held back there by a name that is taken.
struct Arrival {
    folder: PathBuf,
    name: String,
    /// The name it had in the mail.
    old: Option<String>,
    mail: DocumentId,
    /// The name is taken by a file with other content and nobody has answered; this is the name
    /// the file would get with a suffix.
    asks: Option<String>,
    /// The run filed it just now.
    done: bool,
}

impl Arrival {
    /// `free` is the name the user took instead of the one the plan gives.
    fn new(mail: DocumentId, attachment: &AttachmentRow, to: &Path, free: Option<String>) -> Self {
        let name = free.unwrap_or_else(|| file_name(to));
        Self {
            folder: to.parent().map(PathBuf::from).unwrap_or_default(),
            old: (name != attachment.file_name).then(|| attachment.file_name.clone()),
            name,
            mail,
            asks: None,
            done: false,
        }
    }
}

/// What goes into one folder of a target.
type Arrivals = Vec<Arrival>;

fn arrivals(session: &MailSession, target: &TargetId) -> BTreeMap<PathBuf, Arrivals> {
    let mut found = Arrivals::new();
    for row in session.listed_rows() {
        for attachment in &row.attachments {
            let mut places = session.places_of(row, attachment);
            let asks = session.asks(row)
                && match &attachment.state {
                    RowState::NameTaken { place, .. } => {
                        places.push((place.target.clone(), place.relative.clone()));
                        true
                    }
                    _ => false,
                };
            let suffixed = matches!(
                (session.changes.get(&row.mail), &attachment.state),
                (
                    Some(Change::OnTaken(NameAnswer::Suffix)),
                    RowState::NameTaken { .. }
                )
            );
            for (id, relative) in places {
                if id != *target {
                    continue;
                }
                let free = session.free_name(row);
                let taken = free.clone().filter(|_| suffixed);
                found.push(Arrival {
                    asks: asks.then(|| free.unwrap_or_default()),
                    ..Arrival::new(row.mail, attachment, &relative, taken)
                });
            }
        }
    }
    for filed in session.filed_mails() {
        for attachment in &filed.row.attachments {
            let (place, free) = match (&attachment.state, filed.answer) {
                (RowState::Place(place), _) => (place, None),
                (RowState::NameTaken { place, .. }, Some(NameAnswer::Suffix)) => {
                    (place, filed.suffixed.clone())
                }
                (RowState::NameTaken { place, .. }, Some(NameAnswer::Replace)) => (place, None),
                _ => continue,
            };
            if place.target == *target {
                found.push(Arrival {
                    done: true,
                    ..Arrival::new(filed.row.mail, attachment, &place.relative, free)
                });
            }
        }
    }
    let mut folders: BTreeMap<PathBuf, Arrivals> = BTreeMap::new();
    for arrival in found {
        let folder = folders.entry(arrival.folder.clone()).or_default();
        folder.push(arrival);
    }
    folders
}

/// How many mails wait for the user to pick this target among several.
fn waiting_to_pick(session: &MailSession, target: &TargetId) -> usize {
    let fits = |row: &&MailPlanRow| {
        kind_of(row) == Kind::Several
            && candidates(row)
                .flatten()
                .any(|place| place.target == *target)
    };
    session.listed_rows().into_iter().filter(fits).count()
}

/// The green `+3` at the end of a heading: how many files come new.
fn new_trail(news: usize, ctx: ViewCtx<'_>) -> Vec<(String, iced::Color)> {
    if news == 0 {
        return Vec::new();
    }
    vec![(format!("+{news}"), ctx.palette.success)]
}

/// The `1 waiting` at the end of a heading: how many files wait for the answer to their name.
fn waiting_trail(waits: usize, ctx: ViewCtx<'_>) -> Vec<(String, iced::Color)> {
    if waits == 0 {
        return Vec::new();
    }
    vec![(
        count(ctx.lang, Msg::FilingViewMailTreeWaits, waits),
        open_color(ctx.palette),
    )]
}

fn header<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let mut chips = row![dim_line(
        ctx.lang.text(Msg::SortingPlanTargets).to_owned(),
        ctx.palette
    )];
    for (index, target) in session.source_targets() {
        let label = target_label(session, &target.id, ctx.lang);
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
    let signs: &[(&str, Msg)] = if session.outcome.is_some() {
        &[
            (SIGN_DONE, Msg::FilingViewMailLegendDone),
            (SIGN_OLD_NAME, Msg::MailViewPlanLegendOldName),
        ]
    } else {
        &[
            (SIGN_NEW, Msg::MailViewPlanLegendNew),
            (SIGN_SAME_CONTENT, Msg::MailViewPlanLegendSame),
            (SIGN_OLD_NAME, Msg::MailViewPlanLegendOldName),
            (SIGN_WAITING, Msg::FilingViewMailLegendWaiting),
            (SIGN_OF_THE_MAIL, Msg::FilingViewMailLegendBar),
        ]
    };
    let entries: Vec<(&str, &str)> = signs
        .iter()
        .map(|(sign, words)| (*sign, ctx.lang.text(*words)))
        .collect();
    column![
        plan_side_line(bar.into()),
        plan_side_line(tree_legend(&entries, ctx.palette)),
    ]
    .into()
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

/// A file that waits for the answer to its taken name, and for the mail at the bar the name it
/// would get with a suffix.
fn taken_rows<'a>(
    name: String,
    suffixed: String,
    at_the_bar: bool,
    depth: usize,
    select: Message,
    ctx: ViewCtx<'_>,
) -> Vec<Element<'a, Message>> {
    let said = ctx.lang.text(Msg::FilingViewMailTreeTaken);
    let trail = if at_the_bar {
        format!("{SIGN_OF_THE_MAIL} {said}")
    } else {
        said.to_owned()
    };
    let line = tree_row(
        TreeRow {
            depth,
            open: None,
            label: name,
            chosen: false,
            dim: false,
            lead: Some((SIGN_WAITING.to_owned(), open_color(ctx.palette))),
            trail: vec![(trail, ctx.palette.dim_text)],
            on_press: select.clone(),
        },
        ctx.palette,
    );
    let mut rows = vec![line];
    if at_the_bar && !suffixed.is_empty() {
        rows.push(tree_row(
            TreeRow {
                depth,
                open: None,
                label: say(
                    ctx.lang,
                    Msg::FilingViewMailTreeSuffix,
                    &[("name", &suffixed)],
                ),
                chosen: false,
                dim: true,
                lead: None,
                trail: Vec::new(),
                on_press: select,
            },
            ctx.palette,
        ));
    }
    rows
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
    let selected = session.selected();
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    let mut targets: Vec<_> = session
        .source_targets()
        .map(|(_, target)| (arrivals(session, &target.id), target))
        .collect();
    // The targets that wait for an answer stand on top.
    targets.sort_by_key(|(new, _)| {
        std::cmp::Reverse(
            new.values()
                .flatten()
                .filter(|file| file.asks.is_some())
                .count(),
        )
    });
    for (new, target) in targets {
        let waits = new
            .values()
            .flatten()
            .filter(|file| file.asks.is_some())
            .count();
        let news: usize = new.values().map(Vec::len).sum::<usize>() - waits;
        let open = (news + waits > 0) != session.flipped_targets.contains(&target.id);
        let waiting_shown = waits + waiting_to_pick(session, &target.id);
        rows.push(tree_row(
            TreeRow {
                depth: 0,
                open: Some(open),
                label: format!(
                    "{} \u{b7} {}",
                    target_label(session, &target.id, ctx.lang),
                    shown_path(&target.path, ctx.home)
                ),
                chosen: false,
                dim: false,
                lead: None,
                trail: waiting_trail(waiting_shown, ctx)
                    .into_iter()
                    .chain(new_trail(news, ctx))
                    .collect(),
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
                        trail: new_trail(
                            files.iter().filter(|file| file.asks.is_none()).count(),
                            ctx,
                        ),
                        on_press: Message::Mail(MailMessage::Noop),
                    },
                    ctx.palette,
                ));
            }
            for arrival in files {
                let at_the_bar = selected == Some(arrival.mail);
                let select = Message::Mail(MailMessage::Select(arrival.mail));
                let line = match arrival.asks {
                    Some(suffixed) => {
                        let lines =
                            taken_rows(arrival.name, suffixed, at_the_bar, file_depth, select, ctx);
                        for (at, line) in lines.into_iter().enumerate() {
                            rows.push(if at == 0 && at_the_bar {
                                marked_row(line, RIGHT_ROW_ID)
                            } else {
                                line
                            });
                        }
                        continue;
                    }
                    None => new_file_row(
                        NewFileRow {
                            depth: file_depth,
                            new_name: arrival.name,
                            old_name: arrival.old,
                            chosen: false,
                            of_the_mail: at_the_bar,
                            filed_now: arrival.done,
                            on_press: select.clone(),
                            on_double_press: select,
                        },
                        ctx.palette,
                    ),
                };
                rows.push(if at_the_bar {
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
