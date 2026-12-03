use super::PANIC_MESSAGE;
use crate::steps::{NO_DOCUMENT, NO_INDEX};

/// The reasons a step fails for that the user can be told in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The step stopped without an answer.
    Stopped,
    /// The index was not open.
    NoIndex,
    /// The index holds no document for the file.
    NoDocument,
}

impl FailureKind {
    /// The kind a failure message of a step stands for; `None` for any other reason.
    pub fn of_message(message: &str) -> Option<Self> {
        match message {
            PANIC_MESSAGE => Some(Self::Stopped),
            NO_INDEX => Some(Self::NoIndex),
            NO_DOCUMENT => Some(Self::NoDocument),
            _ => None,
        }
    }

    /// Whether reading the file again can get past this reason; a missing entry stays missing.
    pub fn is_transient(self) -> bool {
        match self {
            Self::Stopped | Self::NoIndex => true,
            Self::NoDocument => false,
        }
    }

    /// Reading again is offered for every reason that is not known to be permanent.
    pub fn retry_helps(message: &str) -> bool {
        Self::of_message(message).is_none_or(Self::is_transient)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_messages_the_steps_write_are_known() {
        assert_eq!(
            FailureKind::of_message(PANIC_MESSAGE),
            Some(FailureKind::Stopped)
        );
        assert_eq!(
            FailureKind::of_message(NO_INDEX),
            Some(FailureKind::NoIndex)
        );
        assert_eq!(
            FailureKind::of_message(NO_DOCUMENT),
            Some(FailureKind::NoDocument)
        );
        assert_eq!(FailureKind::of_message("disk full"), None);
        assert!(FailureKind::retry_helps("disk full"));
        assert!(FailureKind::retry_helps(NO_INDEX));
        assert!(!FailureKind::retry_helps(NO_DOCUMENT));
    }
}
