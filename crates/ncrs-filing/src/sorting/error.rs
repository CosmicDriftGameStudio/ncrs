//! Why sorting could not do what it was asked. What the index, the disk or a
//! glob says stays in its own words.

use std::fmt;

use ncrs_index::TargetId;

use super::ready::WaitReason;
use crate::reading_support::ReadError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortError {
    Source(ReadError),
    /// Nothing was done.
    Waiting(Vec<(TargetId, WaitReason)>),
    Stopped,
    /// The target is not configured any more.
    NoTarget,
    /// The source files into no target that exists.
    NoSource,
    /// The index does not know the file or the mail any more.
    NotKnown,
    NoText,
    /// Nothing the file shows could be written into a path.
    NoPattern,
    Failed(String),
}

impl fmt::Display for SortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Source(err) => {
                return f.write_str(&format!("the source cannot be read: {err:?}"));
            }
            Self::Waiting(targets) => {
                let names: Vec<String> = targets
                    .iter()
                    .map(|(id, reason)| format!("{id} ({reason:?})"))
                    .collect();
                return write!(f, "not ready: {}", names.join(", "));
            }
            Self::Stopped => "stopped",
            Self::NoTarget => "the target does not exist",
            Self::NoSource => "the source has no target",
            Self::NotKnown => "the index does not know the file",
            Self::NoText => "the file has no text",
            Self::NoPattern => "no path can be written from the file",
            Self::Failed(reason) => reason,
        })
    }
}

/// `SortError` is no `Error` itself, which is what lets `?` take every other one.
impl<E: std::error::Error> From<E> for SortError {
    fn from(err: E) -> Self {
        Self::Failed(err.to_string())
    }
}

impl From<SortError> for String {
    fn from(err: SortError) -> Self {
        err.to_string()
    }
}
