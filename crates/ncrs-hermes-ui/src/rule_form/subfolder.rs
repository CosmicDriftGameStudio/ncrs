//! The subfolder of a rule: a fixed path below its target, stored as the leading folders of the
//! filing pattern, so the filing needs no field of its own for it.

use std::path::Path;

/// What of the typed text stays a folder path: slash separated, no empty, `.`, `..` or `~`
/// segment, no block braces and none of the characters a file system refuses.
pub fn clean(text: &str) -> String {
    text.replace('\\', "/")
        .split('/')
        .map(|segment| {
            segment
                .chars()
                .filter(|letter| {
                    !matches!(letter, '{' | '}' | '<' | '>' | ':' | '"' | '|' | '?' | '*')
                })
                .collect::<String>()
        })
        .map(|segment| segment.trim().trim_end_matches(['.', ' ']).to_owned())
        .filter(|segment| !segment.is_empty() && segment != "~")
        .collect::<Vec<_>>()
        .join("/")
}

/// The subfolder in front of the pattern. An empty pattern stays empty: the file name comes
/// from the pattern, so a subfolder alone does not make a rule.
pub fn join(subfolder: &str, pattern: &str) -> String {
    let cleaned = clean(subfolder);
    if pattern.is_empty() || cleaned.is_empty() {
        return pattern.to_owned();
    }
    format!("{cleaned}/{}", pattern.trim_start_matches('/'))
}

/// A stored pattern as subfolder and rest: the leading folders without a block, as long as a
/// part with the file name is left.
pub fn split(pattern: &str) -> (String, String) {
    if pattern.starts_with('/') {
        return (String::new(), pattern.to_owned());
    }
    let parts: Vec<&str> = pattern.split('/').collect();
    let Some(last_named) = parts.iter().rposition(|part| !part.is_empty()) else {
        return (String::new(), pattern.to_owned());
    };
    let folders = parts
        .iter()
        .take(last_named)
        .take_while(|part| !part.is_empty() && !part.contains(['{', '}']))
        .count();
    let (lead, rest) = parts.split_at(folders);
    (lead.join("/"), rest.join("/"))
}

/// `picked` below `root` as a relative path; `None` when it lies elsewhere.
pub fn below(root: &Path, picked: &Path) -> Option<String> {
    let relative = picked.strip_prefix(root).ok()?;
    let text = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Some(clean(&text))
}
