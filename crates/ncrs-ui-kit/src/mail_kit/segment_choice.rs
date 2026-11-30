//! A choice of one of a few segments with a title and the key that moves it.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text};
use iced::{alignment, Element};

use crate::kit;
use crate::palette::Palette;
use crate::theme::{font_size, size, spacing};

#[derive(Debug, Clone)]
pub struct SegmentOption<'a, M> {
    pub label: &'a str,
    /// How many hits the segment holds; shown after the label.
    pub count: Option<usize>,
    pub on_press: M,
}

pub struct SegmentChoice<'a, M> {
    pub title: &'a str,
    pub options: Vec<SegmentOption<'a, M>>,
    pub selected: usize,
    pub key_hint: Option<&'a str>,
    /// The keys are on the choice.
    pub focused: bool,
}

impl<M> std::fmt::Debug for SegmentChoice<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SegmentChoice")
            .field("title", &self.title)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

pub fn segment_choice<'a, M: Clone + 'a>(
    choice: SegmentChoice<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let labels: Vec<String> = choice
        .options
        .iter()
        .map(|option| match option.count {
            Some(count) => format!("{} {count}", option.label),
            None => option.label.to_owned(),
        })
        .collect();
    let segments: Vec<(&str, M)> = labels
        .iter()
        .zip(&choice.options)
        .map(|(label, option)| (label.as_str(), option.on_press.clone()))
        .collect();
    let mut line = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if !choice.title.is_empty() {
        line = line.push(
            container(
                text(choice.title.to_owned())
                    .size(font_size::BODY)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::None),
            )
            .width(size::FORM_LABEL),
        );
    }
    line = line.push(kit::focusable_segmented(
        &segments,
        choice.selected,
        true,
        choice.focused,
        palette,
    ));
    if let Some(key) = choice.key_hint {
        line = line.push(kit::key_cap(key, palette));
    }
    line.into()
}
