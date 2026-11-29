//! The building blocks of the mail screens: a row of the mail list, the head
//! of a mail, the field for addresses and the small displays of the rule
//! stages and of sending.

mod address_field;
mod address_line;
mod compose_head;
mod draft_dialog;
mod from_select;
mod list_strips;
mod mail_header;
mod mail_row;
mod plan_mail_row;
mod read_page;
mod rule_stage;
mod segment_choice;
mod send_progress;
mod state_box;

pub use address_field::*;
pub use address_line::*;
pub use compose_head::*;
pub use draft_dialog::*;
pub use from_select::*;
pub use list_strips::*;
pub use mail_header::*;
pub use mail_row::*;
pub use plan_mail_row::*;
pub use read_page::*;
pub use rule_stage::*;
pub use segment_choice::*;
pub use send_progress::*;
pub use state_box::*;
