//! Buttons, menus and dropdowns.
use iced::widget::text::Wrapping;
use iced::widget::{button, container, pick_list, text, Row};
use iced::{alignment, Background, Border, Element, Length, Theme};

use crate::palette::Palette;
use crate::theme;

use super::*;

// ---------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::hermes_kit) enum ButtonLook {
    Primary,
    Secondary,
    Link,
}

pub(in crate::hermes_kit) fn button_style(
    palette: &Palette,
    look: ButtonLook,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    let (fill, ink) = colors.primary_button();
    let disabled_ink = theme::disabled_ink(&colors, colors.panel);
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let mut style = match look {
            ButtonLook::Primary => button::Style {
                background: Some(Background::Color(fill)),
                text_color: ink,
                border: Border {
                    color: fill,
                    width: 1.0,
                    radius: RADIUS.into(),
                },
                ..button::Style::default()
            },
            ButtonLook::Secondary => button::Style {
                background: hovered.then(|| theme::hover_fill(&colors)),
                text_color: colors.text,
                border: Border {
                    color: theme::control_outline(&colors, colors.panel),
                    width: 1.0,
                    radius: RADIUS.into(),
                },
                ..button::Style::default()
            },
            ButtonLook::Link => button::Style {
                background: None,
                text_color: if hovered {
                    colors.text
                } else {
                    colors.dim_text
                },
                border: Border::default(),
                ..button::Style::default()
            },
        };
        if disabled {
            style.background = None;
            style.text_color = disabled_ink;
            if look != ButtonLook::Link {
                style.border.color = colors.border_inactive;
            }
        }
        style
    }
}

fn sized_button<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    on_press: Option<M>,
    look: ButtonLook,
    palette: &Palette,
) -> Element<'a, M> {
    let padding = if look == ButtonLook::Link {
        0.0
    } else {
        BUTTON_PAD_X
    };
    button(container(content).center_y(Length::Fill))
        .padding([0.0, padding])
        .height(CONTROL_HEIGHT)
        .on_press_maybe(on_press)
        .style(button_style(palette, look))
        .into()
}

pub(in crate::hermes_kit) fn label_text<'a, M: Clone + 'a>(label: &str) -> Element<'a, M> {
    text(label.to_owned())
        .size(TEXT_BODY)
        .wrapping(Wrapping::None)
        .into()
}

/// The one button of a page that is filled; `key` is the key that presses it.
pub fn primary<'a, M: Clone + 'a>(
    label: &str,
    key: Option<&str>,
    on_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut content = Row::new()
        .push(label_text(label))
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center);
    if let Some(shortcut) = key {
        let hint_ink = if on_press.is_some() {
            palette.primary_button().1
        } else {
            theme::disabled_ink(palette, palette.panel)
        };
        content = content.push(small(shortcut.to_owned(), hint_ink));
    }
    sized_button(content.into(), on_press, ButtonLook::Primary, palette)
}

pub fn secondary<'a, M: Clone + 'a>(
    label: &str,
    on_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    sized_button(label_text(label), on_press, ButtonLook::Secondary, palette)
}

/// Dimmed text without a frame, lit while the pointer is over it.
pub fn link<'a, M: Clone + 'a>(
    label: &str,
    on_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    sized_button(label_text(label), on_press, ButtonLook::Link, palette)
}

// ---------------------------------------------------------------------
// Menus and dropdowns, one implementation on a pick list
// ---------------------------------------------------------------------

/// One entry of a menu.
#[derive(Debug, Clone)]
pub struct MenuItem<M> {
    pub label: String,
    pub key_hint: Option<String>,
    pub message: M,
}

impl<M> MenuItem<M> {
    pub fn new(label: impl Into<String>, message: M) -> Self {
        Self {
            label: label.into(),
            key_hint: None,
            message,
        }
    }
}

/// One row of the list and what picking it sends.
#[derive(Debug, Clone)]
pub struct Entry<M> {
    pub label: String,
    pub position: usize,
    pub message: M,
}

impl<M> PartialEq for Entry<M> {
    fn eq(&self, other: &Self) -> bool {
        self.position == other.position
    }
}

impl<M> std::fmt::Display for Entry<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// The text of a menu row: the label, and the key behind it.
fn menu_row_text<M: Clone>(item: &MenuItem<M>) -> String {
    match &item.key_hint {
        Some(key) => format!("{}    {key}", item.label),
        None => item.label.clone(),
    }
}

pub(in crate::hermes_kit) fn entries<M: Clone>(items: &[MenuItem<M>]) -> Vec<Entry<M>> {
    items
        .iter()
        .enumerate()
        .map(|(position, item)| Entry {
            label: menu_row_text(item),
            position,
            message: item.message.clone(),
        })
        .collect()
}

pub(in crate::hermes_kit) fn pick_style(
    palette: &Palette,
) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    let base = theme::dropdown_field(palette);
    let colors = *palette;
    move |theme, status| {
        let mut style = base(theme, status);
        style.background = Background::Color(colors.background);
        style.text_color = colors.text;
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Page {
        Overview,
        Review,
    }

    #[test]
    fn a_menu_row_shows_the_key_behind_the_label() {
        let item = MenuItem {
            label: "Pause".to_owned(),
            key_hint: Some("P".to_owned()),
            message: Page::Overview,
        };
        assert_eq!(menu_row_text(&item), "Pause    P");
        assert_eq!(menu_row_text(&MenuItem::new("Open", Page::Review)), "Open");
    }

    #[test]
    fn entries_with_the_same_label_stay_apart() {
        let same = |page| MenuItem::new("Same", page);
        let found = entries(&[same(Page::Overview), same(Page::Review)]);
        assert_ne!(found.first(), found.get(1));
    }
}
