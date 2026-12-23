//! The question before a program is ended.

use std::path::{Path, PathBuf};

use iced::widget::column;
use iced::Element;

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::confirm::focus_ring;
use ncrs_ui_kit::format::shown_name;
use ncrs_ui_kit::frame::{DialogSize, Frame};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::theme::spacing;

use crate::ctx::ViewCtx;
use crate::ending::{EndDialog, EndFocus, EndForce, ASK_OFFERED};
use crate::message::MonitorMessage;
use crate::state::State;
use crate::wording::since;

const CANCEL_KEY: &str = "Esc";
const ASK_KEY: &str = if cfg!(target_os = "macos") {
    "⌘↵"
} else {
    "Ctrl+Enter"
};
const FORCE_KEY: &str = if cfg!(target_os = "macos") {
    "⇧⌘↵"
} else {
    "Ctrl+Shift+Enter"
};
/// The spelled out keys of the other systems need the wider frame for three buttons.
const SIZE: DialogSize = if cfg!(target_os = "macos") {
    DialogSize::Medium
} else {
    DialogSize::Wide
};

/// `~/code/ncrs` for a folder below the home folder.
fn short_folder(folder: &Path) -> String {
    let below_home = std::env::home_dir().and_then(|home| {
        folder.strip_prefix(home).ok().map(|rest| {
            // Joining nothing would leave a slash behind the tilde.
            if rest.as_os_str().is_empty() {
                PathBuf::from("~")
            } else {
                Path::new("~").join(rest)
            }
        })
    });
    below_home
        .as_deref()
        .unwrap_or(folder)
        .display()
        .to_string()
}

/// `14 processes, running since 14:25 in ~/code/ncrs.`.
fn facts(dialog: &EndDialog, lang: Language) -> String {
    let request = &dialog.request;
    let mut running = since(request.since, dialog.asked_at, lang);
    if let Some((first, rest)) = request.folders.split_first() {
        let folder = shown_name(&short_folder(first));
        let place = if rest.is_empty() {
            fill_template(lang.text(Msg::MonitorInFolder), &[("{folder}", &folder)])
        } else {
            fill_template(
                lang.text(Msg::MonitorInFoldersMore),
                &[("{folders}", &folder), ("{count}", &rest.len().to_string())],
            )
        };
        running = format!("{running} {place}");
    }
    let count = request.targets.len();
    let msg = if count > 1 {
        Msg::MonitorEndFactsMany
    } else {
        Msg::MonitorEndFacts
    };
    let sentence = fill_template(
        lang.text(msg),
        &[("{count}", &count.to_string()), ("{since}", &running)],
    );
    // A German date ends in a period of its own.
    match sentence.strip_suffix("..") {
        Some(start) => format!("{start}."),
        None => sentence,
    }
}

fn title(name: &str, lang: Language) -> String {
    fill_template(
        lang.text(Msg::MonitorEndTitle),
        &[("{name}", &shown_name(name))],
    )
}

pub fn dialog_view<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, MonitorMessage>> {
    let dialog = state.end_dialog.as_ref()?;
    let ViewCtx {
        lang,
        palette,
        window_size,
        ..
    } = ctx;
    let explained = |button: Msg, note: Msg| {
        kit::paragraph_with_bold(
            String::new(),
            lang.text(button).to_owned(),
            format!(" {}", lang.text(note)),
            palette,
        )
    };
    let mut content = column![kit::paragraph(facts(dialog, lang), palette)].spacing(spacing::M);
    let left = dialog.request.left_running;
    if left > 0 {
        let msg = if left > 1 {
            Msg::MonitorEndLeftMany
        } else {
            Msg::MonitorEndLeftOne
        };
        content = content.push(kit::paragraph(
            fill_template(lang.text(msg), &[("{count}", &left.to_string())]),
            palette,
        ));
    }
    if dialog.request.takes_ncrs_along {
        content = content.push(kit::paragraph(
            lang.text(Msg::MonitorEndTakesNcrs).to_owned(),
            palette,
        ));
    }
    if ASK_OFFERED {
        content = content.push(explained(Msg::MonitorEndAsk, Msg::MonitorEndAskNote));
    }
    content = content.push(explained(Msg::MonitorEndForce, Msg::MonitorEndForceNote));

    let button = |label: Msg, key: &str, message: MonitorMessage, tone: Tone, focus: EndFocus| {
        focus_ring(
            kit::key_button(lang.text(label), key, Some(message), tone, palette),
            dialog.focus == focus,
            palette,
        )
    };
    let mut buttons = vec![
        button(
            Msg::DialogCancel,
            CANCEL_KEY,
            MonitorMessage::CancelEnd,
            Tone::Secondary,
            EndFocus::Cancel,
        ),
        button(
            Msg::MonitorEndForce,
            FORCE_KEY,
            MonitorMessage::ConfirmEnd(EndForce::Force),
            Tone::Danger,
            EndFocus::Force,
        ),
    ];
    if ASK_OFFERED {
        buttons.push(button(
            Msg::MonitorEndAsk,
            ASK_KEY,
            MonitorMessage::ConfirmEnd(EndForce::Ask),
            Tone::Primary,
            EndFocus::Ask,
        ));
    }
    let title = title(&dialog.request.name, lang);
    Some(
        Frame::new(title, content, SIZE, window_size, lang, palette)
            .buttons(buttons)
            // The keys stand on the buttons; the frame would name Esc a second time.
            .footer_note(String::new())
            .on_close(MonitorMessage::CancelEnd)
            .into_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list_data::{Endable, ListData};
    use crate::page::Looking;
    use crate::recorder::Recording;
    use crate::snapshot::{Snapshot, TaskRow};

    #[test]
    fn a_name_cannot_break_or_turn_around_the_title() {
        let shown = title("a\n\u{202E}b", Language::English);
        assert!(
            !shown.contains('\n') && !shown.contains('\u{202E}'),
            "{shown}"
        );
        assert!(shown.contains("<U+202E>"), "{shown}");
    }

    #[test]
    fn the_question_counts_the_home_folder_among_the_folders() {
        let home = std::env::home_dir().unwrap();
        let tasks = (0..5)
            .map(|at| TaskRow {
                pid: 100 + at,
                start_time: u64::from(at),
                name: "zsh".into(),
                user: "anna".into(),
                program: Some("/bin/zsh".into()),
                folder: Some(if at < 4 { home.clone() } else { home.join("a") }),
                ..TaskRow::default()
            })
            .collect();
        let snapshot = Snapshot {
            tasks,
            ..Snapshot::default()
        };
        let recording = Recording::of(snapshot, Vec::new(), 100);
        let list = ListData::collect(&recording, &Looking::default(), "", 100, Language::German);
        let request = list.rows.iter().find_map(|row| match &row.end {
            Endable::Yes(request) => Some(request.clone()),
            _ => None,
        });
        let dialog = EndDialog {
            request: request.unwrap(),
            focus: EndFocus::Cancel,
            asked_at: 100,
        };
        let sentence = facts(&dialog, Language::German);
        assert!(sentence.contains(" in ~ und 1 weiteren."), "{sentence}");
    }
}
