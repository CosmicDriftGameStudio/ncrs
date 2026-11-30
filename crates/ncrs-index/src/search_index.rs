use std::path::{Path, PathBuf};

use crate::{
    DocumentFields, DocumentId, MailHit, MailOrigin, MailQuery, QueryHit, QuerySpec, SavedQueryId,
};

/// What the index knows of where a file came from and whether Hermes put it
/// where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileProvenance {
    pub path: PathBuf,
    pub from_mail: Option<MailOrigin>,
    pub filed: bool,
}

/// The questions the search asks the document index. Runs on a blocking
/// thread, so it may take its time.
pub trait SearchIndex: Send + Sync {
    /// The documents of `spec` at or below `under` whose file is still there,
    /// at most `limit` of them.
    fn run_under(
        &self,
        spec: &QuerySpec,
        under: &Path,
        limit: usize,
    ) -> Result<Vec<QueryHit>, String>;

    /// The pieces of text around `words` of the documents at `paths`.
    fn snippets(&self, paths: &[PathBuf], words: &str) -> Result<Vec<(PathBuf, String)>, String>;

    /// The fields read for the documents at `paths`; a path the index does
    /// not know has none.
    fn document_fields(&self, paths: &[PathBuf]) -> Result<Vec<(PathBuf, DocumentFields)>, String>;

    /// The mails of `query`, newest first, with the text around its words.
    fn search_mails(&self, query: &MailQuery) -> Result<Vec<MailHit>, String>;

    /// Removes the mail `mail` from the index when the server lost it;
    /// `false` when it is still there or unknown.
    fn remove_gone_mail(&self, mail: DocumentId) -> Result<bool, String>;

    /// The provenance of the files at `paths`, all in one lookup; a path with
    /// neither a mail nor a filing run is left out.
    fn provenance(&self, paths: &[PathBuf]) -> Result<Vec<FileProvenance>, String>;

    /// Overwrites the criteria of the saved query `id` and keeps its name.
    fn replace_spec(&self, id: SavedQueryId, spec: &QuerySpec) -> Result<(), String>;
}
