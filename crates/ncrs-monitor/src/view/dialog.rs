//! The question before a program is ended.

use std::path::Path;

use iced::widget::column;
use iced::Element;

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::confirm::focus_ring;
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
        folder
            .strip_prefix(home)
            .ok()
            .map(|rest| Path::new("~").join(rest))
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
    if let Some(folder) = &request.folder {
        let place = fill_template(
            lang.text(Msg::MonitorInFolder),
            &[("{folder}", &short_folder(folder))],
        );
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
    let title = fill_template(
        lang.text(Msg::MonitorEndTitle),
        &[("{name}", &dialog.request.name)],
    );
    Some(
        Frame::new(title, content, SIZE, window_size, lang, palette)
            .buttons(buttons)
            // The keys stand on the buttons; the frame would name Esc a second time.
            .footer_note(String::new())
            .on_close(MonitorMessage::CancelEnd)
            .into_element(),
    )
}
