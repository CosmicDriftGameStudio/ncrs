//! The line at the right end of the list head while a folder is read for the first time.

use ncrs_i18n::Msg;
use ncrs_ui_kit::format::grouped;

use crate::ctx::ViewCtx;
use crate::state::State;
use crate::texts::fill;

/// "bisher 214 im Posteingang · 412 in 7 Ordnern · 6 neu", from the folder's counts and the
/// progress of the sync; None when nothing is being read.
pub fn sync_head_text(state: &State, ctx: ViewCtx<'_>) -> Option<String> {
    let progress = state.sync()?;
    let mailbox = state.mailbox_of(&progress.account, &progress.folder)?;
    let folders = state
        .mailboxes()
        .iter()
        .filter(|other| other.account == progress.account)
        .count();
    let count = |value: usize| grouped(u64::try_from(value).unwrap_or_default(), ctx.lang);
    Some(fill(
        ctx.lang,
        Msg::MailViewHeadSyncing,
        &[
            ("{inbox}", &count(mailbox.total)),
            ("{folder}", mailbox.folder_label.as_str()),
            ("{done}", &count(progress.done)),
            ("{folders}", &count(folders)),
            ("{unread}", &count(mailbox.unread)),
        ],
    ))
}
