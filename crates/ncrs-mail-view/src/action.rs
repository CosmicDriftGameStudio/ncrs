//! What the mail tab asks of the app.

use std::path::PathBuf;

use ncrs_intake::MailSortSource;

use crate::source::MailRef;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Show this file (an attachment Hermes filed) in the active file panel.
    ShowFile(PathBuf),
    /// Open the Hermes chat on the mail under the cursor.
    AskHermes(Option<MailRef>),
    /// Pick a file for the form to send; the answer comes back as `Message::Compose(AttachmentPicked)`.
    PickAttachment,
    /// Hermes writes the text of the form from these facts.
    AskHermesForText(crate::compose::ComposeFacts),
    /// Read the mail in a tab of its own.
    OpenBig(MailRef),
    /// Fetch these attachments (all of the mail when `parts` is empty) into the folder of
    /// the other panel; the app picks the folder and calls the source.
    SaveAttachments { mail: MailRef, parts: Vec<String> },
    /// Open Settings on the Accounts page; `account` is the one that needs attention.
    OpenAccounts { account: Option<String> },
    /// Open the rule form for a new rule made from this mail.
    RuleFromMail(MailRef),
    /// Open the filing tab on the plan for this mailbox.
    OpenFilingPlan(MailSortSource),
    /// Nothing is left to leave with Esc: the app may close the tab.
    Closed,
}
