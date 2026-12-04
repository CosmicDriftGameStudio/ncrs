//! The filing tab for a mailbox: the plan for the attachments of its mails.

mod footer;
mod left;
mod message;
mod result_rows;
mod right;
mod row_words;
mod state;
mod texts;
mod update;
mod view;
mod work;

pub use message::{Decided, MailMessage};
pub use state::{
    AutomaticQuestion, BlockedAccount, Change, FiledMail, Kind, Link, MailSession, NotFiled,
    NotFiledCause, Outcome, Reread,
};
pub use update::{open_mail, update};
pub use view::view;
pub use work::Server;
