//! Layers with the same bounds are merged into the lowest of them, never into an empty layer
//! between them that is smaller and would cut them off (`vendor/iced_graphics/NCRS-PATCH.md`).

#![allow(
    clippy::tests_outside_test_module,
    reason = "an integration test file: the tests are the file"
)]

use iced::advanced::graphics::layer::{Layer, Stack};
use iced::Rectangle;

const WINDOW: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 800.0,
    height: 600.0,
};
const PANE: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 200.0,
    height: 600.0,
};

/// A layer that holds the names of what is drawn in it, all on one level.
#[derive(Debug, Default)]
struct Names {
    bounds: Rectangle,
    drawn: Vec<&'static str>,
}

impl Layer for Names {
    fn with_bounds(bounds: Rectangle) -> Self {
        Self {
            bounds,
            drawn: Vec::new(),
        }
    }

    fn bounds(&self) -> Rectangle {
        self.bounds
    }

    fn flush(&mut self) {}

    fn resize(&mut self, bounds: Rectangle) {
        self.bounds = bounds;
    }

    fn reset(&mut self) {
        self.drawn.clear();
    }

    fn start(&self) -> usize {
        1
    }

    fn end(&self) -> usize {
        usize::from(!self.drawn.is_empty())
    }

    fn merge(&mut self, layer: &mut Self) {
        self.drawn.append(&mut layer.drawn);
    }
}

fn where_drawn(layers: &[(Rectangle, &[&'static str])]) -> Vec<(Rectangle, Vec<&'static str>)> {
    let mut stack = Stack::<Names>::new();
    stack.reset(WINDOW);
    for (bounds, names) in layers {
        stack.push_clip(*bounds);
        stack.current_mut().0.drawn.extend(*names);
        stack.pop_clip();
    }
    stack.merge();
    stack
        .iter()
        .filter(|layer| !layer.drawn.is_empty())
        .map(|layer| (layer.bounds, layer.drawn.clone()))
        .collect()
}

#[test]
fn a_dialog_over_an_empty_pane_layer_is_not_cut_to_the_pane() {
    let drawn = where_drawn(&[(WINDOW, &["page"]), (PANE, &[]), (WINDOW, &["dialog"])]);
    assert_eq!(drawn, [(WINDOW, vec!["page", "dialog"])]);
}

#[test]
fn layers_of_other_bounds_keep_their_own() {
    let drawn = where_drawn(&[(WINDOW, &["page"]), (PANE, &["row"]), (WINDOW, &["dialog"])]);
    assert_eq!(
        drawn,
        [
            (WINDOW, vec!["page"]),
            (PANE, vec!["row"]),
            (WINDOW, vec!["dialog"])
        ]
    );
}
