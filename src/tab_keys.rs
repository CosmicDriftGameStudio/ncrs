//! The keys of a tab as the config asks for them: `[keys.<tab>]` read by
//! `ncrs-config`, named and checked here against the actions of the tab and
//! the keys of the rest of the app.

use ncrs_config::keymap::{
    same_key, Binding, KeyAction, KeyOverride, Keymap, ShortcutKeys, TabKeys, TabShortcut,
};

/// Where in the file and why `[keys.<tab>]` cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabKeysProblem {
    pub line: Option<usize>,
    pub reason: String,
}

/// The keys of a tab for `overrides` of `[keys.<tab>]`, built on the keys of the
/// platform `mac`. A key that an action of the app also holds is refused: the
/// tab would shadow it, or the app would never see it.
pub fn resolve<S: TabShortcut>(
    overrides: &TabKeys,
    keymap: &Keymap,
    mac: bool,
) -> Result<ShortcutKeys<S>, TabKeysProblem> {
    let entries: Vec<KeyOverride> = overrides
        .entries
        .iter()
        .map(|entry| KeyOverride {
            action: entry.action.clone(),
            chords: entry
                .bindings
                .iter()
                .map(|binding| (binding.modifiers, binding.key.clone()))
                .collect(),
        })
        .collect();
    let line_of = |place: usize| overrides.entries.get(place)?.line;
    let keys = ShortcutKeys::<S>::with_overrides(&entries, mac).map_err(|err| TabKeysProblem {
        line: line_of(err.place),
        reason: err.reason,
    })?;
    for (shortcut, action) in clashes(&keys, keymap.bindings()) {
        let place = entries
            .iter()
            .position(|entry| entry.action == shortcut.name());
        if S::ONLY_REBOUND_CLASH && place.is_none() {
            continue;
        }
        return Err(TabKeysProblem {
            line: place.and_then(line_of),
            reason: format!("also bound to {} in [keys]", action.name()),
        });
    }
    Ok(keys)
}

/// The actions of a tab whose key is also the key of an action of the app.
pub fn clashes<S: TabShortcut>(
    keys: &ShortcutKeys<S>,
    app_bindings: &[(KeyAction, Binding)],
) -> Vec<(S, KeyAction)> {
    let mut found = Vec::new();
    for &shortcut in S::ALL {
        if shortcut.shares_an_app_key() {
            continue;
        }
        for (modifiers, key) in keys.chords(shortcut) {
            for (action, binding) in app_bindings {
                if binding.modifiers == *modifiers && same_key(&binding.key, key) {
                    found.push((shortcut, *action));
                }
            }
        }
    }
    found
}
