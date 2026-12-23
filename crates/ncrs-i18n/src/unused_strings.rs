use super::gen::{ALL, ALL_FUTURAMA_NAMES};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

fn collect_sources(dir: &Path, into: &mut String) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_sources(&path, into);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            if let Ok(text) = fs::read_to_string(&path) {
                into.push_str(&text);
            }
        }
    }
}

/// The whole identifiers that follow `path` anywhere in `source`.
fn named_after<'a>(source: &'a str, path: &str) -> HashSet<&'a str> {
    source
        .match_indices(path)
        .map(|(at, _)| {
            let rest = &source[at + path.len()..];
            let end = rest
                .find(|next: char| !next.is_alphanumeric() && next != '_')
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .collect()
}

#[test]
fn every_string_is_used_by_some_screen() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut source = String::new();
    for dir in ["src", "tests", "crates"] {
        collect_sources(&workspace.join(dir), &mut source);
    }
    let mut messages = named_after(&source, "Msg::");
    let mut futurama_names = named_after(&source, "FuturamaName::");
    // A row of the command table (`key_actions!`) names its text without the path.
    for row in source.lines().filter(|line| line.contains("), Action")) {
        let labels = named_after(row, "), ");
        if row.contains(", themed]") {
            futurama_names.extend(&labels);
        }
        messages.extend(labels);
    }
    let mut unused: Vec<String> = ALL
        .iter()
        .filter(|msg| !messages.contains(format!("{msg:?}").as_str()))
        .map(|msg| msg.key().to_owned())
        .collect();
    unused.extend(
        ALL_FUTURAMA_NAMES
            .iter()
            .filter(|name| !futurama_names.contains(format!("{name:?}").as_str()))
            .map(|name| name.key().to_owned()),
    );
    assert!(
        unused.is_empty(),
        "strings.json keys no code refers to, delete them: {unused:?}"
    );
}
