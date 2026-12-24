//! The entries of the menu of a row.

use std::path::Path;

use ncrs_config::keymap::KeyAction;
use ncrs_i18n::Msg;
use ncrs_ui_kit::page::list_page::MenuItem;

use crate::bulk::BulkAction;
use crate::cleanup::CleanupMessage;
use crate::ctx::Ctx;
use crate::message::{Message, Ui};
use crate::shortcuts::Shortcut;
use crate::state::State;
use crate::summary::Reading;

/// What the menu of the row at `path` offers, in groups like the menu of the file panels; what
/// takes the row off the list comes last.
pub fn menu_items(state: &State, path: &Path, ctx: &Ctx) -> Vec<Vec<MenuItem<Message>>> {
    let row = || path.to_path_buf();
    let run = ctx.actions_available && !state.is_busy() && state.cleanup.is_none();
    let reachable = !state.reading(path).is_some_and(Reading::is_unreachable);
    let item = |label: Msg, key: String, enabled: bool, message| MenuItem {
        label: label.into(),
        key,
        message: enabled.then_some(Message::Ui(message)),
        is_danger: false,
    };
    let app = |label, action, enabled, message| {
        let key = ctx.keymap.shortcut_label_of(action).unwrap_or_default();
        item(label, key, enabled, message)
    };
    let own = |shortcut: Shortcut, enabled, message| {
        let label = match shortcut {
            Shortcut::CleanUp => Msg::ReposToolbarCleanup,
            other => other.command_label(),
        };
        item(label, ctx.keys.label(shortcut), enabled, message)
    };
    let bulk = |shortcut, enabled, action| own(shortcut, enabled, Ui::BulkOn(action, row()));
    let is_repo = !state.is_worktree_row(path);
    let can_push = run && is_repo;
    let clean_up = Ui::Cleanup(CleanupMessage::OpenFor(row()));
    let mut groups = vec![
        vec![app(
            Msg::ReposOpen,
            KeyAction::Open,
            reachable,
            Ui::ShowInGitTab(row()),
        )],
        vec![
            bulk(Shortcut::Fetch, run, BulkAction::Fetch),
            bulk(Shortcut::SwitchToDefault, run, BulkAction::SwitchToDefault),
            bulk(Shortcut::PullFastForward, run, BulkAction::PullFastForward),
            bulk(Shortcut::Both, run, BulkAction::Both),
            bulk(Shortcut::Push, can_push, BulkAction::Push),
            own(Shortcut::CleanUp, run, clean_up),
        ],
        vec![
            own(Shortcut::ShowInFiles, reachable, Ui::ShowInFiles(row())),
            app(
                Msg::ContextMenuOpenTerminal,
                KeyAction::OpenTerminal,
                reachable,
                Ui::OpenTerminal(row()),
            ),
            app(
                Msg::ContextMenuCopyPath,
                KeyAction::CopyPath,
                true,
                Ui::CopyPath(row()),
            ),
        ],
        vec![
            own(Shortcut::Favourite, is_repo, Ui::FavouriteClicked(row())),
            own(
                Shortcut::OpenInTabs,
                reachable || state.is_marked(path),
                Ui::OpenInTabsFrom(row()),
            ),
        ],
    ];
    if !reachable {
        let remove = own(Shortcut::Remove, true, Ui::RowRemoved(row()));
        groups.push(vec![MenuItem {
            is_danger: true,
            ..remove
        }]);
    }
    groups
}
