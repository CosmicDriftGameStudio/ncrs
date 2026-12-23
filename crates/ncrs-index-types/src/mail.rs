/// One place of a mail on a server. A mail with several labels has several.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MailPlace {
    pub account: String,
    pub folder: String,
    pub uidvalidity: u32,
    pub uid: u32,
}

/// How far a folder was read; a changed `uidvalidity` makes the old uids void.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSyncState {
    pub account: String,
    pub folder: String,
    pub uidvalidity: u32,
    pub last_uid: u32,
    pub modseq: Option<u64>,
    /// How far back the run read: the months of `since`, `None` for everything. A folder saved
    /// before this was kept counts as everything, so it is never read back again.
    pub since_months: Option<u32>,
}

/// What the mail conditions of a rule look at. `attachment_name` is `None` when the
/// document is the mail text itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailFacts {
    pub account: String,
    pub folder: String,
    pub from: String,
    pub subject: String,
    pub attachment_name: Option<String>,
}

/// Which documents a search looks at. A saved query stays on files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    All,
    #[default]
    Files,
    Mails,
}

impl Origin {
    pub const CHOICES: [Origin; 3] = [Origin::All, Origin::Files, Origin::Mails];

    pub fn includes_files(self) -> bool {
        matches!(self, Self::All | Self::Files)
    }

    pub fn includes_mails(self) -> bool {
        matches!(self, Self::All | Self::Mails)
    }
}
