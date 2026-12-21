//! What the activity page asks of mail runs besides reading them: taking a
//! run back.

use ncrs_index::{BatchId, DocumentId, RuleId, RuleStage};

use super::*;
use crate::sorting::{undo_mail_item, undo_mail_run, MailServer, SortingAccess};

/// What taking a run back came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityUndo {
    pub undone: usize,
    pub left: usize,
    pub mails_moved_back: usize,
    pub mails_left: Vec<(DocumentId, String)>,
    /// The files that stayed where they are.
    pub stayed: Vec<PathBuf>,
    /// The rules of a run that ran by itself that are still automatic: ask
    /// what becomes of them.
    pub ask_rules: Vec<AskedRule>,
    /// The mails the undo took back: who sent them and what they were about.
    pub undone_mails: Vec<UndoneMail>,
}

/// A mail an undo took back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoneMail {
    pub sender: String,
    pub subject: String,
}

/// A rule the page asks about after its automatic run was taken back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedRule {
    pub rule: RuleId,
    pub name: String,
    /// What the undone run filed, as far as the index kept it.
    pub filed: Option<UndoneFiling>,
}

/// The mail of an undone run and where its file went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoneFiling {
    /// Unix seconds of the run.
    pub at: i64,
    pub subject: String,
    pub file: Option<PathBuf>,
    /// The kind the filed document got ("Rechnung"), if the index knows the file.
    pub kind: Option<String>,
}

/// Takes the run back: with `mail_server` a run of mail (its mails go back to
/// their folder), without it a run of files.
pub fn undo_activity_run(
    access: &SortingAccess,
    mail_server: Option<&dyn MailServer>,
    run: BatchId,
) -> Result<ActivityUndo, String> {
    let undone_mails = if mail_server.is_some() {
        mails_of_run(access, run)?
    } else {
        Vec::new()
    };
    let ask_rules = if mail_server.is_some() {
        rules_still_automatic(access, run)?
    } else {
        Vec::new()
    };
    let (files, mails_moved_back, mails_left) = match mail_server {
        Some(server) => {
            let report = undo_mail_run(access, server, run)?;
            (report.files, report.mails_moved_back, report.mails_left)
        }
        None => (access.undo(run)?, 0, Vec::new()),
    };
    Ok(ActivityUndo {
        undone: files.undone,
        left: files.left,
        mails_moved_back,
        mails_left,
        stayed: stayed_files(access, run)?,
        ask_rules,
        undone_mails,
    })
}

fn rules_still_automatic(access: &SortingAccess, run: BatchId) -> Result<Vec<AskedRule>, String> {
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let failed = |err: ncrs_index::IndexError| err.to_string();
    if index.mail_run_is_automatic(run).map_err(failed)? != Some(true) {
        return Ok(Vec::new());
    }
    let filed = what_the_run_filed(index, run)?;
    let mut asked = Vec::new();
    for rule in index.mail_run_rules(run).map_err(failed)? {
        let is_automatic = index.rule_mail(rule).map_err(failed)?.stage == RuleStage::Automatic;
        if let (true, Some(found)) = (is_automatic, index.rule(rule).map_err(failed)?) {
            asked.push(AskedRule {
                rule,
                name: found.spec.name.unwrap_or(found.spec.filing_pattern),
                filed: filed.clone(),
            });
        }
    }
    Ok(asked)
}

/// The first mail the run moved and the first file it wrote.
fn what_the_run_filed(index: &Index, run: BatchId) -> Result<Option<UndoneFiling>, String> {
    let failed = |err: ncrs_index::IndexError| err.to_string();
    let Some(moved) = index.mail_moves_of(run).map_err(failed)?.into_iter().next() else {
        return Ok(None);
    };
    let Some(header) = index.mail_header(moved.mail).map_err(failed)? else {
        return Ok(None);
    };
    let Some(info) = index.batch_info(run).map_err(failed)? else {
        return Ok(None);
    };
    let mut batches = index.batches_of_run(run).map_err(failed)?;
    if batches.is_empty() {
        batches.push(run);
    }
    let mut file = None;
    for batch in batches {
        if file.is_none() {
            file = index
                .journal_items(batch)
                .map_err(failed)?
                .into_iter()
                .next()
                .map(|item| item.to);
        }
    }
    let kind = match &file {
        Some(path) => index
            .document_by_path(path)
            .map_err(failed)?
            .and_then(|document| document.fields.kind),
        None => None,
    };
    Ok(Some(UndoneFiling {
        at: info.finished_at.unwrap_or(info.started_at),
        subject: header.subject,
        file,
        kind,
    }))
}

fn mails_of_run(access: &SortingAccess, run: BatchId) -> Result<Vec<UndoneMail>, String> {
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let failed = |err: ncrs_index::IndexError| err.to_string();
    let mut mails = Vec::new();
    for moved in index.mail_moves_of(run).map_err(failed)? {
        if let Some(header) = index.mail_header(moved.mail).map_err(failed)? {
            mails.push(UndoneMail {
                sender: header.sender,
                subject: header.subject,
            });
        }
    }
    Ok(mails)
}

fn mail_header_of(access: &SortingAccess, mail: DocumentId) -> Result<Option<UndoneMail>, String> {
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let header = index.mail_header(mail).map_err(|err| err.to_string())?;
    Ok(header.map(|found| UndoneMail {
        sender: found.sender,
        subject: found.subject,
    }))
}

fn stayed_files(access: &SortingAccess, run: BatchId) -> Result<Vec<PathBuf>, String> {
    let guard = lock(&access.slot);
    let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
    let failed = |err: ncrs_index::IndexError| err.to_string();
    let mut batches = index.batches_of_run(run).map_err(failed)?;
    if batches.is_empty() {
        batches.push(run);
    }
    let mut stayed = Vec::new();
    for batch in batches {
        stayed.extend(
            index
                .journal_items(batch)
                .map_err(failed)?
                .into_iter()
                .filter(crate::execute::is_undecided_stay)
                .map(|item| item.to),
        );
    }
    Ok(stayed)
}

/// Takes one mail of a run back; the run stays open while other mails are
/// still filed. No question about the rules follows: the run is not taken back.
pub fn undo_activity_mail(
    access: &SortingAccess,
    server: &dyn MailServer,
    run: BatchId,
    mail: DocumentId,
) -> Result<ActivityUndo, String> {
    let report = undo_mail_item(access, server, run, mail)?;
    let undone_mails = mail_header_of(access, mail)?.into_iter().collect();
    Ok(ActivityUndo {
        undone: report.files.undone,
        left: report.files.left,
        mails_moved_back: report.mails_moved_back,
        mails_left: report.mails_left,
        stayed: stayed_files(access, run)?,
        ask_rules: Vec::new(),
        undone_mails,
    })
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone as _, Utc};
    use ncrs_index::{
        BatchKind, ContentHash, JournalState, MailPlace, NewJournalItem, NewMail, NewMailMove,
        Transfer,
    };
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn a_run_names_the_mail_and_the_file_it_filed() {
        let dir = TempDir::new().unwrap();
        let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
        let mail = index
            .insert_mail(&NewMail {
                hash: ContentHash([4; 32]),
                place: MailPlace {
                    account: "privat".to_owned(),
                    folder: "INBOX".to_owned(),
                    uidvalidity: 1,
                    uid: 1,
                },
                message_id: None,
                references: Vec::new(),
                sender: "a@example.org".to_owned(),
                recipients: "me@example.org".to_owned(),
                subject: "Auftragsbestätigung".to_owned(),
                sent_at: None,
                flags: String::new(),
                received_at: Utc.with_ymd_and_hms(2026, 11, 25, 8, 0, 0).unwrap(),
                text: String::new(),
            })
            .unwrap()
            .id;
        let batch = index
            .begin_named_batch(BatchKind::Hermes, "mail", Transfer::Copy)
            .unwrap();
        let seq = index
            .add_journal_item(
                batch,
                &NewJournalItem {
                    from: PathBuf::from("/tmp/a.pdf"),
                    to: PathBuf::from("/Docs/Rechnungen/a.pdf"),
                    hash: ContentHash([5; 32]),
                    document_id: None,
                    duplicate: false,
                    rule: None,
                    state: JournalState::Pending,
                    reason: None,
                },
            )
            .unwrap();
        index
            .set_journal_state(batch, seq, JournalState::Moved, None)
            .unwrap();
        index.finish_batch(batch).unwrap();
        index
            .record_mail_move(&NewMailMove {
                batch,
                mail,
                account: "privat".to_owned(),
                from_folder: "INBOX".to_owned(),
                to_folder: "Rechnungen".to_owned(),
                to: None,
            })
            .unwrap();

        let filed = what_the_run_filed(&index, batch).unwrap().unwrap();

        assert_eq!(filed.subject, "Auftragsbestätigung");
        assert_eq!(filed.file, Some(PathBuf::from("/Docs/Rechnungen/a.pdf")));
        assert!(filed.at > 0);
    }
}
