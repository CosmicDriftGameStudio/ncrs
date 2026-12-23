# ncrs patch to iced_widget 0.14.2

Copy of iced_widget 0.14.2 from crates.io with two changes. First, in `src/text_input.rs`:
on `KeyPressed` the field takes the modifiers the event carries
(`state.keyboard_modifiers = *held;`).

Why: the field only learned the modifiers from `ModifiersChanged`. A field that
appears while a modifier is held (the "Go to folder" prompt opened by ⌘G) never
gets that event, so a following ⌘V, ⌘C or ⌘A was typed as a letter until the
user released ⌘. Same with Ctrl on Windows and Linux.

Test: `crates/ncrs-ui-kit/tests/held_modifier_field.rs`.

Second, in `src/text_input.rs` and `src/text_editor.rs`: a key press with ⌘
(macOS) or Ctrl without Alt (elsewhere) inserts no text, so a shortcut the field
does not know (⌘⇧K) does not type its letter. Ctrl+Alt is AltGr and still types.

Test: `src/app/tests/shortcut_typing_ui_tests.rs`.

Remove this directory and its `[patch.crates-io]` entry once iced reads the
modifiers of the key event itself and types nothing on a shortcut.
