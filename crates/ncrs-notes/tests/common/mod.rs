//! What the tests of the notes share: files to start from and a trash.

#![allow(
    clippy::unwrap_used,
    reason = "test support: a failing unwrap is the signal"
)]

use std::fs;
use std::path::{Path, PathBuf};

use ncrs_fs::{RestoreError, Trash, TrashReach, TrashedItem};

/// A trash that is a folder of the test.
pub struct FolderTrash {
    pub folder: PathBuf,
}

impl Trash for FolderTrash {
    fn trash(&self, path: &Path) -> Result<(), String> {
        let name = path.file_name().ok_or("no file name")?;
        fs::rename(path, self.folder.join(name)).map_err(|err| err.to_string())
    }

    fn reach(&self) -> TrashReach {
        TrashReach::Everything
    }

    fn list(&self) -> Result<Vec<TrashedItem>, String> {
        Ok(Vec::new())
    }

    fn restore(&self, _item: &TrashedItem) -> Result<(), RestoreError> {
        Err(RestoreError::Failed("not needed".to_owned()))
    }
}

pub fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
