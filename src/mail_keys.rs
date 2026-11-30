//! The keys of the Mail tab as the config asks for them: `[keys.mail]` read by `ncrs-config`,
//! checked here against the Mail actions.

use ncrs_config::keymap::{Binding, KeyAction, KeyOverride, Keymap, TabKeys};
use ncrs_mail_view::{MailKeys, Shortcut};

/// Where in the file and why `[keys.mail]` cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailKeysProblem {
    pub line: Option<usize>,
    pub reason: String,
}

/// The Mail keys for `overrides` of `[keys.mail]`, built on the keys of the platform `mac`.
/// A key the user rebinds that an action of the app also holds is refused: the tab would
/// shadow it, or the app would never see it. The keys the tab ships with are not checked, they
/// share the function keys with the panels on purpose.
pub fn resolve(
    overrides: &TabKeys,
    keymap: &Keymap,
    mac: bool,
) -> Result<MailKeys, MailKeysProblem> {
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
    let keys = MailKeys::with_overrides(&entries, mac).map_err(|err| MailKeysProblem {
        line: line_of(err.place),
        reason: err.reason,
    })?;
    let rebound = |shortcut: Shortcut| {
        entries
            .iter()
            .position(|entry| entry.action == shortcut.name())
    };
    for shortcut in Shortcut::ALL {
        let Some(place) = rebound(*shortcut) else {
            continue;
        };
        if let Some(action) = clash(&keys, *shortcut, keymap.bindings()) {
            return Err(MailKeysProblem {
                line: line_of(place),
                reason: format!("also bound to {} in [keys]", action.name()),
            });
        }
    }
    Ok(keys)
}

fn clash(
    keys: &MailKeys,
    shortcut: Shortcut,
    app_bindings: &[(KeyAction, Binding)],
) -> Option<KeyAction> {
    keys.chords(shortcut).iter().find_map(|(modifiers, key)| {
        app_bindings
            .iter()
            .find(|(_, binding)| binding.modifiers == *modifiers && same_key(&binding.key, key))
            .map(|(action, _)| *action)
    })
}

fn same_key(left: &iced::keyboard::Key, right: &iced::keyboard::Key) -> bool {
    use iced::keyboard::Key;
    match (left, right) {
        (Key::Character(a), Key::Character(b)) => a.eq_ignore_ascii_case(b),
        _ => left == right,
    }
}
