//! The keys of the page as entries of the command list.

use ncrs_i18n::{Language, Msg};

use crate::keys::{COPY_KEY, FIND_KEY};
use crate::layout::SANDBOXED;
use crate::message::MonitorMessage;
use crate::page::SortKey;
use crate::state::State;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;

/// The App Store build shows no programs: only the keys for time are left to it. While the drive
/// list has the keys, nothing acts on the programs.
fn offered(
    sandboxed: bool,
    on_drives: bool,
) -> impl Iterator<Item = (Msg, &'static str, MonitorMessage)> {
    use MonitorMessage as M;
    let page = |key| M::Page(PageMessage::Key(key));
    let time = [
        (Msg::MonitorCommandBack, "\u{2190}", M::LookBack(-1)),
        (Msg::MonitorCommandForward, "\u{2192}", M::LookBack(1)),
        (Msg::MonitorCommandPeak, "P", M::PreviousPeak),
        (Msg::MonitorCommandCloser, "\u{2212}", M::CloserSpan),
        (Msg::MonitorCommandWider, "+", M::WiderSpan),
    ];
    let programs = [
        (Msg::MonitorCommandCpu, "C", M::SortBy(SortKey::Cpu)),
        (Msg::MonitorCommandMemory, "M", M::NextMemorySort),
        (Msg::MonitorCommandDisk, "D", M::NextDiskSort),
        (Msg::MonitorCommandSince, "S", M::SortBy(SortKey::Age)),
        (Msg::MonitorCommandCpuTime, "T", M::SortBy(SortKey::CpuTime)),
        (Msg::MonitorCommandKind, "G", M::NextKind),
        (Msg::MonitorCommandFold, "", M::ToggleGroup(None)),
        (Msg::MonitorCommandDetails, "\u{21b5}", M::ToggleDetail),
        (Msg::MonitorCommandFolder, "O", M::GoToSelectedFolder),
        (Msg::MonitorCommandCopy, COPY_KEY, M::CopySelectedCommand),
        (Msg::MonitorCommandEnd, "K", M::AskEnd),
        (Msg::MonitorCommandFilter, FIND_KEY, page(PageKey::Find)),
        (
            Msg::MonitorCommandNextArea,
            "Tab",
            page(PageKey::NextStop { back: false }),
        ),
    ];
    time.into_iter()
        .chain(programs.into_iter().filter(move |_| !sandboxed))
        .filter(move |(_, _, message)| !(on_drives && message.acts_on_programs()))
}

/// Label and key of each entry. The place in the list is what comes back to
/// [`message_of_command`].
pub fn commands(state: &State, lang: Language) -> Vec<(String, String)> {
    offered(SANDBOXED, state.drive_list_has_focus())
        .map(|(label, key, message)| {
            // The one key whose name is a word.
            let shown = match message {
                MonitorMessage::ToggleGroup(_) => lang.text(Msg::MonitorKeySpaceBar),
                _ => key,
            };
            (lang.text(label).to_owned(), shown.to_owned())
        })
        .collect()
}

pub fn message_of_command(state: &State, place: usize) -> Option<MonitorMessage> {
    offered(SANDBOXED, state.drive_list_has_focus())
        .nth(place)
        .map(|(_, _, message)| message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_build_offers_only_the_keys_for_time() {
        assert_eq!(offered(true, false).count(), 5);
        assert!(offered(false, false).any(|(_, key, _)| key == "K"));
    }
}
