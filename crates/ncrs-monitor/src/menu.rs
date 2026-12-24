//! The entries of the menu of a row.

use ncrs_i18n::Msg;
use ncrs_ui_kit::page::list_page::MenuItem;

use crate::keys::COPY_KEY;
use crate::layout::SANDBOXED;
use crate::list_data::{Endable, ListRow};
use crate::message::MonitorMessage;
use crate::page::RowKey;
use crate::state::folder_to_go_to;

/// The row that stands for the rest of a group has none.
pub fn menu_items(row: &ListRow) -> Vec<Vec<MenuItem<MonitorMessage>>> {
    if matches!(row.key, RowKey::More(_)) {
        return Vec::new();
    }
    let item = |label: Msg, key: &str, enabled: bool, message| MenuItem {
        label: label.into(),
        key: key.to_owned(),
        message: enabled.then_some(message),
        is_danger: false,
    };
    let end = item(
        Msg::MonitorEndProgram,
        "K",
        matches!(row.end, Endable::Yes(_)),
        MonitorMessage::AskEnd,
    );
    let mut entries = vec![
        item(
            Msg::MonitorCopyCommand,
            COPY_KEY,
            !row.command.is_empty(),
            MonitorMessage::CopySelectedCommand,
        ),
        item(
            Msg::MonitorToFolder,
            "O",
            folder_to_go_to(row).is_some(),
            MonitorMessage::GoToSelectedFolder,
        ),
    ];
    if !SANDBOXED {
        entries.insert(0, end);
    }
    vec![entries]
}
