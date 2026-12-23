//! The language and the colours a page is drawn in, with the pieces every form is made of: a
//! piece takes the [`Msg`] it shows and looks up the rest itself.

use iced::Element;
use ncrs_i18n::{Language, Msg};

use crate::hermes_kit::{self as page_kit, MenuItem};
use crate::kit::{self, Tone};
use crate::palette::Palette;

#[derive(Debug, Clone, Copy)]
pub struct Ui<'p> {
    pub lang: Language,
    pub palette: &'p Palette,
}

impl Ui<'_> {
    pub fn button<'a, M: Clone + 'a>(
        self,
        label: Msg,
        on_press: Option<M>,
        tone: Tone,
    ) -> Element<'a, M> {
        kit::button(self.lang.text(label), on_press, tone, self.palette)
    }

    pub fn hint<'a, M: 'a>(self, text: Msg) -> Element<'a, M> {
        page_kit::hint(self.lang.text(text), self.palette)
    }

    pub fn row<'a, M: Clone + 'a>(
        self,
        label: Msg,
        control: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        self.row_with_hint(label, control, None::<Element<'a, M>>)
    }

    pub fn row_with_hint<'a, M: Clone + 'a>(
        self,
        label: Msg,
        control: impl Into<Element<'a, M>>,
        hint: Option<impl Into<Element<'a, M>>>,
    ) -> Element<'a, M> {
        let (label_text, hint_element) = (self.lang.text(label), hint.map(Into::into));
        page_kit::form_row(label_text, control.into(), hint_element, self.palette)
    }

    /// A dropdown of `values`, each with its label, with `chosen` selected.
    pub fn dropdown<'a, M: Clone + 'a, T: Copy + PartialEq>(
        self,
        width: f32,
        values: &[(Msg, T)],
        chosen: T,
        choose: impl Fn(T) -> M,
    ) -> Element<'a, M> {
        let pairs = values.iter();
        let items: Vec<_> = pairs
            .map(|&(label, value)| MenuItem::new(self.lang.text(label), choose(value)))
            .collect();
        page_kit::dropdown(width, &items, position(values, chosen), self.palette)
    }

    /// Buttons side by side, one for each of `values`, with `chosen` on.
    pub fn segmented<'a, M: Clone + 'a, T: Copy + PartialEq>(
        self,
        values: &[(Msg, T)],
        chosen: T,
        choose: impl Fn(T) -> M,
    ) -> Element<'a, M> {
        let pairs = values.iter();
        let options: Vec<_> = pairs
            .map(|&(label, value)| (self.lang.text(label), choose(value)))
            .collect();
        page_kit::segmented(&options, position(values, chosen), self.palette)
    }
}

fn position<T: PartialEq>(values: &[(Msg, T)], chosen: T) -> usize {
    let found = values.iter().position(|(_, value)| *value == chosen);
    found.unwrap_or_default()
}
