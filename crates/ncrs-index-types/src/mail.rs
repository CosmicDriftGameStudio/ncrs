/// One place of a mail on a server. A mail with several labels has several.
#[derive(Debug, Clone, PartialEq, Eq)]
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
}

/// Which documents a query looks at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    Files,
}
