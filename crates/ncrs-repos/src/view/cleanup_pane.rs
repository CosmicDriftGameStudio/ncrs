//! The pane at the right of the list that cleans up merged branches and
//! worktrees: what was found per repository, what stays, and the button that
//! deletes what is ticked.

use std::path::Path;

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_git::{CleanupResult, KeepReason};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::check_rows::{
    check_group_head, check_row, close_cross, worktree_detail, CheckGroupHead, CheckRow, RowOutcome,
};
use ncrs_ui_kit::format::time;
use ncrs_ui_kit::git_state::RunOutcome;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{list_row, scrolling_list};
use ncrs_ui_kit::page_text::{page_heading, page_line};
use ncrs_ui_kit::repo_row::result_strip;
use ncrs_ui_kit::section_head::{section_head, SectionHead};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use crate::cleanup::{Cleanup, CleanupMessage, Item, Line, Offer, OfferReason, Phase, RepoState};
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::rows::name_of;
use crate::shortcuts::Shortcut;

fn keep_text(why: KeepReason, lang: Language) -> String {
    let fixed = |msg: Msg| lang.text(msg).to_owned();
    match why {
        KeepReason::DefaultBranch => fixed(Msg::GitCleanupKeepDefault),
        KeepReason::CurrentBranch => fixed(Msg::GitCleanupKeepCurrent),
        KeepReason::Empty => fixed(Msg::GitCleanupKeepEmpty),
        KeepReason::Unpushed { commits: 1 } => fixed(Msg::GitCleanupKeepUnpushedOne),
        KeepReason::Unpushed { commits } => fill_template(
            lang.text(Msg::GitCleanupKeepUnpushedMany),
            &[("{count}", &commits.to_string())],
        ),
        KeepReason::NotMerged => fixed(Msg::GitCleanupKeepNotMerged),
        KeepReason::AfterLastPush => fixed(Msg::GitCleanupKeepAfterLastPush),
        KeepReason::WorktreeChanges { count } => fill_template(
            lang.text(Msg::GitCleanupKeepWorktreeChanges),
            &[("{count}", &count.to_string())],
        ),
        KeepReason::MainWorktree => fixed(Msg::GitCleanupKeepMainWorktree),
        KeepReason::CurrentWorktree => fixed(Msg::GitCleanupKeepCurrentWorktree),
        KeepReason::Detached => fixed(Msg::GitCleanupKeepDetached),
        KeepReason::Locked => fixed(Msg::GitCleanupKeepLocked),
        KeepReason::InKeptWorktree => fixed(Msg::GitCleanupKeepInKeptWorktree),
    }
}

fn offer_text(cleanup: &Cleanup, item: &Item, lang: Language) -> String {
    match item.reason {
        OfferReason::InDefault => {
            let main = cleanup
                .scan(&item.pick.repo)
                .and_then(|scan| scan.default_branch.as_deref())
                .unwrap_or("main");
            fill_template(lang.text(Msg::GitCleanupReasonInMain), &[("{main}", main)])
        }
        OfferReason::Gone => lang.text(Msg::GitCleanupReasonGone).to_owned(),
        OfferReason::WorktreeOnly => lang.text(Msg::GitCleanupReasonWorktree).to_owned(),
    }
}

fn dim<'a>(content: String, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    text(content)
        .size(font_size::SMALL)
        .color(ctx.palette.dim_text)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

fn problem<'a>(content: String, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    text(content)
        .size(font_size::SMALL)
        .color(ctx.palette.error)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

fn outcome(cleanup: &Cleanup, item: &Item, ctx: ViewCtx<'_>) -> Option<RowOutcome> {
    let failed = |says: Msg, reason: String| {
        RowOutcome::Failed(fill_template(ctx.lang.text(says), &[("{reason}", &reason)]))
    };
    Some(match cleanup.result_of(item)? {
        CleanupResult::Deleted => {
            RowOutcome::Done(ctx.lang.text(Msg::ReposCleanupRowDeleted).to_owned())
        }
        CleanupResult::Failed(reason) => failed(Msg::GitCleanupRowFailed, reason),
        CleanupResult::LeftOnRemote(reason) => failed(Msg::GitCleanupRowLeftOnServer, reason),
    })
}

fn item_row<'a>(
    cleanup: &Cleanup,
    item: Item,
    cursor: Option<&Line>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let line = Line::Item(item.pick.clone());
    let has_cursor = cursor == Some(&line);
    let ready = cleanup.phase == Phase::Ready;
    let built = check_row(
        CheckRow {
            check: if cleanup.is_ticked(&item) {
                Check::On
            } else {
                Check::Off
            },
            name: item.name.clone(),
            detail: item
                .folder
                .as_ref()
                .map(|folder| worktree_detail(folder, &item.ignored_files, ctx.lang)),
            reason: match (&item.remote, cleanup.delete_remote) {
                (Some(remote), true) => {
                    format!("{} + {remote}", offer_text(cleanup, &item, ctx.lang))
                }
                _ => offer_text(cleanup, &item, ctx.lang),
            },
            worktree: matches!(item.pick.offer, Offer::Worktree(_)),
            kept: false,
            cursor: has_cursor,
            on_toggle: ready.then_some(Message::Pane(PageMessage::Ticked(line))),
            outcome: outcome(cleanup, &item, ctx),
        },
        ctx.palette,
    );
    list_row(built, has_cursor)
}

fn group<'a>(
    cleanup: &Cleanup,
    repo: &Path,
    cursor: Option<&Line>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let items = cleanup.items(repo);
    let open = cleanup.is_open(repo);
    let line = Line::Group(repo.to_path_buf());
    let has_cursor = cursor == Some(&line);
    let subtitle = if open {
        repo.display().to_string()
    } else {
        let worktrees = items
            .iter()
            .filter(|item| matches!(item.pick.offer, Offer::Worktree(_)))
            .count();
        fill_template(
            ctx.lang.text(Msg::ReposCleanupGroupSub),
            &[
                ("{branches}", &(items.len() - worktrees).to_string()),
                ("{worktrees}", &worktrees.to_string()),
            ],
        )
    };
    let head = check_group_head(
        CheckGroupHead {
            title: name_of(repo),
            subtitle,
            count: items.len(),
            open,
            check: cleanup.group_check(repo),
            cursor: has_cursor,
            on_toggle_open: Message::Pane(PageMessage::Folded(line.clone())),
            on_toggle_check: Message::Pane(PageMessage::Ticked(line)),
        },
        ctx.palette,
    );
    let mut body = column![list_row(head, has_cursor)];
    if open {
        for item in items {
            body = body.push(item_row(cleanup, item, cursor, ctx));
        }
        let stays = cleanup.scan(repo).map_or(&[][..], |scan| &*scan.list.kept);
        for kept in stays.iter().filter(|kept| kept.is_worktree) {
            let name = Path::new(&kept.name).file_name().map_or_else(
                || kept.name.clone(),
                |last| last.to_string_lossy().into_owned(),
            );
            body = body.push(check_row(
                CheckRow {
                    check: Check::Off,
                    name,
                    detail: None,
                    reason: keep_text(kept.why, ctx.lang),
                    worktree: true,
                    kept: true,
                    cursor: false,
                    on_toggle: None,
                    outcome: None,
                },
                ctx.palette,
            ));
        }
    }
    body.into()
}

fn keep_section<'a>(cleanup: &Cleanup, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    let kept: Vec<(&Path, &ncrs_git::Kept)> = cleanup
        .order
        .iter()
        .filter_map(|repo| {
            cleanup
                .scan(repo)
                .map(|scan| (repo.as_path(), &scan.list.kept))
        })
        .flat_map(|(repo, kept)| kept.iter().map(move |one| (repo, one)))
        .collect();
    if kept.is_empty() {
        return None;
    }
    let mut section = column![section_head(
        SectionHead {
            title: ctx.lang.text(Msg::ReposCleanupKeepTitle),
            count: kept.len(),
            open: cleanup.keep_open,
            has_focus: false,
            on_toggle: Message::Ui(Ui::Cleanup(CleanupMessage::ToggleKeep)),
        },
        ctx.palette,
    )];
    if cleanup.keep_open {
        let example = kept
            .iter()
            .find(|(_, one)| matches!(one.why, KeepReason::Unpushed { .. }))
            .map_or_else(String::new, |(repo, one)| {
                let sample = format!(
                    "{}/{}: {}",
                    name_of(repo),
                    one.name,
                    keep_text(one.why, ctx.lang)
                );
                fill_template(
                    ctx.lang.text(Msg::ReposCleanupKeepExample),
                    &[("{example}", &sample)],
                )
            });
        section = section.push(
            container(dim(
                fill_template(
                    ctx.lang.text(Msg::ReposCleanupKeepExplain),
                    &[("{example}", &example)],
                ),
                ctx,
            ))
            .padding(Padding::from([spacing::M, spacing::XL])),
        );
    }
    Some(section.into())
}

/// What the deleting did, as the bar the other results use: "infra: 2 deleted, 1 failed".
fn deleted_banner<'a>(cleanup: &Cleanup, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let lang = ctx.lang;
    let heading = match cleanup.order.as_slice() {
        [only] => format!("{}:", name_of(only)),
        repos => fill_template(
            lang.text(Msg::GitBannerReposOther),
            &[("{count}", &repos.len().to_string())],
        ),
    };
    let counts = cleanup.result_counts();
    let counted = |says: Msg, count: usize| {
        fill_template(lang.text(says), &[("{count}", &count.to_string())])
    };
    let mut results = vec![(
        RunOutcome::Updated,
        counted(Msg::ReposCleanupDeleted, counts.deleted),
    )];
    if counts.left_on_remote > 0 {
        results.push((
            RunOutcome::Failed,
            counted(Msg::GitCleanupLeftOnServer, counts.left_on_remote),
        ));
    }
    if counts.failed > 0 {
        results.push((
            RunOutcome::Failed,
            format!("{} {}", counts.failed, RunOutcome::Failed.label(lang)),
        ));
    }
    result_strip(heading, results, ctx.palette)
}

fn summary_line<'a>(cleanup: &Cleanup, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let lang = ctx.lang;
    if cleanup.phase == Phase::Done && cleanup.undone.is_none() {
        return deleted_banner(cleanup, ctx);
    }
    let text_line = match cleanup.phase {
        Phase::Reading => fill_template(
            lang.text(Msg::ReposCleanupReading),
            &[
                ("{done}", &cleanup.read_count().to_string()),
                ("{total}", &cleanup.order.len().to_string()),
            ],
        ),
        Phase::Ready | Phase::Deleting => {
            let (branches, worktrees, repos) = cleanup.offered();
            fill_template(
                lang.text(Msg::ReposCleanupSummary),
                &[
                    ("{branches}", &branches.to_string()),
                    ("{worktrees}", &worktrees.to_string()),
                    ("{repos}", &repos.to_string()),
                ],
            )
        }
        Phase::Done => fill_template(
            lang.text(Msg::ReposCleanupUndone),
            &[(
                "{count}",
                &cleanup
                    .undone
                    .as_ref()
                    .map_or(0, |undone| undone.branches)
                    .to_string(),
            )],
        ),
    };
    let fetched = cleanup.fetched_at.map(|at| {
        fill_template(
            lang.text(Msg::ReposCleanupFetchedAt),
            &[("{time}", &time(Some(at)))],
        )
    });
    let mut line = row![page_line(text_line, font_size::BODY, ctx.palette.text)]
        .align_y(alignment::Vertical::Center);
    line = line.push(Space::new().width(Length::Fill));
    if let Some(at) = fetched {
        line = line.push(page_line(at, font_size::SMALL, ctx.palette.dim_text));
    }
    line.into()
}

fn warnings<'a>(cleanup: &Cleanup, ctx: ViewCtx<'a>) -> Vec<Element<'a, Message>> {
    let mut lines = Vec::new();
    for repo in &cleanup.order {
        let name = name_of(repo);
        match cleanup.repos.get(repo) {
            Some(RepoState::Failed(reason)) => lines.push(problem(
                fill_template(
                    ctx.lang.text(Msg::ReposCleanupReadFailed),
                    &[("{repo}", &name), ("{reason}", reason)],
                ),
                ctx,
            )),
            Some(RepoState::Scanned(scan)) => {
                if let Some(reason) = &scan.fetch_error {
                    lines.push(problem(
                        fill_template(
                            ctx.lang.text(Msg::ReposCleanupFetchFailed),
                            &[("{repo}", &name), ("{reason}", reason)],
                        ),
                        ctx,
                    ));
                }
            }
            Some(RepoState::Running) if cleanup.phase == Phase::Reading => lines.push(page_line(
                fill_template(
                    ctx.lang.text(Msg::ReposCleanupWaitingFor),
                    &[("{repo}", &name)],
                ),
                font_size::SMALL,
                ctx.palette.dim_text,
            )),
            _ => {}
        }
    }
    if let Some(undone) = &cleanup.undone {
        for (repo, reason) in &undone.failures {
            lines.push(problem(
                fill_template(
                    ctx.lang.text(Msg::ReposCleanupUndoFailed),
                    &[("{repo}", &name_of(repo)), ("{reason}", reason)],
                ),
                ctx,
            ));
        }
    }
    lines
}

fn remote_option<'a>(cleanup: &Cleanup, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let (count, remote) = cleanup.remote_candidates();
    let ready = cleanup.phase == Phase::Ready;
    let mut text_cell = column![page_line(
        ctx.lang.text(Msg::ReposCleanupDeleteRemote),
        font_size::BODY,
        ctx.palette.text,
    )]
    .spacing(spacing::XS);
    text_cell = text_cell.push(page_line(
        fill_template(
            ctx.lang.text(Msg::ReposCleanupDeleteRemoteSub),
            &[
                ("{count}", &count.to_string()),
                ("{remote}", remote.as_deref().unwrap_or("origin")),
            ],
        ),
        font_size::SMALL,
        ctx.palette.dim_text,
    ));
    row![
        kit::checkbox(
            if cleanup.delete_remote {
                Check::On
            } else {
                Check::Off
            },
            ready.then_some(Message::Ui(Ui::Cleanup(CleanupMessage::ToggleRemote))),
            ctx.palette,
        ),
        text_cell,
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn buttons<'a>(cleanup: &Cleanup, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let (entries, repos) = cleanup.ticked();
    let confirm = fill_template(
        ctx.lang.text(Msg::ReposCleanupConfirm),
        &[
            ("{count}", &entries.to_string()),
            ("{repos}", &repos.to_string()),
        ],
    );
    let mut line = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if cleanup.phase != Phase::Done {
        line = line.push(kit::button(
            &confirm,
            (cleanup.phase == Phase::Ready && entries > 0)
                .then_some(Message::Ui(Ui::Cleanup(CleanupMessage::Ask))),
            Tone::Danger,
            ctx.palette,
        ));
    }
    if cleanup.phase == Phase::Done {
        line = line.push(kit::button(
            &format!(
                "{}  {}",
                ctx.lang.text(Msg::ReposCleanupUndo),
                ctx.keys.label(Shortcut::UndoCleanup)
            ),
            cleanup
                .can_undo()
                .then_some(Message::Ui(Ui::Cleanup(CleanupMessage::Undo))),
            Tone::Secondary,
            ctx.palette,
        ));
    }
    line.push(Space::new().width(Length::Fill))
        .push(kit::button(
            ctx.lang.text(if cleanup.phase == Phase::Done {
                Msg::DialogClose
            } else {
                Msg::ReposCleanupCancel
            }),
            (cleanup.phase != Phase::Deleting)
                .then_some(Message::Ui(Ui::Cleanup(CleanupMessage::Close))),
            Tone::Secondary,
            ctx.palette,
        ))
        .into()
}

/// The pane, with a rule at its left edge.
pub fn view<'a>(
    cleanup: &'a Cleanup,
    width: f32,
    shows_cursor: bool,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let palette = ctx.palette;
    let title = match cleanup.order.as_slice() {
        [only] => fill_template(
            ctx.lang.text(Msg::GitViewCleanupTitle),
            &[("{name}", &name_of(only))],
        ),
        repos => fill_template(
            ctx.lang.text(Msg::ReposCleanupTitle),
            &[("{count}", &repos.len().to_string())],
        ),
    };
    let stops = cleanup.stops();
    let cursor = cleanup
        .page
        .list()
        .cursor(&stops)
        .filter(|_| shows_cursor)
        .map(|stop| &stop.key);
    let mut entries = column![].width(Length::Fill);
    for repo in cleanup.offering() {
        entries = entries.push(group(cleanup, repo, cursor, ctx));
    }
    if let Some(keep) = keep_section(cleanup, ctx) {
        entries = entries.push(keep);
    }
    let without = cleanup.without_offers();
    let mut notes = column![].spacing(spacing::XS);
    if cleanup.phase != Phase::Reading && !without.is_empty() {
        let names: Vec<String> = without.iter().map(|repo| name_of(repo)).collect();
        notes = notes.push(dim(
            fill_template(
                ctx.lang.text(Msg::ReposCleanupNothing),
                &[("{repos}", &names.join(", "))],
            ),
            ctx,
        ));
    }
    for warning in warnings(cleanup, ctx) {
        notes = notes.push(warning);
    }
    let pane = column![
        row![
            page_heading(&title, palette),
            dim(
                super::head::scope_text(cleanup.scope, &cleanup.order, ctx),
                ctx
            ),
            Space::new().width(Length::Fill),
            close_cross(
                (cleanup.phase != Phase::Deleting)
                    .then_some(Message::Ui(Ui::Cleanup(CleanupMessage::Close))),
                palette,
            ),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
        dim(ctx.lang.text(Msg::ReposCleanupIntro).to_owned(), ctx),
        summary_line(cleanup, ctx),
        notes,
        scrolling_list(&cleanup.page, entries.into(), Padding::ZERO, Message::Pane),
        remote_option(cleanup, ctx),
        dim(ctx.lang.text(Msg::ReposCleanupUndoHint).to_owned(), ctx),
        buttons(cleanup, ctx),
        dim(ctx.lang.text(Msg::ReposCleanupRunNote).to_owned(), ctx),
    ]
    .spacing(spacing::L)
    .padding(spacing::PANE_INSET)
    .width(width);
    container(pane)
        .width(width)
        .height(Length::Fill)
        .style(theme::panel(palette))
        .into()
}
