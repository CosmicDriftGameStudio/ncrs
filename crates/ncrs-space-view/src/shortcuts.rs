//! The actions of the Platz tab with the keys they ship with; [`SpaceKeys`]
//! says which key does what once `[keys.space]` is applied.

use ncrs_i18n::Msg;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::message::{DecideTarget, Message, Ui};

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
    DeleteSafe, "delete_safe", ["primary+enter"], Msg::SpaceCommandDeleteSafe, Message::Ui(Ui::DeleteSafe);
    RemoveWorktrees, "remove_worktrees", ["primary+shift+enter"], Msg::SpaceCommandRemoveWorktrees, Message::Ui(Ui::RemoveWorktrees);
    Rescan, "rescan", ["primary+r"], Msg::SpaceCommandRescan, Message::Ui(Ui::Rescan);
    Retry, "retry", ["primary+shift+r"], Msg::SpaceCommandRetry, Message::Ui(Ui::Retry);
    // The second key, Cmd+O, shows the folder of the decide pane in the panel.
    ShowInPanel, "show_in_panel", ["primary+alt+f", "primary+o"], Msg::SpaceCommandShowInPanel, Message::Ui(Ui::ShowInPanelAtCursor);
    DeleteOnlyThis, "delete_only_this", ["f8"], Msg::SpaceCommandDeleteOne, Message::Ui(Ui::DeleteOnlyAtCursor);
    Filter, "filter", ["/"], Msg::SpaceCommandFilter, Message::Page(PageMessage::Key(PageKey::Find));
    Trash, "trash", ["primary+backspace"], Msg::SpaceCommandTrash, Message::Ui(Ui::Trash);
    UndoTrash, "undo_trash", ["primary+z"], Msg::SpaceDecideSelectionUndo, Message::Ui(Ui::UndoTrash);
    EmptyTrash, "empty_trash", ["primary+e"], Msg::SpaceCommandEmptyTrash, Message::Ui(Ui::ToggleEmptyTrash);
    ShowDownloads, "show_downloads", ["alt+1"], Msg::HermesChatSpaceShowDownloads, Message::Ui(Ui::OpenDecide(DecideTarget::Downloads));
    ShowSessionLogs, "show_session_logs", ["alt+2"], Msg::HermesChatSpaceShowOldLogs, Message::Ui(Ui::OpenDecide(DecideTarget::SessionLogs));
}

ncrs_config::tab_shortcut_tests!(Shortcut, DeleteSafe, Rescan);
