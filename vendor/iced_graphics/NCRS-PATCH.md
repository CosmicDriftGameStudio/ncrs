# ncrs patch to iced_graphics 0.14.0

Copy of iced_graphics 0.14.0 from crates.io with one change: in `Stack::merge` (`src/layer.rs`)
the two lines `target_index = current;` and `current -= 1;` are swapped.

Why: the index of the layer to merge into was one too high. With an empty layer between two
mergeable ones, the upper layer went into the empty one and was cut to its bounds: a dialog over
a filing plan was only drawn inside one pane. Only the GPU renderer merges layers, so no picture
test shows it. The main branch of iced counts down first as well (not released as of 0.14.0).

Test: `crates/ncrs-ui-kit/tests/layer_merge.rs`.

Remove this directory and its `[patch.crates-io]` entry once iced releases the change.
