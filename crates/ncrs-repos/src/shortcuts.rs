//! The actions of the Repos tab with the keys they ship with; [`ReposKeys`]
//! says which key does what once `[keys.repos]` is applied.

use ncrs_i18n::Msg;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::bulk::BulkAction;
use crate::cleanup::CleanupMessage;
use crate::message::{AtCursor, Message, Ui};

ncrs_config::tab_shortcuts! {
    Shortcut -> Message;
    table: "repos",
    retired: [],
    symbols_with_shift: true,
    only_rebound_clash: false,
    // The default key is one the whole app already gives the same meaning, or
    // one that only counts in a file panel.
    shares_app_keys: [SelectAll, Favourite, Remove],
    fn command_label -> Msg;
    // The keys of the Git tab (⇧⌘E, ⇧⌘L, ⇧⌘O) mean the same here.
    Fetch, "fetch", ["primary+shift+e"], Msg::GitViewToolbarFetch, Message::Ui(Ui::Bulk(BulkAction::Fetch));
    SwitchToDefault, "switch_to_default", ["primary+shift+o"], Msg::ReposActionSwitchDefault, Message::Ui(Ui::Bulk(BulkAction::SwitchToDefault));
    PullFastForward, "pull", ["primary+shift+l"], Msg::ReposActionPullFf, Message::Ui(Ui::Bulk(BulkAction::PullFastForward));
    Both, "both", ["primary+shift+j"], Msg::ReposActionBoth, Message::Ui(Ui::Bulk(BulkAction::Both));
    Push, "push", ["primary+shift+u"], Msg::GitViewToolbarPush, Message::Ui(Ui::Bulk(BulkAction::Push));
    RetryFailed, "retry_failed", ["primary+r"], Msg::ReposRetryFailed, Message::Ui(Ui::RetryFailed);
    OpenInTabs, "open_in_tabs", ["primary+shift+enter"], Msg::ReposOpenInTabs, Message::Ui(Ui::OpenInTabs);
    CleanUp, "clean_up", ["primary+alt+a"], Msg::ReposCommandCleanup, Message::Ui(Ui::Cleanup(CleanupMessage::Open));
    UndoCleanup, "undo_cleanup", ["primary+shift+y"], Msg::ReposCommandUndoCleanup, Message::Ui(Ui::Cleanup(CleanupMessage::Undo));
    SelectAll, "select_all", ["primary+a"], Msg::ReposSelectAll, Message::Page(PageMessage::Key(PageKey::MarkAll));
    Favourite, "favourite", ["*"], Msg::ReposToggleFavourite, Message::Ui(Ui::AtCursor(AtCursor::Favourite));
    Remove, "remove", ["delete"], Msg::ReposRemove, Message::Ui(Ui::AtCursor(AtCursor::Remove));
    ShowInFiles, "show_in_files", ["primary+alt+f"], Msg::ReposShowInFiles, Message::Ui(Ui::AtCursor(AtCursor::ShowInFiles));
    ShowWorktrees, "show_worktrees", ["primary+alt+w"], Msg::ReposShowWorktrees, Message::Ui(Ui::ShowWorktreesToggled);
}

ncrs_config::tab_shortcut_tests!(Shortcut, Fetch, PullFastForward);
