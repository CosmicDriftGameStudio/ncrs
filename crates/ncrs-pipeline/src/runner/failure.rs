use super::{CANNOT_BE_CHECKED, PANIC_MESSAGE};
use ncrs_intake::PASSWORD_PROTECTED;

use crate::steps::{CRASHED_READING, NO_DOCUMENT, NO_INDEX, NO_TEXT};

/// The reasons a step fails for that the user can be told in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The step stopped without an answer.
    Stopped,
    /// The index was not open.
    NoIndex,
    /// The index holds no document for the file.
    NoDocument,
    /// The app crashed while reading the file, so it waits until the user asks again.
    Crashed,
    /// The step could not look at the file after the scan.
    CannotBeChecked,
    /// The file was read and holds no text a recognizer could find.
    NoText,
    /// The file asks for a password, so no reading will ever get its text.
    PasswordProtected,
}

impl FailureKind {
    /// The kind a failure message of a step stands for; `None` for any other reason.
    pub fn of_message(message: &str) -> Option<Self> {
        match message {
            PANIC_MESSAGE => Some(Self::Stopped),
            NO_INDEX => Some(Self::NoIndex),
            NO_DOCUMENT => Some(Self::NoDocument),
            CRASHED_READING => Some(Self::Crashed),
            CANNOT_BE_CHECKED => Some(Self::CannotBeChecked),
            NO_TEXT => Some(Self::NoText),
            PASSWORD_PROTECTED => Some(Self::PasswordProtected),
            _ => None,
        }
    }

    /// Whether reading the file again can get past this reason; a missing entry stays missing.
    pub fn is_transient(self) -> bool {
        match self {
            Self::Stopped
            | Self::NoIndex
            | Self::Crashed
            | Self::CannotBeChecked
            | Self::NoText => true,
            Self::NoDocument | Self::PasswordProtected => false,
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
        assert_eq!(
            FailureKind::of_message(CRASHED_READING),
            Some(FailureKind::Crashed)
        );
        assert_eq!(
            FailureKind::of_message(CANNOT_BE_CHECKED),
            Some(FailureKind::CannotBeChecked)
        );
        assert_eq!(FailureKind::of_message(NO_TEXT), Some(FailureKind::NoText));
        assert_eq!(
            FailureKind::of_message(PASSWORD_PROTECTED),
            Some(FailureKind::PasswordProtected)
        );
        assert!(!FailureKind::retry_helps(PASSWORD_PROTECTED));
        assert_eq!(FailureKind::of_message("disk full"), None);
        assert!(FailureKind::retry_helps("disk full"));
        assert!(FailureKind::retry_helps(NO_INDEX));
        assert!(!FailureKind::retry_helps(NO_DOCUMENT));
    }

    #[test]
    fn a_quarantined_file_says_what_the_constant_says() {
        let message = ncrs_intake::TextError::Quarantined {
            path: "scan.pdf".into(),
        }
        .to_string();
        assert!(message.ends_with(CRASHED_READING));
    }
}
