//! The folders below a folder, for a choice of where to put a file. Blocking.

use std::path::{Path, PathBuf};

/// The folders below `root` down to `depth` levels (1 = its direct subfolders), relative to it,
/// parents before their children and each level sorted by name. Hidden folders and links are left
/// out; a folder that cannot be read has no children.
pub fn subfolders(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect(root, Path::new(""), depth, &mut found);
    found
}

fn collect(root: &Path, relative: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root.join(relative)) else {
        return;
    };
    let mut names: Vec<std::ffi::OsString> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name())
        .filter(|name| !name.to_string_lossy().starts_with('.'))
        .collect();
    names.sort_by_key(|name| name.to_string_lossy().to_lowercase());
    for name in names {
        let inner = relative.join(name);
        found.push(inner.clone());
        collect(root, &inner, depth - 1, found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_parents_first_sorted_to_the_depth_without_hidden_ones() {
        let root = tempfile::tempdir().unwrap();
        for dir in ["b/inner/deep", "a", ".hidden", "Wohnung/Nebenkosten"] {
            std::fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        std::fs::write(root.path().join("file.txt"), b"x").unwrap();

        let found = subfolders(root.path(), 2);

        let expected: Vec<PathBuf> = ["a", "b", "b/inner", "Wohnung", "Wohnung/Nebenkosten"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(found, expected);
    }
}
