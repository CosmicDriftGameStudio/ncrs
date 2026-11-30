//! The form that writes a mail: an answer to a mail, or files sent by mail. It is a mode of
//! the mail tab; the connection is the tab's [`crate::source::MailSource`].

mod addresses;
mod message;
mod open;
mod outbox;
mod outgoing;
mod state;
mod texts;
mod update;
mod view;

pub use message::Message;
pub use open::{compose_facts, open_files, set_compose_text, start_files, ComposeFacts};
pub use outbox::{open_draft, outbox_words, resend, unsent_drafts, Outbox, OutboxWords};
pub use outgoing::{run_send, sending};
pub use state::{Compose, Field, Phase, SendFailureKind, SendResult};

pub use open::open_reply;
pub use texts::{refresh, status_words};
pub use update::{enter_ask, escape, switch_ask_focus, update};
pub use view::{ask_dialog, page, send_key_label};
