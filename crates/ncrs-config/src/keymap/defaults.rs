use super::*;

/// The keys this binary ships with, in the order that decides which one a
/// label shows.
///
/// Built at runtime rather than as a `static` because `Key::Character` needs a
/// `SmolStr`, which is not a const constructor.
pub fn default_bindings() -> Vec<(KeyAction, Binding)> {
    default_bindings_for(KeyPlatform::current())
}

/// The platforms whose default keys differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPlatform {
    Mac,
    Linux,
    Other,
}

impl KeyPlatform {
    pub const ALL: [KeyPlatform; 3] = [KeyPlatform::Mac, KeyPlatform::Linux, KeyPlatform::Other];

    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }

    /// A Mac takes Cmd where the others take Ctrl.
    pub fn is_mac(self) -> bool {
        self == Self::Mac
    }
}

/// Whether GNOME's default shortcuts take the key before any window sees it:
/// Alt+F1, F2, F4, F5, F6 (also with Shift), F7, F8 and F10, and Ctrl+Alt+F1
/// to F12 (the virtual consoles).
#[cfg(test)]
pub(in crate::keymap) fn grabbed_by_gnome(binding: &Binding) -> bool {
    use key::Named::*;
    let Key::Named(named) = &binding.key else {
        return false;
    };
    let alt_only = binding.modifiers == Modifiers::ALT;
    let alt_shift = binding.modifiers == Modifiers::ALT | Modifiers::SHIFT;
    if binding.modifiers == Modifiers::CTRL | Modifiers::ALT {
        return matches!(
            named,
            F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12
        );
    }
    (alt_only && matches!(named, F1 | F2 | F4 | F5 | F6 | F7 | F8 | F10))
        || (alt_shift && matches!(named, F6))
}

/// On Linux, a key GNOME takes gets a free one in front of it, because the
/// first key of an action is the one shown. The old key stays for other
/// desktops.
fn put_free_keys_before_grabbed_ones(bindings: &mut Vec<(KeyAction, Binding)>) {
    use key::Named::{F1, F2, F5, F7};
    let ctrl_function = |named| Binding::with_modifiers(Key::Named(named), Modifiers::CTRL);
    let replacements = [
        (KeyAction::DriveMenuLeft, F1, ctrl_function(F1)),
        (KeyAction::DriveMenuRight, F2, ctrl_function(F2)),
        (
            KeyAction::Pack,
            F5,
            Binding::with_modifiers(Key::Named(F5), Modifiers::CTRL | Modifiers::SHIFT),
        ),
    ];
    for (action, grabbed_key, free) in replacements {
        let grabbed = Binding::with_modifiers(Key::Named(grabbed_key), Modifiers::ALT);
        if let Some(index) = bindings
            .iter()
            .position(|(known, binding)| *known == action && *binding == grabbed)
        {
            bindings.insert(index, (action, free));
        }
    }
    // The search has a free key already; only the order is wrong.
    let grabbed_search = (
        KeyAction::Search,
        Binding::with_modifiers(Key::Named(F7), Modifiers::ALT),
    );
    if let Some(index) = bindings.iter().position(|known| *known == grabbed_search) {
        bindings.remove(index);
        let after_search = bindings
            .iter()
            .rposition(|(known, _)| *known == KeyAction::Search)
            .map_or(index, |last| last + 1);
        bindings.insert(after_search, grabbed_search);
    }
}

/// The keys of one platform: the Mac takes Cmd where the others take Ctrl,
/// whatever this binary runs on. A test can check all sets without a second
/// build. The keys are the ones in the rows of `KeyAction`; below them stand
/// those only one platform has.
pub fn default_bindings_for(platform: KeyPlatform) -> Vec<(KeyAction, Binding)> {
    use KeyAction as A;
    let mac = platform.is_mac();
    let held =
        |key: &str, modifiers| Binding::with_modifiers(Key::Character(key.into()), modifiers);

    let mut bindings: Vec<(KeyAction, Binding)> = KeyAction::ALL
        .iter()
        .flat_map(|&action| {
            action
                .default_keys()
                .iter()
                // A row that does not parse fails `every_row_reads_on_every_platform`.
                .filter_map(move |text| parse_chord_on(text, mac).ok())
                .map(move |binding| (action, binding))
        })
        .collect();
    bindings.push((
        A::CopyName,
        held(
            "c",
            Modifiers::CTRL
                | if mac {
                    Modifiers::LOGO
                } else {
                    Modifiers::SHIFT
                },
        ),
    ));
    for (action, column) in [
        (A::SortByName, SortColumn::Name),
        (A::SortByModified, SortColumn::Modified),
        (A::SortBySize, SortColumn::Size),
    ] {
        bindings.push((action, sort_binding_for(mac, column)));
    }
    if mac {
        // Ctrl is not Cmd here, so Ctrl+C can keep stopping a job; elsewhere
        // Ctrl+C is `copy_files`.
        bindings.push((A::AbortJob, held("c", Modifiers::CTRL)));
        let (modifiers, key) = mac_menu_chord();
        bindings.insert(0, (A::ContextMenu, Binding::with_modifiers(key, modifiers)));
        // Safari's and Finder's back and forward; elsewhere Alt+arrows are enough.
        bindings.push((A::HistoryBack, held("[", Modifiers::LOGO)));
        bindings.push((A::HistoryForward, held("]", Modifiers::LOGO)));
    }
    if platform == KeyPlatform::Linux {
        put_free_keys_before_grabbed_ones(&mut bindings);
    }
    bindings
}

/// Ctrl+F3, Ctrl+F5 and Ctrl+F6 as in classic dual-panel file managers. A Mac takes Ctrl+F-keys
/// for itself, so there it is Option+Cmd+1 (name), Option+Cmd+2 (size) and Option+Cmd+3
/// (modified); plain Cmd+1 to Cmd+9 open the first nine favourites.
pub fn sort_binding(column: SortColumn) -> Binding {
    sort_binding_for(cfg!(target_os = "macos"), column)
}

fn sort_binding_for(mac: bool, column: SortColumn) -> Binding {
    use key::Named::{F3, F5, F6};
    if mac {
        let digit = match column {
            SortColumn::Name => "1",
            SortColumn::Size => "2",
            SortColumn::Modified => "3",
        };
        Binding::with_modifiers(
            Key::Character(digit.into()),
            Modifiers::ALT | Modifiers::LOGO,
        )
    } else {
        let function_key = match column {
            SortColumn::Name => F3,
            SortColumn::Modified => F5,
            SortColumn::Size => F6,
        };
        Binding::with_modifiers(Key::Named(function_key), Modifiers::CTRL)
    }
}
