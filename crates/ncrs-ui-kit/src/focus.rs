use iced::advanced::widget::operation::focusable::{self, Focusable};
use iced::advanced::widget::operation::{Operation, Outcome};
use iced::advanced::widget::Id;
use iced::{Rectangle, Task};

/// Takes the keyboard focus from the field that has it, so the keys go to the
/// panels again: the focus goes to a field that does not exist. A task that waits for its answer
/// (`operate`) would let what is chained to it, the focus of another field, come after the drawing.
pub fn release_focus<T: Send + 'static>() -> Task<T> {
    iced::widget::operation::focus(iced::widget::Id::unique())
}

/// Whether a text field has the keyboard, asked of the widgets themselves.
pub fn field_has_focus() -> Task<bool> {
    struct Find {
        found: bool,
    }

    impl Operation<bool> for Find {
        fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
            self.found |= state.is_focused();
        }

        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<bool>)) {
            operate(self);
        }

        fn finish(&self) -> Outcome<bool> {
            Outcome::Some(self.found)
        }
    }

    iced::advanced::widget::operate(Find { found: false })
}

struct StepBetween {
    fields: &'static [&'static str],
    back: bool,
    present: Vec<Id>,
    focused: Option<Id>,
}

impl StepBetween {
    fn new(fields: &'static [&'static str], back: bool) -> Self {
        Self {
            fields,
            back,
            present: Vec::new(),
            focused: None,
        }
    }

    fn target(&self) -> Option<Id> {
        let on_page: Vec<Id> = self
            .fields
            .iter()
            .map(|field| Id::new(field))
            .filter(|field| self.present.contains(field))
            .collect();
        let focused_at = on_page
            .iter()
            .position(|field| Some(field) == self.focused.as_ref());
        let next = match focused_at {
            None => 0,
            Some(0) if self.back => on_page.len().saturating_sub(1),
            Some(at) if self.back => at - 1,
            Some(at) if at + 1 < on_page.len() => at + 1,
            Some(_) => 0,
        };
        on_page.get(next).cloned()
    }
}

impl<T: 'static> Operation<T> for StepBetween {
    fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if let Some(field) = id {
            self.present.push(field.clone());
            if state.is_focused() {
                self.focused = Some(field.clone());
            }
        }
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn finish(&self) -> Outcome<T> {
        self.target().map_or(Outcome::None, |field| {
            Outcome::Chain(Box::new(focusable::focus(field)))
        })
    }
}

/// Tab in a dialog with several fields: the keyboard goes to the next of `fields` that is on the
/// page, from none to the first, round the end. One operation, so the ring is drawn with this key
/// and not with the next event.
pub fn step_between<T: Send + 'static>(fields: &'static [&'static str], back: bool) -> Task<T> {
    iced::advanced::widget::operate(StepBetween::new(fields, back))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELDS: &[&str] = &["name", "server", "port"];

    struct Field {
        name: &'static str,
        focused: bool,
    }

    impl Focusable for Field {
        fn is_focused(&self) -> bool {
            self.focused
        }

        fn focus(&mut self) {
            self.focused = true;
        }

        fn unfocus(&mut self) {
            self.focused = false;
        }
    }

    fn visit(operation: &mut dyn Operation<()>, page: &mut [Field]) {
        for field in page {
            let id = Id::new(field.name);
            operation.focusable(Some(&id), Rectangle::default(), field);
        }
    }

    /// The fields that have the keyboard after one step from `focused` on a page with `names`.
    fn after_step(names: &[&'static str], focused: Option<&str>, back: bool) -> Vec<&'static str> {
        let mut page: Vec<Field> = names
            .iter()
            .map(|name| Field {
                name,
                focused: Some(*name) == focused,
            })
            .collect();
        let mut step = StepBetween::new(FIELDS, back);
        visit(&mut step, &mut page);
        if let Outcome::Chain(mut focus) = Operation::<()>::finish(&step) {
            visit(focus.as_mut(), &mut page);
        }
        page.iter()
            .filter(|field| field.focused)
            .map(|field| field.name)
            .collect()
    }

    #[test]
    fn tab_goes_through_the_fields_and_round_the_end() {
        assert_eq!(after_step(FIELDS, Some("name"), false), ["server"]);
        assert_eq!(after_step(FIELDS, Some("port"), false), ["name"]);
        assert_eq!(after_step(FIELDS, Some("port"), true), ["server"]);
        assert_eq!(after_step(FIELDS, Some("name"), true), ["port"]);
    }

    #[test]
    fn from_no_field_or_one_of_another_dialog_it_goes_to_the_first() {
        assert_eq!(after_step(FIELDS, None, false), ["name"]);
        let page = ["search", "name", "server"];
        assert_eq!(after_step(&page, Some("search"), false), ["name"]);
    }

    #[test]
    fn a_field_that_is_not_on_the_page_is_passed_over() {
        let page = ["name", "port"];
        assert_eq!(after_step(&page, Some("name"), false), ["port"]);
        assert_eq!(after_step(&page, Some("name"), true), ["port"]);
        assert_eq!(after_step(&["search"], Some("search"), false), ["search"]);
    }

    #[test]
    fn a_step_is_one_task() {
        assert_eq!(step_between::<()>(FIELDS, false).units(), 1);
    }
}
