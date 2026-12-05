//! The line at the right end of the list head while a folder is read for the first time.

use ncrs_i18n::Msg;
use ncrs_ui_kit::format::grouped;

use crate::ctx::ViewCtx;
use crate::state::State;
use crate::texts::fill;

/// "412 Mails geladen · 6 neu", from the progress of the sync and the folder's unread count; None when nothing is being read.
pub fn sync_head_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let progress = state.sync()?;
    let mailbox = state.mailbox_of(&progress.account, &progress.folder)?;
    let count = |value: usize| grouped(u64::try_from(value).unwrap_or_default(), ctx.lang);
    Some(fill(
        ctx.lang,
        Msg::MailViewHeadSyncing,
        &[
            ("{done}", &count(progress.done)),
            ("{unread}", &count(mailbox.unread)),
        ],
    ))
}
