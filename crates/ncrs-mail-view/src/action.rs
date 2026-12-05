//! What the mail tab asks of the app.

use std::path::PathBuf;

use ncrs_intake::MailSortSource;

use crate::source::MailRef;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Show this file (an attachment Hermes filed) in the active file panel.
    ShowFile(PathBuf),
    /// The notice about the missing index: Hermes has to be set up.
    StartHermes,
    /// "Try again" on a box about an account: the background sync of the accounts starts over.
    RestartSync,
    /// The disk warning in the status bar: open the Platz tab.
    OpenSpace,
    /// Open the activity page of Hermes.
    ShowActivity,
    /// Read this mail (an earlier one of the sender) in this tab.
    ShowMail(ncrs_index::DocumentId),
    /// Pick a file for the form to send; the answer comes back as `Message::Compose(AttachmentPicked)`.
    PickAttachment,
    /// Fetch these attachments (all of the mail when `parts` is empty) into the folder of
    /// the other panel; the app picks the folder and calls the source. The files in `replace`
    /// are removed first, so the attachment takes their name.
    SaveAttachments {
        mail: MailRef,
        parts: Vec<String>,
        replace: Vec<PathBuf>,
    },
    /// Open Settings on the Accounts page; `account` is the one that needs attention.
    OpenAccounts { account: Option<String> },
    /// Open the rule form for a new rule made from this mail.
    RuleFromMail(MailRef),
    /// Open the rule that filed a mail in Hermes.
    OpenRule(ncrs_index::RuleId),
    /// Remember that mails of this sender (an address) may load remote images: the app writes
    /// it to `[mail] images_always`.
    AllowImagesFrom(String),
    /// File the attachments of the mail into the target without a rule; the mail goes to
    /// `move_after` afterwards when it is set. The answer comes back as `Message::FiledOnce`.
    FileMailTo {
        mail: MailRef,
        target: ncrs_index::TargetId,
        /// Below the folder of the target; empty for the target itself.
        subfolder: std::path::PathBuf,
        move_after: Option<String>,
    },
    /// The explanation box of the plan is hidden (or shown again): the app keeps it in the config.
    SetExplanationHidden(bool),
    /// Open the filing tab on the plan for this mailbox.
    OpenFilingPlan(MailSortSource),
    /// Open the drive menu, whose Mailboxes group lists the folders to read.
    OpenMailboxMenu,
    /// Tab from the last field of the form: the keyboard goes to the other panel.
    LeaveForm,
    /// Enter opened the mail in the other panel: the keys go there.
    OpenedPreview,
    /// Esc closed the preview: the other panel shows its files again, the keys go back to the list.
    ClosedPreview,
    /// Tab: the keys go to the other panel.
    SwitchPanel,
    /// Nothing is left to leave with Esc: the app may close the tab.
    Closed,
}
