//! Saving attachments next to files the user chose to replace.

use std::path::{Path, PathBuf};

use ncrs_fs::Trash;

use crate::live::clean_attachment_name;
use crate::source::{MailRef, MailSource, SourceError};

/// Fetches the attachments into `folder`, then puts each fetched file in the place of the file it
/// replaces. An old file is moved to the trash only after its replacement is on the disk, so a
/// failed fetch loses nothing.
pub fn save_attachments(
    source: &dyn MailSource,
    mail: &MailRef,
    parts: Vec<String>,
    folder: &Path,
    replace: &[PathBuf],
    trash: &dyn Trash,
) -> Result<Vec<PathBuf>, SourceError> {
    let wanted = if parts.is_empty() {
        source
            .read(mail.id)?
            .attachments
            .into_iter()
            .map(|attachment| attachment.part)
            .collect()
    } else {
        parts
    };
    save_then_replace(&wanted, folder, replace, trash, |part| {
        source.fetch_attachment(mail, part, folder)
    })
}

fn save_then_replace(
    wanted: &[String],
    folder: &Path,
    replace: &[PathBuf],
    trash: &dyn Trash,
    mut fetch: impl FnMut(&str) -> Result<PathBuf, SourceError>,
) -> Result<Vec<PathBuf>, SourceError> {
    let mut saved = wanted
        .iter()
        .map(|part| fetch(part))
        .collect::<Result<Vec<_>, _>>()?;
    let mut done: Vec<&PathBuf> = Vec::new();
    for old in replace.iter().filter(|path| is_plain_child(path, folder)) {
        if done.contains(&old) {
            continue;
        }
        done.push(old);
        // A fresh file under `old` itself means `old` was gone and the fetch took its name.
        let Some(slot) = saved
            .iter_mut()
            .find(|fresh| fresh.as_path() != old.as_path() && is_copy_name_of(fresh, old))
        else {
            continue;
        };
        trash.trash(old).map_err(SourceError::Failed)?;
        if old.symlink_metadata().is_ok() {
            return Err(SourceError::Failed(format!(
                "{} is still there after it was trashed",
                old.display()
            )));
        }
        std::fs::rename(&*slot, old).map_err(|error| SourceError::Failed(error.to_string()))?;
        *slot = old.clone();
    }
    Ok(saved)
}

fn is_plain_child(path: &Path, folder: &Path) -> bool {
    path.parent() == Some(folder)
        && path
            .file_name()
            .is_some_and(|name| Path::new(name).components().count() == 1)
}

/// Whether `fresh` is what the save wrote because `old` was in the way: the same name, or
/// `name (2).ext`, `name (3).ext`.
fn is_copy_name_of(fresh: &Path, old: &Path) -> bool {
    let (Some(fresh_os_name), Some(old_name)) = (fresh.file_name(), old.file_name()) else {
        return false;
    };
    let fresh_name = fresh_os_name.to_string_lossy();
    let clean = clean_attachment_name(&old_name.to_string_lossy());
    if fresh_name == clean {
        return true;
    }
    let stem = Path::new(&clean)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = Path::new(&clean)
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    fresh_name
        .strip_prefix(&format!("{stem} ("))
        .and_then(|rest| rest.strip_suffix(&format!("){extension}")))
        .is_some_and(|number| number.parse::<u32>().is_ok_and(|copy| copy >= 2))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use ncrs_fs::{RestoreError, Trash, TrashReach, TrashedItem};

    use super::*;

    /// Moves a file into a folder of its own, as the system trash does.
    struct BinTrash {
        bin: PathBuf,
        calls: Mutex<Vec<PathBuf>>,
    }

    impl Trash for BinTrash {
        fn trash(&self, path: &Path) -> Result<(), String> {
            let name = {
                let mut calls = self.calls.lock().map_err(|error| error.to_string())?;
                calls.push(path.to_owned());
                calls.len().to_string()
            };
            std::fs::rename(path, self.bin.join(name)).map_err(|error| error.to_string())
        }

        fn reach(&self) -> TrashReach {
            TrashReach::FinderOnly
        }

        fn list(&self) -> Result<Vec<TrashedItem>, String> {
            Ok(Vec::new())
        }

        fn restore(&self, _item: &TrashedItem) -> Result<(), RestoreError> {
            Err(RestoreError::Taken)
        }
    }

    struct Scene {
        _root: tempfile::TempDir,
        folder: PathBuf,
        bin: BinTrash,
    }

    fn scene() -> Scene {
        let root = tempfile::tempdir().expect("temp dir");
        let folder = root.path().join("saved");
        let bin = root.path().join("bin");
        std::fs::create_dir(&folder).expect("folder");
        std::fs::create_dir(&bin).expect("bin");
        Scene {
            _root: root,
            folder,
            bin: BinTrash {
                bin,
                calls: Mutex::new(Vec::new()),
            },
        }
    }

    /// Writes the next free `name (n).ext` like the live source does.
    fn fetch_into(folder: &Path, name: &str) -> PathBuf {
        let stem = Path::new(name).file_stem().expect("stem").to_string_lossy();
        let ext = Path::new(name).extension().expect("ext").to_string_lossy();
        let mut path = folder.join(name);
        let mut number = 2;
        while path.exists() {
            path = folder.join(format!("{stem} ({number}).{ext}"));
            number += 1;
        }
        std::fs::write(&path, b"fresh").expect("write");
        path
    }

    #[test]
    fn a_failed_fetch_leaves_the_file_to_be_replaced_alone() {
        let scene = scene();
        let old = scene.folder.join("bill.pdf");
        std::fs::write(&old, b"mine").expect("old");
        let result = save_then_replace(
            &["1".to_owned()],
            &scene.folder,
            std::slice::from_ref(&old),
            &scene.bin,
            |_| Err(SourceError::Failed("offline".to_owned())),
        );
        result.unwrap_err();
        assert_eq!(std::fs::read(&old).expect("kept"), b"mine");
        assert!(scene.bin.calls.lock().expect("calls").is_empty());
    }

    #[test]
    fn a_replaced_file_goes_to_the_trash_and_the_fresh_one_takes_its_name() {
        let scene = scene();
        let old = scene.folder.join("bill.pdf");
        std::fs::write(&old, b"mine").expect("old");
        let saved = save_then_replace(
            &["1".to_owned()],
            &scene.folder,
            std::slice::from_ref(&old),
            &scene.bin,
            |_| Ok(fetch_into(&scene.folder, "bill.pdf")),
        )
        .expect("saved");
        assert_eq!(saved, vec![old.clone()]);
        assert_eq!(std::fs::read(&old).expect("fresh"), b"fresh");
        assert_eq!(
            std::fs::read(scene.bin.bin.join("1")).expect("trashed"),
            b"mine"
        );
        assert_eq!(std::fs::read_dir(&scene.folder).expect("dir").count(), 1);
    }

    #[test]
    fn a_file_to_replace_that_vanished_does_not_send_the_fresh_one_to_the_trash() {
        let scene = scene();
        let old = scene.folder.join("bill.pdf");
        let saved = save_then_replace(
            &["1".to_owned()],
            &scene.folder,
            std::slice::from_ref(&old),
            &scene.bin,
            |_| Ok(fetch_into(&scene.folder, "bill.pdf")),
        )
        .expect("saved");
        assert_eq!(saved, vec![old.clone()]);
        assert_eq!(std::fs::read(&old).expect("fresh"), b"fresh");
        assert!(scene.bin.calls.lock().expect("calls").is_empty());
    }

    #[test]
    fn two_attachments_with_one_name_save_both_when_the_name_is_listed_twice() {
        let scene = scene();
        let old = scene.folder.join("bill.pdf");
        std::fs::write(&old, b"mine").expect("old");
        let saved = save_then_replace(
            &["1".to_owned(), "2".to_owned()],
            &scene.folder,
            &[old.clone(), old.clone()],
            &scene.bin,
            |_| Ok(fetch_into(&scene.folder, "bill.pdf")),
        )
        .expect("saved");
        assert_eq!(saved, vec![old, scene.folder.join("bill (3).pdf")]);
        assert_eq!(scene.bin.calls.lock().expect("calls").len(), 1);
        assert_eq!(std::fs::read_dir(&scene.folder).expect("dir").count(), 2);
    }
}
