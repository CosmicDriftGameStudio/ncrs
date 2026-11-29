//! Pixel comparisons for tests, shared by every crate that renders headless.
//!
//! The reference images were made on macOS and font rasterisation differs per
//! operating system, so a comparison elsewhere would assert nothing true. The
//! rest of such a test (clicks, keys, state) still runs everywhere; only the
//! pixel verdict is left to macOS.

use std::path::Path;

use iced_test::simulator::Snapshot;
use iced_test::Error;

/// A test path or its expected text written with `/`, in the separator of this operating
/// system, so a path shown below the home folder reads the same where `/` is not the separator.
pub fn native_separators(text: &str) -> String {
    text.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// Whether the pixel references can be compared on this operating system.
pub const REFERENCES_COMPARABLE: bool = cfg!(target_os = "macos");

pub trait ReferenceSnapshot {
    /// Like `matches_image`, but only compares where the references were made;
    /// elsewhere it reports a match without looking.
    fn matches_reference_image(&self, path: impl AsRef<Path>) -> Result<bool, Error>;

    /// The same for `matches_hash`.
    fn matches_reference_hash(&self, path: impl AsRef<Path>) -> Result<bool, Error>;
}

impl ReferenceSnapshot for Snapshot {
    fn matches_reference_image(&self, path: impl AsRef<Path>) -> Result<bool, Error> {
        if REFERENCES_COMPARABLE {
            let matched = self.matches_image(path.as_ref())?;
            if !matched {
                keep_mismatch(self, path.as_ref());
            }
            Ok(matched)
        } else {
            Ok(true)
        }
    }

    fn matches_reference_hash(&self, path: impl AsRef<Path>) -> Result<bool, Error> {
        if REFERENCES_COMPARABLE {
            self.matches_hash(path)
        } else {
            Ok(true)
        }
    }
}

/// Where `NCRS_SNAPSHOT_MISMATCHES` names a folder (CI does), the picture that did not match is
/// written there under the reference's name, so a difference on a runner can be looked at.
fn keep_mismatch(snapshot: &Snapshot, reference: &Path) {
    let (Some(folder), Some(name)) = (
        std::env::var_os("NCRS_SNAPSHOT_MISMATCHES"),
        reference.file_name(),
    ) else {
        return;
    };
    let kept = Path::new(&folder).join(name);
    // A missing file is written, not compared; a failure here must not hide the mismatch itself.
    let _written = snapshot.matches_image(kept);
}
