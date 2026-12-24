//! The counted nouns and the "what the undo will do" sentences of the activity page.

use ncrs_filing::filing::{ActivityBatch, ActivityMail, MailRun};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;

use crate::activity_page::ActivityPage;

/// What the undo of one mail does, before it does it.
pub fn undo_mail_preview(state: &ActivityPage, mail: &ActivityMail, lang: Language) -> String {
    let files = files_text(mail.files.len(), lang);
    let account = state.account_name(&mail.account);
    let moved = mail.moved.as_ref().filter(|found| !found.is_back);
    match moved.filter(|away| away.from_folder != away.to_folder) {
        Some(away) => fill_template(
            lang.text(Msg::ActivityUndoPreviewMailItemBack),
            &[
                (
                    "{place}",
                    &format!("{account} \u{203a} {}", away.from_folder),
                ),
                ("{files}", &files),
            ],
        ),
        None => {
            let place = match moved {
                Some(here) => format!("{account} \u{203a} {}", here.from_folder),
                None => account.to_owned(),
            };
            fill_template(
                lang.text(Msg::ActivityUndoPreviewMailItemStays),
                &[("{place}", &place), ("{files}", &files)],
            )
        }
    }
}

fn counted(one: Msg, other: Msg, count: usize, lang: Language) -> String {
    fill_template(
        lang.text(if count == 1 { one } else { other }),
        &[("{count}", &format::grouped(count as u64, lang))],
    )
}

/// "1 Mail" / "2 Mails".
pub fn mails_text(count: usize, lang: Language) -> String {
    counted(Msg::CountedMailsOne, Msg::CountedMailsOther, count, lang)
}

/// "1 Datei" / "2 Dateien".
pub fn files_text(count: usize, lang: Language) -> String {
    counted(Msg::CountedFilesOne, Msg::CountedFilesOther, count, lang)
}

/// "1 eingeordnete Datei" / "2 eingeordnete Dateien".
pub fn filed_files_text(count: usize, lang: Language) -> String {
    counted(
        Msg::CountedFiledFilesOne,
        Msg::CountedFiledFilesOther,
        count,
        lang,
    )
}

pub fn undo_files_preview(files: usize, lang: Language) -> String {
    fill_template(
        lang.text(Msg::ActivityUndoPreviewFiles),
        &[("{files}", &files_text(files, lang))],
    )
}

/// What the undo does, before it does it.
pub fn undo_preview(state: &ActivityPage, batch: &ActivityBatch, lang: Language) -> String {
    let Some(mail_run) = &batch.mail else {
        return undo_files_preview(batch.moves.len(), lang);
    };
    let files = filed_files_text(batch.moves.len(), lang);
    let mut places: Vec<String> = Vec::new();
    let mut moved = 0;
    for (_, place) in going_back(state, mail_run) {
        moved += 1;
        if !places.contains(&place) {
            places.push(place);
        }
    }
    if moved == 0 {
        return fill_template(
            lang.text(Msg::ActivityUndoPreviewMailStays),
            &[("{files}", &files)],
        );
    }
    fill_template(
        lang.text(Msg::ActivityUndoPreviewMail),
        &[
            ("{mails}", &mails_text(moved, lang)),
            ("{places}", &places.join(", ")),
            ("{files}", &files),
        ],
    )
}

/// The sender of each mail that undoing moves, and the place it goes back to.
fn going_back<'a>(
    state: &'a ActivityPage,
    run: &'a MailRun,
) -> impl Iterator<Item = (&'a str, String)> {
    run.mails.iter().filter_map(|mail| {
        let away = mail.moved.as_ref().filter(|found| !found.is_back)?;
        let account = state.account_name(&mail.account);
        let place = format!("{account} \u{203a} {}", away.from_folder);
        Some((mail.sender.as_str(), place))
    })
}

/// "Allianz, HUK-Coburg → Privat › Posteingang · GitHub → Gmail › Posteingang": which senders
/// go back to which place; `None` when no mail goes back.
pub fn undo_senders(state: &ActivityPage, batch: &ActivityBatch) -> Option<String> {
    let mail_run = batch.mail.as_ref()?;
    let mut places: Vec<(String, Vec<&str>)> = Vec::new();
    for (sender, place) in going_back(state, mail_run) {
        match places.iter_mut().find(|(listed, _)| *listed == place) {
            Some((_, senders)) if senders.contains(&sender) => {}
            Some((_, senders)) => senders.push(sender),
            None => places.push((place, vec![sender])),
        }
    }
    (!places.is_empty()).then(|| {
        places
            .iter()
            .map(|(place, senders)| format!("{} \u{2192} {place}", senders.join(", ")))
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    })
}
