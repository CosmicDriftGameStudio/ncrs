//! A long line of a diff wraps instead of being cut with `…`, so the end of the
//! line, where the change often is, stays visible.

#![allow(
    clippy::tests_outside_test_module,
    reason = "an integration test file: the tests are the file"
)]

use iced::widget::Column;
use iced::{Element, Settings, Size};
use iced_test::Simulator;
use ncrs_ui_kit::git_rows::{
    diff_pair, diff_unified_line, DiffSide, DiffTone, LongLines, MAX_WRAPPED_CHARS,
};
use ncrs_ui_kit::palette::ThemePreset;
use ncrs_ui_kit::theme::size;

fn long_line() -> String {
    (0..30).map(|part| format!("segment{part:02}; ")).collect()
}

/// The height of the text with exactly `content`; `None` where the line is cut.
fn text_height_of(view: Element<'_, ()>, content: &str) -> Option<f32> {
    let mut simulator = Simulator::with_size(Settings::default(), Size::new(600.0, 800.0), view);
    let found = simulator.find(content.to_owned()).ok()?;
    found.visible_bounds().map(|bounds| bounds.height)
}

#[test]
fn a_long_line_in_a_side_by_side_row_is_shown_whole_and_wraps() {
    let palette = ThemePreset::Cosmic.palette();
    let content = long_line();
    let old = Some(DiffSide {
        number: Some(1),
        content: "short".to_owned(),
        tone: DiffTone::Removed,
    });
    let new = Some(DiffSide {
        number: Some(1),
        content: content.clone(),
        tone: DiffTone::Added,
    });
    let view: Element<'_, ()> = Column::new()
        .push(diff_pair(old, new, LongLines::Wrap, &palette))
        .into();
    assert!(text_height_of(view, &content).is_some_and(|height| height > size::ROW));
}

#[test]
fn a_long_line_in_a_unified_diff_is_shown_whole_and_wraps() {
    let palette = ThemePreset::Cosmic.palette();
    let content = long_line();
    let view: Element<'_, ()> = Column::new()
        .push(diff_unified_line(
            None,
            Some(1),
            content.clone(),
            DiffTone::Added,
            LongLines::Wrap,
            &palette,
        ))
        .into();
    assert!(text_height_of(view, &content).is_some_and(|height| height > size::ROW));
}

#[test]
fn a_huge_line_is_cut_at_the_wrap_limit() {
    let palette = ThemePreset::Cosmic.palette();
    let huge = "x".repeat(1_000_000);
    let cut = format!("{}…", "x".repeat(MAX_WRAPPED_CHARS));
    let view: Element<'_, ()> = Column::new()
        .push(diff_unified_line(
            None,
            Some(1),
            huge,
            DiffTone::Added,
            LongLines::Wrap,
            &palette,
        ))
        .into();
    assert!(text_height_of(view, &cut).is_some());
}

fn cut_view<'a>(content: &str, palette: &ncrs_ui_kit::palette::Palette) -> Element<'a, ()> {
    Column::new()
        .push(diff_unified_line(
            None,
            Some(1),
            content.to_owned(),
            DiffTone::Added,
            LongLines::Cut,
            palette,
        ))
        .into()
}

#[test]
fn a_long_line_in_a_cut_diff_stays_on_one_row() {
    let palette = ThemePreset::Cosmic.palette();
    let content = long_line();
    let mut simulator = Simulator::with_size(
        Settings::default(),
        Size::new(300.0, 800.0),
        cut_view(&content, &palette),
    );
    simulator
        .find(content.clone())
        .expect_err("a cut line is not found whole");

    // The visible part is the line's start, cut with `…`; its length follows the width, so find
    // the one that is on screen.
    let shown_height = (1..content.chars().count())
        .rev()
        .map(|kept| format!("{}…", content.chars().take(kept).collect::<String>()))
        .find_map(|prefix| {
            let mut attempt = Simulator::with_size(
                Settings::default(),
                Size::new(300.0, 800.0),
                cut_view(&content, &palette),
            );
            let found = attempt.find(prefix).ok()?;
            found.visible_bounds().map(|bounds| bounds.height)
        })
        .expect("the start of the line is shown, cut with an ellipsis");
    assert!(
        shown_height <= size::ROW,
        "the cut line takes {shown_height} px, more than one row"
    );
}
