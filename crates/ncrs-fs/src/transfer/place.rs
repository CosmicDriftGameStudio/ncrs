//! Putting a source at a target: the conflict rules, merging folders, and the
//! staged copy that keeps a half-written file from ever carrying a real name.

use std::io;
use std::path::{Path, PathBuf};

use super::{partial_prefix, OnConflict, Progress, SkipKind, Skipped, Source};
use crate::origin_mark::{origin_mark, MarkOutcome};
use crate::place_file::{copy_xattrs, rename_no_replace, set_folder_modified};

/// How much of a file is written between two looks at the progress channel.
const CHUNK: usize = 1024 * 1024;

pub(in crate::transfer) fn place<S: Source, P: Progress>(
    source: &Path,
    target: &Path,
    effect: &S,
    progress: &mut P,
    conflict: OnConflict,
) -> io::Result<usize> {
    // `symlink_metadata`, not `exists`: a dangling symlink in the way is still
    // something in the way, and `exists` follows it and says no.
    let mut landing = target.to_path_buf();
    if let Some(existing) = lstat(target)? {
        match conflict {
            OnConflict::Fail => return Err(already_exists(target)),
            OnConflict::Skip => return Ok(0),
            OnConflict::Overwrite => {}
            OnConflict::OverwriteIfNewer => {
                let source_meta = std::fs::symlink_metadata(source)?;
                if !source_meta.is_dir() && !existing.is_dir() && !is_newer(&source_meta, &existing)
                {
                    return Ok(0);
                }
            }
            OnConflict::KeepBoth => landing = crate::flat_names::keep_both_path(target),
        }
    }

    if let Some(parent) = landing.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }

    let mut run = Run {
        effect,
        progress,
        conflict,
        done: 0,
        total: 0,
        left_behind: false,
    };
    run.entry(source, &landing)?;
    // A renamed folder counts as one item inside a merge, so the bar is filled
    // here rather than left short.
    if run.done < run.total {
        run.done = run.total;
        run.progress.advanced(run.done, run.total)?;
    }
    Ok(run.done)
}

struct Run<'a, S, P> {
    effect: &'a S,
    progress: &'a mut P,
    conflict: OnConflict,
    done: usize,
    /// 0 while unknown: a plain rename never needs to count the tree.
    total: usize,
    /// A link that could not be created, or a file that was not newer, stays
    /// in the source of a move.
    left_behind: bool,
}

/// Whether `source` was changed after `existing`. A date one of them does not
/// have is no proof, so the file in the target stays.
fn is_newer(source: &std::fs::Metadata, existing: &std::fs::Metadata) -> bool {
    matches!(
        (source.modified(), existing.modified()),
        (Ok(new), Ok(old)) if new > old
    )
}

impl<S: Source, P: Progress> Run<'_, S, P> {
    /// Puts one entry at `target`. What is already there is replaced when both
    /// are files or links, merged when both are folders, and a file against a
    /// folder is refused: neither side is a replacement for the other.
    fn entry(&mut self, source: &Path, target: &Path) -> io::Result<()> {
        let source_meta = std::fs::symlink_metadata(source)?;
        let replacing = match lstat(target)? {
            Some(existing) if source_meta.is_dir() && existing.is_dir() => {
                return self.merge(source, target);
            }
            Some(existing) if source_meta.is_dir() != existing.is_dir() => {
                // Not `AlreadyExists`: that would offer "overwrite" again for a
                // pair that overwriting can never resolve.
                let kind = if source_meta.is_dir() {
                    io::ErrorKind::NotADirectory
                } else {
                    io::ErrorKind::IsADirectory
                };
                return Err(io::Error::new(
                    kind,
                    format!("{} is in the way", target.display()),
                ));
            }
            Some(existing)
                if self.conflict == OnConflict::OverwriteIfNewer
                    && !is_newer(&source_meta, &existing) =>
            {
                // Counted as done, so the bar still reaches its end.
                self.ensure_total(source)?;
                self.done += 1;
                self.left_behind = true;
                return self.progress.advanced(self.done, self.total);
            }
            Some(_) => true,
            None => false,
        };
        self.progress
            .current(&shown_name(source), source_meta.len());

        if self.effect.removes_source() {
            let moved = if replacing {
                self.effect.relocate_replacing(source, target)?
            } else {
                self.effect.relocate(source, target)?
            };
            if moved {
                // A rename is one step, however large the tree.
                self.done += 1;
                if self.total == 0 {
                    self.total = 1;
                }
                return self.progress.advanced(self.done, self.total);
            }
        }

        self.ensure_total(source)?;
        let Some(staged) = self.claim_partial(source, &source_meta, target)? else {
            // A link that could not be created was reported as skipped and
            // stays where it is.
            self.left_behind = true;
            return Ok(());
        };
        let mut verified = Vec::new();
        let finished = self
            .descend(source, &staged, &source_meta)
            .and_then(|()| {
                if self.effect.removes_source() {
                    verify_copy(source, &staged, &mut verified)
                } else {
                    Ok(())
                }
            })
            .and_then(|()| {
                if replacing {
                    std::fs::rename(&staged, target)
                } else {
                    rename_no_replace(&staged, target)
                }
            });
        if let Err(e) = finished {
            let _best_effort = remove_path(&staged);
            return Err(e);
        }
        if self.effect.removes_source() {
            self.left_behind |= verified
                .iter()
                .any(|item| matches!(item.kind, SeenKind::Dir { kept_links: true }));
            remove_verified(&verified)?;
        }
        Ok(())
    }

    /// A folder onto a folder: every entry of the source is placed into the
    /// target one by one, so nothing that only the target holds is touched.
    fn merge(&mut self, source: &Path, target: &Path) -> io::Result<()> {
        self.ensure_total(source)?;
        self.done += 1;
        self.progress.advanced(self.done, self.total)?;
        for listed in std::fs::read_dir(source)? {
            let entry = listed?;
            self.entry(&entry.path(), &target.join(entry.file_name()))?;
        }
        if self.effect.removes_source() {
            // Not `remove_dir_all`: the folder is empty because everything went
            // out of it, and one that is not must stay.
            match std::fs::remove_dir(source) {
                Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty && self.left_behind => {}
                other => other?,
            }
        }
        Ok(())
    }

    fn ensure_total(&mut self, source: &Path) -> io::Result<()> {
        if self.total == 0 {
            let (items, bytes) = count_items(source, self.progress)?;
            self.total = items;
            self.progress.bytes_known(bytes);
            self.progress.items_known(items);
        }
        Ok(())
    }

    /// Creates the first entry of a copy under a hidden name nobody else holds.
    fn claim_partial(
        &mut self,
        source: &Path,
        meta: &std::fs::Metadata,
        target: &Path,
    ) -> io::Result<Option<PathBuf>> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        loop {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = target.with_file_name(format!(
                "{}{}-{n}",
                partial_prefix(target),
                std::process::id()
            ));
            match create_entry(source, meta, &candidate, self.progress) {
                // `create_entry` also says Ok for a link it had to skip.
                Ok(()) => {
                    return Ok(lstat(&candidate)?.map(|_| candidate));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// Counts the entry just created and walks into it if it is a directory.
    fn descend(
        &mut self,
        source: &Path,
        target: &Path,
        meta: &std::fs::Metadata,
    ) -> io::Result<()> {
        self.done += 1;
        if !meta.is_dir() {
            self.progress.current(&shown_name(source), meta.len());
        }
        // A cancel arrives as an error here and stops the walk.
        self.progress.advanced(self.done, self.total)?;

        if meta.is_dir() {
            for listed in std::fs::read_dir(source)? {
                let entry = listed?;
                let child = target.join(entry.file_name());
                let child_meta = std::fs::symlink_metadata(entry.path())?;
                create_entry(&entry.path(), &child_meta, &child, self.progress)?;
                self.descend(&entry.path(), &child, &child_meta)?;
            }
            finish_dir(source, meta, target, self.progress)?;
        }
        Ok(())
    }
}

fn lstat(path: &Path) -> io::Result<Option<std::fs::Metadata>> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn already_exists(target: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("{} already exists", target.display()),
    )
}

/// What was seen of one source entry when the copy was verified. The source is
/// only removed for what was verified and is still as it was.
struct Seen {
    path: PathBuf,
    kind: SeenKind,
    /// The entry as it was, to tell it from something put in its place.
    #[cfg(unix)]
    stat: rustix::fs::Stat,
    #[cfg(not(unix))]
    len: u64,
    #[cfg(not(unix))]
    modified: Option<std::time::SystemTime>,
}

enum SeenKind {
    /// `kept_links`: a link left out of the copy stays in this folder, so it is not
    /// empty after the move.
    Dir {
        kept_links: bool,
    },
    Link,
    File,
}

impl Seen {
    fn of(path: &Path, kind: SeenKind) -> io::Result<Self> {
        #[cfg(not(unix))]
        let meta = std::fs::symlink_metadata(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            kind,
            #[cfg(unix)]
            stat: rustix::fs::lstat(path)?,
            #[cfg(not(unix))]
            len: meta.len(),
            #[cfg(not(unix))]
            modified: meta.modified().ok(),
        })
    }
}

/// Whether `copy` holds exactly what `source` holds: the same names, the same
/// links and the same bytes in every regular file. Every source entry that
/// passed is added to `seen`, folders before what is in them.
fn verify_copy(source: &Path, copy: &Path, seen: &mut Vec<Seen>) -> io::Result<()> {
    let differs = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the copy of {} differs from the original", source.display()),
        )
    };
    let from = std::fs::symlink_metadata(source)?;
    let to = std::fs::symlink_metadata(copy)?;
    if from.is_dir() {
        if !to.is_dir() {
            return Err(differs());
        }
        let names = |dir: &Path| -> io::Result<Vec<std::ffi::OsString>> {
            let mut names = std::fs::read_dir(dir)?
                .map(|entry| entry.map(|found| found.file_name()))
                .collect::<io::Result<Vec<_>>>()?;
            names.sort();
            Ok(names)
        };
        let copied = names(copy)?;
        // Without the right to create links, a link was left out and reported;
        // it stays in the source and is not verified.
        let left_out = |name: &std::ffi::OsString| {
            cfg!(windows)
                && !copied.contains(name)
                && std::fs::symlink_metadata(source.join(name))
                    .is_ok_and(|meta| meta.file_type().is_symlink())
        };
        let source_names = names(source)?;
        let listed: Vec<_> = source_names
            .iter()
            .filter(|name| !left_out(name))
            .cloned()
            .collect();
        if listed != copied {
            return Err(differs());
        }
        let own_links_left = listed.len() != source_names.len();
        let at = seen.len();
        seen.push(Seen::of(source, SeenKind::Dir { kept_links: false })?);
        for name in listed {
            verify_copy(&source.join(&name), &copy.join(&name), seen)?;
        }
        let below_kept = seen
            .iter()
            .skip(at + 1)
            .any(|item| matches!(item.kind, SeenKind::Dir { kept_links: true }));
        if let Some(dir) = seen.get_mut(at) {
            dir.kind = SeenKind::Dir {
                kept_links: own_links_left || below_kept,
            };
        }
        Ok(())
    } else if from.file_type().is_symlink() {
        if to.file_type().is_symlink() && std::fs::read_link(source)? == std::fs::read_link(copy)? {
            seen.push(Seen::of(source, SeenKind::Link)?);
            Ok(())
        } else {
            Err(differs())
        }
    } else if to.is_file() && from.len() == to.len() && same_files(source, copy)? {
        seen.push(Seen::of(source, SeenKind::File)?);
        Ok(())
    } else {
        Err(differs())
    }
}

/// Removes the source entries that were verified, children before their
/// folder. Whatever appeared or changed in the source since the verification is
/// not in the copy, so it stays, and the move says so.
fn remove_verified(seen: &[Seen]) -> io::Result<()> {
    let mut left: Option<&Path> = None;
    // The first entry is the source itself; everything below it is reached
    // from its parent without following a link.
    let base = seen.first().and_then(|root| root.path.parent());
    for item in seen.iter().rev() {
        if !remove_entry(item, base)? && left.is_none() {
            left = Some(&item.path);
        }
    }
    match left {
        None => Ok(()),
        Some(path) => Err(io::Error::other(format!(
            "{} changed while it was moved; what changed was left where it was",
            path.display()
        ))),
    }
}

/// Removes one verified entry if it is still the one that was verified and
/// returns whether it is gone. The folders on the way are opened one by one
/// without following links, so a folder swapped for a link meanwhile cannot
/// steer the removal to somewhere else.
#[cfg(unix)]
fn remove_entry(item: &Seen, base: Option<&Path>) -> io::Result<bool> {
    use rustix::fs::{openat, statat, unlinkat, AtFlags, FileType, Mode, OFlags};
    use rustix::io::Errno;
    use std::path::Component;

    let (Some(root), Some(name)) = (base, item.path.file_name()) else {
        return Ok(false);
    };
    let Some(parents) = item
        .path
        .parent()
        .and_then(|dir| dir.strip_prefix(root).ok())
    else {
        return Ok(false);
    };
    let reading = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let walked = (|| {
        let mut dir = rustix::fs::open(root, reading, Mode::empty())?;
        for part in parents.components() {
            if let Component::Normal(step) = part {
                dir = openat(&dir, step, reading | OFlags::NOFOLLOW, Mode::empty())?;
            }
        }
        let now = statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let then = &item.stat;
        let kind = FileType::from_raw_mode(now.st_mode);
        let same = now.st_dev == then.st_dev
            && now.st_ino == then.st_ino
            && match item.kind {
                SeenKind::Dir { .. } => kind.is_dir(),
                SeenKind::Link => kind.is_symlink(),
                SeenKind::File => {
                    kind.is_file()
                        && now.st_size == then.st_size
                        && now.st_mtime == then.st_mtime
                        && now.st_mtime_nsec == then.st_mtime_nsec
                }
            };
        if !same {
            return Ok(false);
        }
        let flags = if matches!(item.kind, SeenKind::Dir { .. }) {
            AtFlags::REMOVEDIR
        } else {
            AtFlags::empty()
        };
        unlinkat(&dir, name, flags).map(|()| true)
    })();
    match walked {
        Ok(gone) => Ok(gone),
        // Gone already.
        Err(Errno::NOENT) => Ok(true),
        // A folder with something new in it, or one that became a link or a
        // file: left where it is.
        Err(Errno::NOTEMPTY | Errno::EXIST | Errno::LOOP | Errno::NOTDIR) => Ok(false),
        Err(other) => Err(other.into()),
    }
}

/// Whether every folder between `base` (not checked itself) and the parent of
/// `path` is a real folder: not a link and, on Windows, not a junction or other
/// reparse point. Without handles opened folder by folder, this is the check
/// right before the removal that keeps a folder swapped for a link from
/// steering it elsewhere.
#[cfg(any(not(unix), test))]
fn ancestors_are_plain_dirs(base: &Path, path: &Path) -> bool {
    let Some(between) = path
        .parent()
        .and_then(|parent| parent.strip_prefix(base).ok())
    else {
        return false;
    };
    let mut current = base.to_path_buf();
    for part in between.components() {
        current.push(part);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.is_dir() && !is_reparse_point(&meta) => {}
            _ => return false,
        }
    }
    true
}

#[cfg(all(windows, any(not(unix), test)))]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(all(not(windows), any(not(unix), test)))]
fn is_reparse_point(_meta: &std::fs::Metadata) -> bool {
    false
}

#[cfg(not(unix))]
fn remove_entry(item: &Seen, base: Option<&Path>) -> io::Result<bool> {
    let Some(root) = base else {
        return Ok(false);
    };
    if !ancestors_are_plain_dirs(root, &item.path) {
        return match std::fs::symlink_metadata(&item.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
            _ => Ok(false),
        };
    }
    match (&item.kind, std::fs::symlink_metadata(&item.path)) {
        (_, Err(e)) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        (_, Err(e)) => Err(e),
        (SeenKind::Dir { kept_links }, Ok(meta)) if meta.is_dir() => {
            match std::fs::remove_dir(&item.path) {
                Ok(()) => Ok(true),
                Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(*kept_links),
                Err(e) => Err(e),
            }
        }
        (SeenKind::Link, Ok(meta)) if meta.file_type().is_symlink() => {
            std::fs::remove_file(&item.path).map(|()| true)
        }
        (SeenKind::File, Ok(meta))
            if meta.is_file()
                && meta.len() == item.len
                && meta.modified().ok() == item.modified =>
        {
            std::fs::remove_file(&item.path).map(|()| true)
        }
        _ => Ok(false),
    }
}

/// Whether two readers hold the same bytes; `keep_going` is asked before each
/// block, an `Err` from it ends the read with that error.
pub fn same_bytes(
    left: &mut impl io::Read,
    right: &mut impl io::Read,
    mut keep_going: impl FnMut() -> io::Result<()>,
) -> io::Result<bool> {
    const BLOCK: usize = 64 * 1024;
    fn fill(reader: &mut impl io::Read, buffer: &mut [u8]) -> io::Result<usize> {
        let mut held = 0;
        while let Some(room) = buffer.get_mut(held..).filter(|room| !room.is_empty()) {
            let read = reader.read(room)?;
            if read == 0 {
                break;
            }
            held += read;
        }
        Ok(held)
    }
    let mut left_block: Vec<u8> = vec![0; BLOCK];
    let mut right_block: Vec<u8> = vec![0; BLOCK];
    loop {
        keep_going()?;
        let left_held = fill(left, &mut left_block)?;
        let right_held = fill(right, &mut right_block)?;
        if left_block.get(..left_held) != right_block.get(..right_held) {
            return Ok(false);
        }
        if left_held < BLOCK {
            return Ok(true);
        }
    }
}

fn same_files(left: &Path, right: &Path) -> io::Result<bool> {
    same_bytes(
        &mut io::BufReader::new(std::fs::File::open(left)?),
        &mut io::BufReader::new(std::fs::File::open(right)?),
        || Ok(()),
    )
}

fn remove_path(path: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// How many items a directory holds, including the directories themselves.
/// A file counts as one. The bytes are those of regular files; a link has none.
pub fn count_items<P: Progress>(path: &Path, progress: &mut P) -> io::Result<(usize, u64)> {
    progress.keep_going()?;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok((0, 0));
    };
    if !meta.is_dir() {
        return Ok((1, if meta.is_file() { meta.len() } else { 0 }));
    }
    // This directory counts too, the same way the walk counts it — otherwise
    // the total is short by one per level and the bar never fills.
    let Ok(entries) = std::fs::read_dir(path) else {
        return Ok((1, 0));
    };
    let (mut total, mut bytes) = (1, 0);
    for entry in entries.filter_map(Result::ok) {
        let (items, size) = count_items(&entry.path(), progress)?;
        total += items;
        bytes += size;
    }
    Ok((total, bytes))
}

/// The last two parts of a path: the folder a file is in and its name.
fn shown_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match path
        .parent()
        .and_then(Path::file_name)
        .map(|folder| folder.to_string_lossy())
    {
        Some(folder) => format!("{folder}/{name}"),
        None => name.into_owned(),
    }
}

/// Makes one new entry at `target`, failing if the name is already taken.
pub(in crate::transfer) fn create_entry<P: Progress>(
    source: &Path,
    meta: &std::fs::Metadata,
    target: &Path,
    progress: &mut P,
) -> io::Result<()> {
    if meta.is_dir() {
        std::fs::create_dir(target)
    } else if meta.file_type().is_symlink() {
        // A symlink is copied as a symlink, not followed: following it would
        // copy whatever it points at, possibly outside the tree the user marked.
        let link = std::fs::read_link(source)?;
        match symlink(source, &link, target) {
            Err(e) if link_not_permitted(&e) => {
                progress.skipped(Skipped {
                    path: source.to_path_buf(),
                    kind: SkipKind::Link,
                    detail: e.to_string(),
                });
                Ok(())
            }
            other => other,
        }
    } else {
        refuse_special_file(meta)?;
        let mut from = open_regular(source)?;
        // `create_new`, not `fs::copy`: copy opens an existing path and writes
        // through whatever is there, including a symlink. Private while it is
        // filled; the original's permissions come with the last step.
        let mut to = create_private(target)?;
        let filled = copy_in_chunks(&mut from, &mut to, progress).and_then(|()| {
            copy_attributes_and_mark(progress, source, target)?;
            // The copy keeps the date of the original, as in the Finder: a
            // folder comparison after a sync must not find every copy newer.
            if let Ok(modified) = meta.modified() {
                to.set_modified(modified)?;
            }
            to.set_permissions(copied_permissions(meta))
        });
        if filled.is_err() {
            // The name was created just now by this call, so it is ours to remove.
            let _best_effort = std::fs::remove_file(target);
        }
        filled
    }
}

fn create_private(target: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600)
    };
    options.open(target)
}

/// Opens the source for reading without following a link that replaced it
/// since the listing, and refuses anything that is not a regular file by the
/// handle itself, so a swap for a FIFO cannot block the job.
fn open_regular(source: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        // FILE_FLAG_OPEN_REPARSE_POINT: a link that replaced the file opens as
        // the link itself, which the check below refuses.
        options.custom_flags(0x0020_0000)
    };
    let file = options.open(source)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    Ok(file)
}

fn copy_in_chunks<P: Progress>(
    from: &mut std::fs::File,
    to: &mut std::fs::File,
    progress: &mut P,
) -> io::Result<()> {
    use io::{Read as _, Write as _};
    let mut buffer = vec![0; CHUNK];
    loop {
        progress.keep_going()?;
        let read = match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        to.write_all(buffer.get(..read).unwrap_or_default())?;
        crate::flush::keep_pace(to, read as u64)?;
        progress.wrote(read as u64)?;
    }
}

/// A finished folder gets what the original had: attributes, date and
/// permissions. Last, because the date changes with every entry added and a
/// read-only folder cannot be filled. A folder that cannot take them is still
/// a complete copy.
fn finish_dir<P: Progress>(
    source: &Path,
    meta: &std::fs::Metadata,
    target: &Path,
    progress: &mut P,
) -> io::Result<()> {
    copy_attributes_and_mark(progress, source, target)?;
    if let Ok(modified) = meta.modified() {
        let _skipped = set_folder_modified(target, modified);
    }
    let _skipped = std::fs::set_permissions(target, copied_permissions(meta));
    Ok(())
}

/// The attribute copy already tries the quarantine; a refusal of it is
/// reported once, whichever of the two steps saw it first.
pub(in crate::transfer) fn copy_attributes_and_mark<P: Progress>(
    progress: &mut P,
    source: &Path,
    target: &Path,
) -> io::Result<()> {
    const QUARANTINE: &str = "com.apple.quarantine";
    let mut refused = copy_xattrs(source, target);
    let outcome = origin_mark(source, target);
    if outcome
        .as_ref()
        .is_ok_and(|mark| *mark == MarkOutcome::Refused)
        && !refused.iter().any(|name| name == QUARANTINE)
    {
        refused.push(QUARANTINE.to_owned());
    }
    report_refused(progress, source, refused);
    outcome.map(|_placed_or_refused| ())
}

fn report_refused<P: Progress>(progress: &mut P, path: &Path, refused: Vec<String>) {
    if !refused.is_empty() {
        progress.skipped(Skipped {
            path: path.to_path_buf(),
            kind: SkipKind::Attributes,
            detail: refused.join(", "),
        });
    }
}

/// Windows creates a link only with a privilege or in developer mode
/// (ERROR_PRIVILEGE_NOT_HELD); without it the link is left out and reported.
fn link_not_permitted(error: &io::Error) -> bool {
    cfg!(windows) && error.raw_os_error() == Some(1314)
}

/// A FIFO would block the job forever when opened for reading, and sockets and
/// devices are not data to copy.
fn refuse_special_file(meta: &std::fs::Metadata) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt as _;
        let kind = meta.file_type();
        if kind.is_fifo() || kind.is_socket() || kind.is_block_device() || kind.is_char_device() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a regular file (FIFO, socket or device)",
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = meta;
    Ok(())
}

/// The source's permissions for the copy. On Unix without setuid, setgid and
/// sticky: a copy must not hand a privilege bit to a file the user did not
/// mark as such.
fn copied_permissions(meta: &std::fs::Metadata) -> std::fs::Permissions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::Permissions::from_mode(meta.permissions().mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        meta.permissions()
    }
}

/// Creates `link` as a symlink to `original`, the target `source` points at.
///
/// Never copies what the link points at: a refused link is an error, because
/// following it could pull in files from outside the tree the user marked.
fn symlink(source: &Path, original: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let _ = source;
        std::os::unix::fs::symlink(original, link)
    }
    #[cfg(windows)]
    {
        // Windows has two kinds of link. A relative target is relative to the
        // directory the original link sits in, so that is where it is resolved
        // to find out which kind it is.
        let resolved = if original.is_absolute() {
            original.to_path_buf()
        } else {
            source
                .parent()
                .map(|dir| dir.join(original))
                .unwrap_or_else(|| original.to_path_buf())
        };
        if resolved.is_dir() {
            std::os::windows::fs::symlink_dir(original, link)
        } else {
            std::os::windows::fs::symlink_file(original, link)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(dir: &Path) -> (PathBuf, PathBuf) {
        let (source, copy) = (dir.join("src"), dir.join("copy"));
        for root in [&source, &copy] {
            std::fs::create_dir_all(root.join("sub")).unwrap();
            std::fs::write(root.join("a.txt"), "a").unwrap();
            std::fs::write(root.join("sub/b.txt"), "b").unwrap();
        }
        (source, copy)
    }

    #[test]
    fn a_verified_tree_is_removed_completely() {
        let dir = tempfile::tempdir().unwrap();
        let (source, copy) = pair(dir.path());
        let mut seen = Vec::new();
        verify_copy(&source, &copy, &mut seen).unwrap();

        remove_verified(&seen).unwrap();

        assert!(!source.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_swapped_for_a_link_after_the_verification_costs_nothing_outside() {
        let dir = tempfile::tempdir().unwrap();
        let (source, copy) = pair(dir.path());
        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("b.txt"), "b").unwrap();
        let mut seen = Vec::new();
        verify_copy(&source, &copy, &mut seen).unwrap();
        std::fs::rename(source.join("sub"), dir.path().join("moved-away")).unwrap();
        std::os::unix::fs::symlink(&outside, source.join("sub")).unwrap();

        let result = remove_verified(&seen);

        assert!(
            result.is_err(),
            "what was swapped in is reported as changed"
        );
        assert_eq!(std::fs::read(outside.join("b.txt")).unwrap(), b"b");
        assert!(source.join("sub").is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_as_a_folder_on_the_way_is_not_a_plain_folder() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base");
        std::fs::create_dir_all(base.join("real/inner")).unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("link")).unwrap();

        assert!(ancestors_are_plain_dirs(
            &base,
            &base.join("real/inner/a.txt")
        ));
        assert!(!ancestors_are_plain_dirs(
            &base,
            &base.join("link/inner/a.txt")
        ));
        assert!(!ancestors_are_plain_dirs(
            &base,
            &base.join("missing/a.txt")
        ));
    }

    #[test]
    fn what_appeared_or_changed_after_the_verification_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (source, copy) = pair(dir.path());
        let mut seen = Vec::new();
        verify_copy(&source, &copy, &mut seen).unwrap();
        std::fs::write(source.join("new.txt"), "arrived meanwhile").unwrap();
        std::fs::write(source.join("sub/b.txt"), "grown meanwhile").unwrap();

        let error = remove_verified(&seen).unwrap_err();

        assert!(error.to_string().contains("changed while it was moved"));
        assert_eq!(
            std::fs::read(source.join("new.txt")).unwrap(),
            b"arrived meanwhile"
        );
        assert_eq!(
            std::fs::read(source.join("sub/b.txt")).unwrap(),
            b"grown meanwhile"
        );
        assert!(!source.join("a.txt").exists(), "the verified file is gone");
    }
}
