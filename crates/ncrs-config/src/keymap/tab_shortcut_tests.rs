/// The tests every table of [`tab_shortcuts!`](crate::tab_shortcuts) passes;
/// `first` and `second` are two of its actions with a key.
#[macro_export]
macro_rules! tab_shortcut_tests {
    ($shortcut:ident, $first:ident, $second:ident) => {
        #[cfg(test)]
        mod tab_shortcut_tests {
            use ncrs_config::keymap::{Chord, KeyOverride, ShortcutKeys, TabShortcut as _};

            use super::$shortcut;

            type Keys = ShortcutKeys<$shortcut>;
            type Key = iced::keyboard::Key;
            type Modifiers = iced::keyboard::Modifiers;

            fn line(shortcut: $shortcut, chords: Vec<Chord>) -> KeyOverride {
                KeyOverride {
                    action: shortcut.name().to_owned(),
                    chords,
                }
            }

            fn chord(held: Modifiers, letter: &str) -> Chord {
                (held, Key::Character(letter.into()))
            }

            fn default_of(shortcut: $shortcut) -> Chord {
                Keys::defaults_for(false).chords(shortcut)[0].clone()
            }

            #[test]
            fn every_default_key_reads() {
                for mac in [true, false] {
                    let keys = Keys::defaults_for(mac);
                    for shortcut in $shortcut::ALL {
                        assert_eq!(
                            keys.chords(*shortcut).len(),
                            shortcut.default_keys().len(),
                            "{shortcut:?}, mac: {mac}"
                        );
                    }
                }
            }

            #[test]
            fn every_default_key_is_its_own_on_both_platforms() {
                for mac in [true, false] {
                    let keys = Keys::defaults_for(mac);
                    for (index, left) in $shortcut::ALL.iter().enumerate() {
                        if keys.chords(*left).is_empty() {
                            continue;
                        }
                        for right in $shortcut::ALL.iter().skip(index + 1) {
                            assert_ne!(
                                keys.chords(*left),
                                keys.chords(*right),
                                "{left:?} and {right:?}, mac: {mac}"
                            );
                        }
                    }
                }
            }

            #[test]
            fn a_key_finds_its_shortcut() {
                for mac in [true, false] {
                    let keys = Keys::defaults_for(mac);
                    for shortcut in $shortcut::ALL {
                        for (held, key) in keys.chords(*shortcut) {
                            assert_eq!(keys.pressed(key, *held), Some(*shortcut), "mac: {mac}");
                        }
                    }
                }
            }

            #[test]
            fn the_names_find_their_shortcut() {
                for shortcut in $shortcut::ALL {
                    let mut named = $shortcut::ALL.iter();
                    let found = named.find(|other| other.name() == shortcut.name());
                    assert_eq!(found, Some(shortcut));
                }
            }

            #[test]
            fn an_override_replaces_the_default_key() {
                let held = Modifiers::CTRL | Modifiers::ALT;
                let rebound = line($shortcut::$first, vec![chord(held, "q")]);
                let keys = Keys::with_overrides(&[rebound], false).unwrap();
                assert_eq!(
                    keys.pressed(&Key::Character("q".into()), held),
                    Some($shortcut::$first)
                );
                let (default_held, default_key) = default_of($shortcut::$first);
                assert_eq!(keys.pressed(&default_key, default_held), None);
                let expected = if cfg!(target_os = "macos") {
                    "\u{2303}\u{2325}Q"
                } else {
                    "Ctrl+Alt+Q"
                };
                assert_eq!($shortcut::$first.label(&keys), expected);
            }

            #[test]
            fn an_empty_list_leaves_the_action_without_a_key() {
                let unbound = line($shortcut::$first, Vec::new());
                let keys = Keys::with_overrides(&[unbound], false).unwrap();
                assert_eq!($shortcut::$first.label(&keys), "");
                assert!(keys.chords($shortcut::$first).is_empty());
            }

            #[test]
            fn an_override_on_the_key_of_another_action_is_refused() {
                let taken = line($shortcut::$first, vec![default_of($shortcut::$second)]);
                let refused = Keys::with_overrides(&[taken], false).unwrap_err();
                assert_eq!(refused.place, 0);
                assert!(
                    refused.reason.contains($shortcut::$second.name()),
                    "{}",
                    refused.reason
                );
            }

            #[test]
            fn two_overrides_on_one_key_are_refused() {
                let same = chord(Modifiers::CTRL | Modifiers::ALT, "q");
                let refused = Keys::with_overrides(
                    &[
                        line($shortcut::$first, vec![same.clone()]),
                        line($shortcut::$second, vec![same]),
                    ],
                    false,
                )
                .unwrap_err();
                assert_eq!(refused.place, 0);
            }

            #[test]
            fn a_swap_of_two_actions_is_allowed() {
                let swapped = [
                    line($shortcut::$first, vec![default_of($shortcut::$second)]),
                    line($shortcut::$second, vec![default_of($shortcut::$first)]),
                ];
                Keys::with_overrides(&swapped, false).unwrap();
            }

            #[test]
            fn an_unknown_action_is_refused() {
                let unknown = KeyOverride {
                    action: "teleport".to_owned(),
                    chords: Vec::new(),
                };
                let refused = Keys::with_overrides(&[unknown], false).unwrap_err();
                assert!(refused.reason.contains("teleport"));
            }
        }
    };
}
