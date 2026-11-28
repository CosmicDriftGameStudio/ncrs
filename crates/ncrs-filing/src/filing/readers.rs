//! What other parts of the app read from the index without owning it.

use super::*;

/// Reads the counts of the automatic filing. Meant for a blocking thread: the
/// intake may hold the index for as long as it hashes a large file.
pub struct HermesCountsReader {
    slot: IndexSlot,
}

impl fmt::Debug for HermesCountsReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HermesCountsReader").finish_non_exhaustive()
    }
}

impl HermesCountsReader {
    pub fn read(self) -> Result<HermesCounts, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        index.hermes_counts().map_err(|err| err.to_string())
    }
}

/// The latest batches that moved files, with what they moved, read on a
/// blocking thread like [`HermesCountsReader`].
pub struct ActivityReader {
    slot: IndexSlot,
}

impl fmt::Debug for ActivityReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActivityReader").finish_non_exhaustive()
    }
}

/// One run that moved files: what started it, when it ended and what it
/// moved, from where to where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityBatch {
    pub kind: ncrs_index::BatchKind,
    /// Unix seconds; the start when the run did not end.
    pub at: i64,
    pub undone: bool,
    pub moves: Vec<(PathBuf, PathBuf)>,
}

impl ActivityReader {
    /// The latest `runs` runs, newest first; a run of several batches is one.
    pub fn read(self, runs: usize) -> Result<Vec<ActivityBatch>, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        let mut fetched = runs.saturating_add(1);
        loop {
            let recent = index
                .recent_batches(fetched)
                .map_err(|err| err.to_string())?;
            let is_everything = recent.len() < fetched;
            let mut grouped = grouped_by_run(recent);
            // A run more than asked for: the last one shown is not cut off.
            if is_everything || grouped.len() > runs {
                grouped.truncate(runs);
                return Ok(grouped);
            }
            fetched = fetched.saturating_mul(2);
        }
    }
}

fn grouped_by_run(
    recent: Vec<(ncrs_index::BatchInfo, Vec<ncrs_index::JournalItem>)>,
) -> Vec<ActivityBatch> {
    let mut grouped: Vec<(Option<ncrs_index::BatchId>, ActivityBatch)> = Vec::new();
    for (info, items) in recent {
        let at = info.finished_at.unwrap_or(info.started_at);
        let undone = info.undone_at.is_some();
        let moves = items.into_iter().map(|item| (item.from, item.to));
        let same_run = grouped
            .iter_mut()
            .find(|(run, _)| run.is_some() && *run == info.run);
        if let Some((_, activity)) = same_run {
            activity.at = activity.at.max(at);
            activity.undone &= undone;
            activity.moves.extend(moves);
        } else {
            let activity = ActivityBatch {
                kind: info.kind,
                at,
                undone,
                moves: moves.collect(),
            };
            grouped.push((info.run, activity));
        }
    }
    grouped.into_iter().map(|(_, activity)| activity).collect()
}

/// Reads what one panel's Hermes column needs, on a blocking thread like
/// [`HermesCountsReader`].
pub struct ColumnReader {
    slot: IndexSlot,
}

impl fmt::Debug for ColumnReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ColumnReader").finish_non_exhaustive()
    }
}

impl ColumnReader {
    pub fn read(self, request: &ColumnRequest) -> Result<ColumnReading, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        read_column(index, request).map_err(|err| err.to_string())
    }
}

pub use ncrs_core::{FoundDocument, TextSource};

/// The index does not store how a text was read, so this follows the file
/// type: a scanned PDF, which was read by OCR, counts as `Pdf`.
pub(in crate::filing) fn text_source_of_file(path: &Path) -> TextSource {
    if ncrs_intake::is_image_file(path) {
        TextSource::Ocr
    } else if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    {
        TextSource::Pdf
    } else {
        TextSource::Text
    }
}

/// Looks documents up by their text, on a blocking thread like
/// [`ColumnReader`].
pub struct DocumentFinder {
    slot: IndexSlot,
}

impl fmt::Debug for DocumentFinder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocumentFinder").finish_non_exhaustive()
    }
}

impl DocumentFinder {
    /// The documents whose text has all `words`, the last one as a beginning,
    /// best match first. A document whose file is gone is left out.
    pub fn find(&self, words: &str, limit: usize) -> Result<Vec<FoundDocument>, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        let ids = index
            .search_text_prefix(words, limit)
            .map_err(|err| err.to_string())?;
        let mut found = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(document) = index.document(id).map_err(|err| err.to_string())? else {
                continue;
            };
            if document.missing_since.is_none() {
                found.push(FoundDocument {
                    read_by: text_source_of_file(&document.path),
                    path: document.path,
                });
            }
        }
        Ok(found)
    }
}

/// Finds the files that "process again" stands for, on a blocking thread like
/// [`ColumnReader`].
pub struct ProcessAgainFinder {
    slot: IndexSlot,
}

impl fmt::Debug for ProcessAgainFinder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProcessAgainFinder").finish_non_exhaustive()
    }
}

impl ProcessAgainFinder {
    /// The documents the index holds no text for, present and not excluded.
    pub fn without_text(self) -> Result<Vec<PathBuf>, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        index
            .documents_without_text()
            .map_err(|err| err.to_string())
    }

    /// A folder stands for the documents below it, a file for itself (also
    /// when the index does not know it yet). Excluded ones are left out; no
    /// path comes twice.
    pub fn find(self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        let mut found: Vec<PathBuf> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for path in paths {
            let candidates = if path.is_dir() {
                index
                    .documents_under(path)
                    .map_err(|err| err.to_string())?
                    .into_iter()
                    .map(|(_, document_path)| document_path)
                    .collect()
            } else {
                vec![path.clone()]
            };
            for candidate in candidates {
                if seen.contains(&candidate) {
                    continue;
                }
                if index
                    .is_excluded(&candidate)
                    .map_err(|err| err.to_string())?
                {
                    continue;
                }
                seen.insert(candidate.clone());
                found.push(candidate);
            }
        }
        Ok(found)
    }
}

impl FilingModule {
    /// Like [`Self::hermes_counts_reader`]: looks at the phase only.
    pub fn activity_reader(&self) -> Option<ActivityReader> {
        match self.phase {
            Phase::Ready => Some(ActivityReader {
                slot: Arc::clone(&self.index),
            }),
            _ => None,
        }
    }

    /// Only looks at the phase and never at the index, so it is safe on the UI
    /// thread; `read` then runs elsewhere.
    pub fn hermes_counts_reader(&self) -> Option<HermesCountsReader> {
        match self.phase {
            Phase::Ready => Some(HermesCountsReader {
                slot: Arc::clone(&self.index),
            }),
            _ => None,
        }
    }

    /// Like [`Self::hermes_counts_reader`]: looks at the phase only.
    pub fn column_reader(&self) -> Option<ColumnReader> {
        match self.phase {
            Phase::Ready => Some(ColumnReader {
                slot: Arc::clone(&self.index),
            }),
            _ => None,
        }
    }

    /// Like [`Self::column_reader`]: looks at the phase only.
    pub fn document_finder(&self) -> Option<DocumentFinder> {
        match self.phase {
            Phase::Ready => Some(DocumentFinder {
                slot: Arc::clone(&self.index),
            }),
            _ => None,
        }
    }

    /// Like [`Self::column_reader`]: looks at the phase only.
    pub fn process_again_finder(&self) -> Option<ProcessAgainFinder> {
        match self.phase {
            Phase::Ready => Some(ProcessAgainFinder {
                slot: Arc::clone(&self.index),
            }),
            _ => None,
        }
    }
}

/// Looks up what the index knows about the files that have a note, on a
/// blocking thread like [`ColumnReader`].
pub struct NoteLinkFinder {
    slot: IndexSlot,
}

impl fmt::Debug for NoteLinkFinder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NoteLinkFinder").finish_non_exhaustive()
    }
}

impl NoteLinkFinder {
    /// For each note link, where its file is now, in the same order. The
    /// stored id is trusted only when the document it names still has the
    /// stored path or hash (an index started over hands out the numbers
    /// again); then a file with the stored hash wins over the stored path, so a
    /// moved file is found again. A note from before hashes were stored trusts
    /// the id when the document lies at the stored path or that path is gone.
    /// A file the index does not know keeps what it had.
    pub fn resolve(self, links: &[NoteLink]) -> Result<Vec<NoteLink>, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        links
            .iter()
            .map(|link| resolve_link(index, link).map_err(|err| err.to_string()))
            .collect()
    }
}

fn resolve_link(index: &Index, link: &NoteLink) -> Result<NoteLink, IndexError> {
    let present = |document: Option<Document>| document.filter(|d| d.missing_since.is_none());
    let by_id = match link.document {
        Some(id) => present(index.document(ncrs_index::DocumentId::from_number(id))?),
        None => None,
    };
    let trusted = by_id.filter(|document| {
        document.path == link.file
            || match &link.hash {
                Some(hash) => hash_hex(&document.hash) == *hash,
                None => !link.file.exists(),
            }
    });
    let by_hash = match (&trusted, &link.hash) {
        (None, Some(hash)) => match parse_hash(hash) {
            Some(parsed) => present(index.document_by_hash(&parsed)?),
            None => None,
        },
        _ => None,
    };
    let found = match trusted.or(by_hash) {
        Some(document) => Some(document),
        None => index.document_by_path(&link.file)?,
    };
    Ok(match found {
        Some(document) => NoteLink {
            document: Some(document.id.number()),
            hash: Some(hash_hex(&document.hash)),
            file: document.path,
        },
        None => link.clone(),
    })
}

fn hash_hex(hash: &ContentHash) -> String {
    hash.0.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parse_hash(hex: &str) -> Option<ContentHash> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out: [u8; 32] = [0; 32];
    for (slot, pair) in out.iter_mut().zip(bytes.chunks(2)) {
        let text = std::str::from_utf8(pair).ok()?;
        *slot = u8::from_str_radix(text, 16).ok()?;
    }
    Some(ContentHash(out))
}

impl FilingModule {
    /// Like [`Self::process_again_finder`]: looks at the phase only.
    pub fn note_link_finder(&self) -> Option<NoteLinkFinder> {
        match self.phase {
            Phase::Ready => Some(NoteLinkFinder {
                slot: Arc::clone(&self.index),
            }),
            _ => None,
        }
    }
}

/// The newest mail a file was an attachment of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMail {
    /// The name of the sender, or the address when the header has no name.
    pub sender: String,
    pub sent_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Looks up which mail a file came from, on a blocking thread like
/// [`ColumnReader`].
pub struct FileMailFinder {
    slot: IndexSlot,
}

impl fmt::Debug for FileMailFinder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileMailFinder").finish_non_exhaustive()
    }
}

impl FileMailFinder {
    /// `None` when the index does not know the file or no mail it came from.
    pub fn of(self, path: &Path) -> Result<Option<FileMail>, String> {
        let guard = lock(&self.slot);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        let Some(document) = index
            .document_by_path(path)
            .map_err(|err| err.to_string())?
            .filter(|document| document.missing_since.is_none())
        else {
            return Ok(None);
        };
        let mails = index
            .mails_for_file(document.id)
            .map_err(|err| err.to_string())?;
        Ok(mails.into_iter().next_back().map(|mail| FileMail {
            sender: sender_name(&mail.sender),
            sent_at: mail.sent_at,
        }))
    }
}

/// `Name <address>` shows as `Name`; a bare address stays as it is.
fn sender_name(header: &str) -> String {
    let name = header
        .split('<')
        .next()
        .unwrap_or(header)
        .trim()
        .trim_matches('"')
        .trim();
    if name.is_empty() {
        header.trim().trim_matches(['<', '>']).to_owned()
    } else {
        name.to_owned()
    }
}

impl FilingModule {
    /// Like [`Self::note_link_finder`]: looks at the phase only.
    pub fn file_mail_finder(&self) -> Option<FileMailFinder> {
        match self.phase {
            Phase::Ready => Some(FileMailFinder {
                slot: Arc::clone(&self.index),
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod sender_name_tests {
    use super::sender_name;

    #[test]
    fn the_name_is_shown_without_the_address() {
        assert_eq!(
            sender_name("Stadtwerke Nord <rechnung@stadtwerke-nord.example>"),
            "Stadtwerke Nord"
        );
        assert_eq!(sender_name("\"Lange, Büro\" <a@b.example>"), "Lange, Büro");
    }

    #[test]
    fn a_bare_address_stays() {
        assert_eq!(sender_name("<a@b.example>"), "a@b.example");
        assert_eq!(sender_name("a@b.example"), "a@b.example");
    }
}
