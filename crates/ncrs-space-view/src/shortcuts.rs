//! The actions of the Platz tab with the keys they ship with; [`SpaceKeys`]
//! says which key does what once `[keys.space]` is applied.

use ncrs_i18n::Msg;

use crate::decide::DecideMessage;
use crate::message::{DecideTarget, Message};

ncrs_config::tab_shortcuts! {
    Shortcut -> Message;
    table: "space",
    retired: ["ask_hermes"],
    symbols_with_shift: true,
    only_rebound_clash: false,
    // The default key is one the whole app already gives the same meaning, or
    // one that only counts in this tab.
    shares_app_keys: [DeleteOnlyThis, UndoTrash],
    fn command_label -> Msg;
    DeleteSafe, "delete_safe", ["primary+enter"], Msg::SpaceCommandDeleteSafe, Message::DeleteSafe;
    RemoveWorktrees, "remove_worktrees", ["primary+shift+enter"], Msg::SpaceCommandRemoveWorktrees, Message::RemoveWorktrees;
    Rescan, "rescan", ["primary+r"], Msg::SpaceCommandRescan, Message::Rescan;
    Retry, "retry", ["primary+shift+r"], Msg::SpaceCommandRetry, Message::Retry;
    // The second key, Cmd+O, shows the folder of the decide pane in the panel.
    ShowInPanel, "show_in_panel", ["primary+alt+f", "primary+o"], Msg::SpaceCommandShowInPanel, Message::ShowInPanelAtCursor;
    DeleteOnlyThis, "delete_only_this", ["f8"], Msg::SpaceCommandDeleteOne, Message::DeleteOnlyThis;
    Filter, "filter", ["/"], Msg::SpaceCommandFilter, Message::FocusFilter;
    Trash, "trash", ["primary+backspace"], Msg::SpaceCommandTrash, Message::Decide(DecideMessage::Trash);
    UndoTrash, "undo_trash", ["primary+z"], Msg::SpaceDecideSelectionUndo, Message::Decide(DecideMessage::Undo);
    EmptyTrash, "empty_trash", ["primary+e"], Msg::SpaceCommandEmptyTrash, Message::Decide(DecideMessage::ToggleEmptyTrash);
    ShowDownloads, "show_downloads", ["alt+1"], Msg::HermesChatSpaceShowDownloads, Message::OpenDecide(DecideTarget::Downloads);
    ShowSessionLogs, "show_session_logs", ["alt+2"], Msg::HermesChatSpaceShowOldLogs, Message::OpenDecide(DecideTarget::SessionLogs);
}

ncrs_config::tab_shortcut_tests!(Shortcut, DeleteSafe, Rescan);
