//! The mark that says a file came from the internet: the `Zone.Identifier`
//! stream on Windows (Word, Excel and SmartScreen go by it), the
//! `com.apple.quarantine` attribute on macOS (Gatekeeper). A copy or an unpacked
//! file that does not carry it opens without the warning its original had, so
//! every path that places a file from another file uses this one helper.

use std::io;
use std::path::Path;

use crate::transfer::{Progress, SkipKind, Skipped};

#[cfg(any(windows, test))]
const ZONE_STREAM: &str = "Zone.Identifier";

#[cfg(any(windows, test))]
fn zone_stream_of(file: &Path) -> std::path::PathBuf {
    let mut stream = file.as_os_str().to_owned();
    stream.push(":");
    stream.push(ZONE_STREAM);
    stream.into()
}

/// Writes the zone mark of `origin` onto `copy`, unchanged. An origin without
/// a mark, or on a file system that has no streams, leaves the copy as it is.
#[cfg(any(windows, test))]
fn carry_zone_stream(origin: &Path, copy: &Path) -> io::Result<()> {
    let Ok(mark) = std::fs::read(zone_stream_of(origin)) else {
        return Ok(());
    };
    match std::fs::write(zone_stream_of(copy), mark) {
        Err(error) if no_streams(&error) => Ok(()),
        other => other,
    }
}

/// FAT, exFAT and shares without streams refuse the stream name; there the
/// copy cannot carry a mark and nothing reads one.
#[cfg(any(windows, test))]
fn no_streams(error: &io::Error) -> bool {
    const ERROR_NOT_SUPPORTED: i32 = 50;
    const ERROR_INVALID_NAME: i32 = 123;
    matches!(
        error.raw_os_error(),
        Some(ERROR_NOT_SUPPORTED | ERROR_INVALID_NAME)
    )
}

/// Whether a mark ended up on the file. A volume that takes no attributes, or
/// refuses this one (a Cryptomator or FUSE drive answers EPERM), cannot carry
/// it and nothing there reads it: the copy goes on and the caller reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkOutcome {
    Placed,
    Refused,
}

/// `NOTSUP` says the volume has no attributes at all. `PERM` and `ACCESS` count as a refusal only
/// on a FUSE or FSKit volume (Cryptomator and the like): on any other volume they are an ACL, a
/// sandbox or a permission problem, and a download must not land without its quarantine then.
#[cfg(target_os = "macos")]
fn refuses_attributes(error: rustix::io::Errno, volume_type: &str) -> bool {
    use rustix::io::Errno;
    match error {
        Errno::NOTSUP => true,
        Errno::PERM | Errno::ACCESS => {
            let lowered = volume_type.to_ascii_lowercase();
            lowered.contains("fuse") || lowered.contains("fskit")
        }
        _ => false,
    }
}

/// The file system type the volume of `file` reports (`apfs`, `macfuse`, ...); empty when unknown.
#[cfg(target_os = "macos")]
fn volume_type_of(file: &Path) -> String {
    rustix::fs::statfs(file)
        .map(|found| {
            found
                .f_fstypename
                .iter()
                .take_while(|byte| **byte != 0)
                .map(|byte| char::from(byte.cast_unsigned()))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn carry_quarantine(origin: &Path, copy: &Path) -> io::Result<MarkOutcome> {
    use rustix::fs::{lgetxattr, lgetxattr_query, lsetxattr, XattrFlags};
    use rustix::io::Errno;
    const NAME: &str = "com.apple.quarantine";
    let len = match lgetxattr_query(origin, NAME) {
        Ok(len) => len,
        Err(Errno::NOATTR | Errno::NOTSUP) => return Ok(MarkOutcome::Placed),
        Err(other) => return Err(other.into()),
    };
    let mut value = vec![0; len];
    let got = lgetxattr(origin, NAME, &mut value)?;
    match lsetxattr(
        copy,
        NAME,
        value.get(..got).unwrap_or_default(),
        XattrFlags::empty(),
    ) {
        Ok(()) => Ok(MarkOutcome::Placed),
        Err(error) if refuses_attributes(error, &volume_type_of(copy)) => Ok(MarkOutcome::Refused),
        Err(other) => Err(other.into()),
    }
}

/// The content of the zone stream for a file that came from `source_url`:
/// zone 3 is "the internet", whatever server it was.
#[cfg(any(windows, test))]
fn zone_text_for(source_url: &str) -> String {
    format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={source_url}\r\n")
}

#[cfg(target_os = "macos")]
fn put_quarantine(file: &Path) -> io::Result<MarkOutcome> {
    use rustix::fs::{lsetxattr, XattrFlags};
    // Flags 0081: downloaded, still to be approved on the first open.
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let value = format!("0081;{seconds:x};ncrs;");
    match lsetxattr(
        file,
        "com.apple.quarantine",
        value.as_bytes(),
        XattrFlags::empty(),
    ) {
        Ok(()) => Ok(MarkOutcome::Placed),
        Err(error) if refuses_attributes(error, &volume_type_of(file)) => Ok(MarkOutcome::Refused),
        Err(other) => Err(other.into()),
    }
}

/// Marks `file`, fetched from `source_url` (host and path, never a login), as
/// coming from another computer. A mark that cannot be put on it is an error,
/// unless the volume refuses it (`MarkOutcome::Refused`).
/// Linux has no such mark, and nothing is done there.
pub fn mark_downloaded(file: &Path, source_url: &str) -> io::Result<MarkOutcome> {
    #[cfg(windows)]
    match std::fs::write(zone_stream_of(file), zone_text_for(source_url)) {
        Err(error) if !no_streams(&error) => return Err(error),
        _ => {}
    }
    #[cfg(target_os = "macos")]
    {
        let _ = source_url;
        put_quarantine(file)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (file, source_url);
        Ok(MarkOutcome::Placed)
    }
}

/// Puts the origin mark of `origin` on `copy`. A mark that cannot be put on
/// the copy is an error, except on a volume that refuses attributes: there the
/// copy stays unmarked, as on a volume without them, and `Refused` is returned
/// for the caller to report. Linux has no such mark, and nothing is done there.
pub fn origin_mark(origin: &Path, copy: &Path) -> io::Result<MarkOutcome> {
    #[cfg(windows)]
    carry_zone_stream(origin, copy)?;
    #[cfg(target_os = "macos")]
    {
        carry_quarantine(origin, copy)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (origin, copy);
        Ok(MarkOutcome::Placed)
    }
}

/// Tells the run that `path` is left without its origin mark: a drive that refuses attributes
/// (a locked vault, a FUSE volume) takes the file but not the mark, and the user decides what
/// to do with an unmarked download.
pub fn report_refused_mark<P: Progress>(progress: &mut P, path: &Path, outcome: MarkOutcome) {
    if outcome == MarkOutcome::Refused {
        progress.skipped(Skipped {
            path: path.to_path_buf(),
            kind: SkipKind::Attributes,
            detail: "com.apple.quarantine".to_owned(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Collecting(Vec<Skipped>);

    impl Progress for Collecting {
        fn advanced(&mut self, _done: usize, _total: usize) -> io::Result<()> {
            Ok(())
        }

        fn skipped(&mut self, skipped: Skipped) {
            self.0.push(skipped);
        }
    }

    #[test]
    fn only_a_refused_mark_is_reported() {
        let mut progress = Collecting::default();
        report_refused_mark(&mut progress, Path::new("/a"), MarkOutcome::Placed);
        assert!(progress.0.is_empty());
        report_refused_mark(&mut progress, Path::new("/b"), MarkOutcome::Refused);
        assert_eq!(progress.0.len(), 1);
        assert_eq!(progress.0[0].path, Path::new("/b"));
        assert_eq!(progress.0[0].kind, SkipKind::Attributes);
        assert_eq!(progress.0[0].detail, "com.apple.quarantine");
    }

    // Outside Windows the stream is a file with a colon in its name, which is
    // enough to see what is read from where and written to where.
    #[test]
    fn the_zone_mark_of_the_origin_is_written_to_the_copy_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("invoice.zip");
        let copy = dir.path().join("invoice.docm");
        std::fs::write(&copy, "x").unwrap();
        std::fs::write(
            dir.path().join("invoice.zip:Zone.Identifier"),
            "[ZoneTransfer]\r\nZoneId=3\r\n",
        )
        .unwrap();

        carry_zone_stream(&archive, &copy).unwrap();

        assert_eq!(
            std::fs::read_to_string(dir.path().join("invoice.docm:Zone.Identifier")).unwrap(),
            "[ZoneTransfer]\r\nZoneId=3\r\n"
        );
    }

    #[test]
    fn a_file_system_without_streams_is_not_a_failed_copy() {
        assert!(no_streams(&io::Error::from_raw_os_error(123)));
        assert!(no_streams(&io::Error::from_raw_os_error(50)));
        assert!(!no_streams(&io::Error::from_raw_os_error(5)));
    }

    #[test]
    fn an_origin_without_a_mark_leaves_the_copy_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("a.docm");
        std::fs::write(&copy, "x").unwrap();

        carry_zone_stream(&dir.path().join("local.zip"), &copy).unwrap();

        assert!(!dir.path().join("a.docm:Zone.Identifier").exists());
    }

    #[test]
    fn the_zone_text_of_a_download_names_zone_3_and_the_source() {
        assert_eq!(
            zone_text_for("sftp://host/a"),
            "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=sftp://host/a\r\n"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_denied_quarantine_is_only_a_refusal_on_a_fuse_or_fskit_volume() {
        use rustix::io::Errno;
        for denied in [Errno::PERM, Errno::ACCESS] {
            assert!(!refuses_attributes(denied, "apfs"), "{denied:?} on apfs");
            assert!(!refuses_attributes(denied, ""), "{denied:?} on unknown");
            assert!(
                refuses_attributes(denied, "macfuse"),
                "{denied:?} on macfuse"
            );
            assert!(refuses_attributes(denied, "FSKit"), "{denied:?} on fskit");
        }
        assert!(refuses_attributes(Errno::NOTSUP, "apfs"));
        assert!(!refuses_attributes(Errno::IO, "macfuse"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_volume_type_of_a_temp_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        std::fs::write(&file, "x").unwrap();
        let name = volume_type_of(&file);
        assert!(!name.is_empty() && !name.contains("fuse"), "{name}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_quarantine_of_the_origin_is_put_on_the_copy() {
        use rustix::fs::{lgetxattr, lsetxattr, XattrFlags};
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("download.zip");
        let copy = dir.path().join("inside.app");
        std::fs::write(&origin, "x").unwrap();
        std::fs::write(&copy, "x").unwrap();
        let name = "com.apple.quarantine";
        if lsetxattr(&origin, name, b"0081;5f3a;Safari", XattrFlags::empty()).is_err() {
            return;
        }

        origin_mark(&origin, &copy).unwrap();

        let mut value = [0; 64];
        let got = lgetxattr(&copy, name, &mut value[..]).unwrap();
        assert_eq!(value.get(..got), Some(&b"0081;5f3a;Safari"[..]));
    }
}
