//! The building blocks of the mail screens: a row of the mail list, the head
//! of a mail, the field for addresses and the small displays of the rule
//! stages and of sending.

mod address_field;
mod draft_dialog;
mod mail_header;
mod mail_row;
mod rule_stage;
mod segment_choice;
mod send_progress;

pub use address_field::*;
pub use draft_dialog::*;
pub use mail_header::*;
pub use mail_row::*;
pub use rule_stage::*;
pub use segment_choice::*;
pub use send_progress::*;
