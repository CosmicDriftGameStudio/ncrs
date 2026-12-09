# ncrs patch to iced_widget 0.14.2

Copy of iced_widget 0.14.2 from crates.io with one change in `src/text_input.rs`:
on `KeyPressed` the field takes the modifiers the event carries
(`state.keyboard_modifiers = *held;`).

Why: the field only learned the modifiers from `ModifiersChanged`. A field that
appears while a modifier is held (the "Go to folder" prompt opened by ⌘G) never
gets that event, so a following ⌘V, ⌘C or ⌘A was typed as a letter until the
user released ⌘. Same with Ctrl on Windows and Linux.

Test: `crates/ncrs-ui-kit/tests/held_modifier_field.rs`.

Remove this directory and its `[patch.crates-io]` entry once iced reads the
modifiers of the key event itself.
