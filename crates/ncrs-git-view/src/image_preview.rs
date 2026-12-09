//! The pictures of a binary image file in a diff, decoded where the diff is read.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash as _, Hasher as _};
use std::io::Cursor;

use iced::widget::image::Handle;
use image::ImageReader;
use ncrs_git::FileDiff;

/// More pixels than this are not decoded: the RGBA copy would take hundreds of megabytes.
const MAX_PIXELS: u64 = 40_000_000;

/// The old and the new picture; `None` where the file has no such side.
#[derive(Debug, Clone, PartialEq)]
pub struct ImagePreview {
    /// Hash of the encoded sides: while it stays, a refresh keeps the decoded
    /// pictures, as a new handle makes the renderer upload the texture again.
    pub source: u64,
    pub before: Option<Handle>,
    pub after: Option<Handle>,
}

/// A file diff with the pictures decoded from its image sides.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedDiff {
    pub diff: FileDiff,
    pub preview: Option<ImagePreview>,
}

/// Decodes the image sides and drops the raw bytes. A side that does not decode
/// leaves the diff without a preview, as a plain binary file.
pub fn with_preview(mut diff: FileDiff) -> LoadedDiff {
    let preview = diff.images.take().and_then(|sides| {
        let mut hasher = DefaultHasher::new();
        sides.old.hash(&mut hasher);
        sides.new.hash(&mut hasher);
        let source = hasher.finish();
        let decode_side = |side: Option<Vec<u8>>| match side {
            Some(bytes) => decode(&bytes).map(Some),
            None => Some(None),
        };
        let before = decode_side(sides.old)?;
        let after = decode_side(sides.new)?;
        (before.is_some() || after.is_some()).then_some(ImagePreview {
            source,
            before,
            after,
        })
    });
    LoadedDiff { diff, preview }
}

fn decode(bytes: &[u8]) -> Option<Handle> {
    let reader = || {
        ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()
    };
    let (width, height) = reader()?.into_dimensions().ok()?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return None;
    }
    let rgba = reader()?.decode().ok()?.to_rgba8();
    Some(Handle::from_rgba(width, height, rgba.into_raw()))
}
