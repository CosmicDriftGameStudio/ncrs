//! The first line of the page: the verdict, the way back to now and how far
//! back the graphs reach.

use ncrs_i18n::Msg;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::theme::git;
use ncrs_ui_kit::verdict_line::{self as kit_verdict, LinePart, VerdictLine};

use super::Page;
use crate::ctx::ViewCtx;
use crate::message::MonitorMessage;
use crate::page::Span;
use crate::state::State;
use crate::verdict::{VerdictPart, VerdictTone};

pub fn verdict_line<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Page<'a> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    let verdict = &state.head.verdict;
    let dot = match verdict.tone {
        VerdictTone::Calm => palette.success,
        VerdictTone::Busy => git::orange(),
        VerdictTone::Resting => palette.dim_text,
    };
    let parts = verdict
        .parts
        .iter()
        .map(|part| match part {
            VerdictPart::Text(text) => LinePart::Plain(text.clone()),
            VerdictPart::Strong(text) => LinePart::Strong(text.clone()),
            VerdictPart::Note(text) => LinePart::Faint(text.clone()),
            VerdictPart::OpenActivityMonitor => LinePart::Button(
                lang.text(Msg::MonitorOpenActivityMonitor),
                MonitorMessage::OpenActivityMonitor,
            ),
        })
        .collect();
    let mut trailing = Vec::new();
    if state.looking.at.is_some() {
        trailing.push(kit::key_button(
            lang.text(Msg::MonitorBackToNow),
            "Esc",
            Some(MonitorMessage::LookNow),
            Tone::Primary,
            palette,
        ));
    }
    let spans = Span::ALL.map(|span| (lang.text(span.title()), MonitorMessage::SetSpan(span)));
    let selected = Span::ALL
        .iter()
        .position(|&span| span == state.looking.span)
        .unwrap_or_default();
    trailing.push(kit::segmented(&spans, selected, true, palette));
    kit_verdict::verdict_line(
        VerdictLine {
            dot,
            lead: verdict.lead.clone(),
            parts,
            trailing,
        },
        palette,
    )
}
