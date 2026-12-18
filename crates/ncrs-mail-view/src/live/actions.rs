//! What the user does to a mail: the server is asked first, the index follows when it said yes.
//! Every call blocks; the tab runs it off the interface thread.

use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};

use ncrs_config::config::{MailAccount, MailKind};
use ncrs_index::{Index, MailPlace};
use ncrs_mail::{
    find_special_folder, open_session, sign_out, ImapSession, MailError, OAuthClient, SecretKind,
    SpecialFolder,
};
use zeroize::Zeroizing;

use super::errors::source_error;
use super::LiveSource;
use crate::source::{MailRef, SourceError};

pub(in crate::live) enum Secret {
    Password(Zeroizing<String>),
    Token(Zeroizing<String>),
}

impl Secret {
    pub(in crate::live) fn credential(&self) -> ncrs_mail::Credential<'_> {
        match self {
            Self::Password(password) => ncrs_mail::Credential::AppPassword(password.as_str()),
            Self::Token(token) => ncrs_mail::Credential::AccessToken(token.as_str()),
        }
    }
}

pub(in crate::live) fn secret_of(
    source: &LiveSource,
    account: &MailAccount,
) -> Result<Secret, MailError> {
    match account.kind {
        MailKind::Outlook => {
            let refresh = source
                .secrets
                .get(&account.id, SecretKind::RefreshToken)?
                .ok_or(MailError::LoginExpired)?;
            let tokens = OAuthClient::microsoft()?.refresh(&refresh)?;
            if let Some(rotated) = &tokens.refresh_token {
                source
                    .secrets
                    .set(&account.id, SecretKind::RefreshToken, rotated)?;
            }
            Ok(Secret::Token(tokens.access_token))
        }
        MailKind::Gmail | MailKind::Imap => source
            .secrets
            .get(&account.id, SecretKind::AppPassword)?
            .map(Secret::Password)
            .ok_or(MailError::PasswordRejected(Default::default())),
    }
}

/// Runs `work` to its end on the calling thread, which must not be one of the runtime's own.
pub(in crate::live) fn block_on<T>(work: impl Future<Output = T>) -> Result<T, SourceError> {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        return Ok(handle.block_on(work));
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|runtime| runtime.block_on(work))
        .map_err(|error| SourceError::Failed(error.to_string()))
}

fn place_of(
    index: &Index,
    mail: &MailRef,
    account: &MailAccount,
) -> Result<Vec<MailPlace>, SourceError> {
    let places = index
        .mail_places(mail.id)
        .map_err(|error| SourceError::Failed(error.to_string()))?;
    own_places(
        places,
        &account.id,
        account.kind == MailKind::Gmail,
        &mail.folder,
    )
}

/// The places of the account the action may use. Outside Gmail the action is done in the
/// folder the user acted in; a mail that is not there any more must not be acted on in another
/// folder. A Gmail label place shares its uid with `All Mail`, where `chosen_place` acts.
fn own_places(
    places: Vec<MailPlace>,
    account_id: &str,
    is_gmail: bool,
    folder: &str,
) -> Result<Vec<MailPlace>, SourceError> {
    let own: Vec<MailPlace> = places
        .into_iter()
        .filter(|place| place.account == account_id)
        .collect();
    if own.is_empty() || (!is_gmail && !own.iter().any(|place| place.folder == folder)) {
        return Err(SourceError::NotFound);
    }
    Ok(own)
}

/// The place the action is done in: the one in `All Mail` for Gmail, whose uid is the one of
/// every label place; else the place in the folder the user acted in, else the first.
fn chosen_place(places: &[MailPlace], folder: &str, all_mail: Option<&str>) -> Option<MailPlace> {
    all_mail
        .and_then(|all| places.iter().find(|place| place.folder == all))
        .or_else(|| places.iter().find(|place| place.folder == folder))
        .or_else(|| places.first())
        .cloned()
}

/// One signed-in session for all mails of an account that an action handles together: the
/// providers cap the connections of an account, so a batch must not open one per mail.
struct Batch<'a> {
    account: &'a MailAccount,
    index: Index,
    session: ImapSession,
    /// `Some` once looked up: the server's `All Mail` folder, `None` inside when it has none.
    all_mail: Option<Option<String>>,
    trash: Option<String>,
}

impl<'a> Batch<'a> {
    async fn open(
        source: &LiveSource,
        account: &'a MailAccount,
        secret: &Secret,
    ) -> Result<Batch<'a>, SourceError> {
        let index = source.index()?;
        let session = open_session(account, &secret.credential())
            .await
            .map_err(|error| source_error(&error, account))?;
        Ok(Self {
            account,
            index,
            session,
            all_mail: None,
            trash: None,
        })
    }

    fn failed(&self, error: &MailError) -> SourceError {
        source_error(error, self.account)
    }

    async fn all_mail(&mut self) -> Result<Option<String>, MailError> {
        if self.account.kind != MailKind::Gmail {
            return Ok(None);
        }
        if self.all_mail.is_none() {
            let found = find_special_folder(&mut self.session, SpecialFolder::AllMail).await?;
            self.all_mail = Some(found);
        }
        Ok(self.all_mail.clone().flatten())
    }

    async fn trash(&mut self) -> Result<String, SourceError> {
        if let Some(known) = &self.trash {
            return Ok(known.clone());
        }
        let found = ncrs_mail::trash_folder(&mut self.session)
            .await
            .map_err(|error| self.failed(&error))?;
        self.trash = Some(found.clone());
        Ok(found)
    }

    /// The place `mail` is acted on in, from the index.
    async fn place(&mut self, mail: &MailRef) -> Result<MailPlace, SourceError> {
        let places = place_of(&self.index, mail, self.account)?;
        self.choose(&places, mail).await
    }

    async fn choose(
        &mut self,
        places: &[MailPlace],
        mail: &MailRef,
    ) -> Result<MailPlace, SourceError> {
        let all_mail = self.all_mail().await.map_err(|error| self.failed(&error))?;
        chosen_place(places, &mail.folder, all_mail.as_deref())
            .ok_or_else(|| SourceError::Failed("the mail has no place".to_owned()))
    }

    async fn sign_out(self) {
        sign_out(self.session).await;
    }
}

/// The indexes of `mails` per account, in the order the accounts first appear.
fn by_account(mails: &[MailRef]) -> Vec<(&str, Vec<usize>)> {
    let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
    for (index, mail) in mails.iter().enumerate() {
        match groups
            .iter_mut()
            .find(|(account, _indexes)| *account == mail.account)
        {
            Some((_account, indexes)) => indexes.push(index),
            None => groups.push((mail.account.as_str(), vec![index])),
        }
    }
    groups
}

/// Runs `act` for every mail, one session per account; the answer says per mail how it went, in
/// the order of `mails`.
fn each_on_server(
    source: &LiveSource,
    mails: &[MailRef],
    mut act: impl AsyncFnMut(&mut Batch<'_>, &MailRef) -> Result<(), SourceError>,
) -> Vec<Result<(), SourceError>> {
    let mut results: Vec<Result<(), SourceError>> =
        vec![Err(SourceError::Interrupted); mails.len()];
    for (account_id, indexes) in by_account(mails) {
        let outcomes = in_one_session(source, account_id, mails, &indexes, &mut act);
        for (index, outcome) in indexes.into_iter().zip(outcomes) {
            if let Some(slot) = results.get_mut(index) {
                *slot = outcome;
            }
        }
    }
    results
}

fn in_one_session(
    source: &LiveSource,
    account_id: &str,
    mails: &[MailRef],
    indexes: &[usize],
    act: &mut impl AsyncFnMut(&mut Batch<'_>, &MailRef) -> Result<(), SourceError>,
) -> Vec<Result<(), SourceError>> {
    let all_failed = |error: SourceError| vec![Err(error); indexes.len()];
    let account = match source.account(account_id) {
        Ok(account) => account,
        Err(error) => return all_failed(error),
    };
    let secret = match secret_of(source, account) {
        Ok(secret) => secret,
        Err(error) => return all_failed(source_error(&error, account)),
    };
    let ran = block_on(async {
        let mut batch = match Batch::open(source, account, &secret).await {
            Ok(batch) => batch,
            Err(error) => return all_failed(error),
        };
        let wanted: Vec<&MailRef> = indexes
            .iter()
            .filter_map(|index| mails.get(*index))
            .collect();
        let outcomes = act_until_connection_lost(&mut batch, &wanted, act).await;
        batch.sign_out().await;
        outcomes
    });
    ran.unwrap_or_else(all_failed)
}

/// Runs `act` for each mail in turn. Once the connection is lost, every mail left would wait
/// out the silence timeout again, so they all get that error at once; an error that belongs to
/// one mail (gone from the folder, say) lets the rest go on.
async fn act_until_connection_lost<B>(
    batch: &mut B,
    mails: &[&MailRef],
    act: &mut impl AsyncFnMut(&mut B, &MailRef) -> Result<(), SourceError>,
) -> Vec<Result<(), SourceError>> {
    let mut outcomes = Vec::with_capacity(mails.len());
    for mail in mails {
        let lost = match outcomes.last() {
            Some(Err(error @ SourceError::Unreachable { .. })) => Some(error.clone()),
            _ => None,
        };
        outcomes.push(match lost {
            Some(error) => Err(error),
            None => act(batch, mail).await,
        });
    }
    outcomes
}

/// Opens the session for `mail` and runs `act` on it; a refused sign-in or a lost connection
/// comes back in the words of the tab.
fn on_server<T>(
    source: &LiveSource,
    mail: &MailRef,
    act: impl AsyncFnOnce(&mut ImapSession, &MailPlace) -> Result<T, MailError>,
) -> Result<T, SourceError> {
    let account = source.account(&mail.account)?;
    let index = source.index()?;
    let places = place_of(&index, mail, account)?;
    let secret = secret_of(source, account).map_err(|error| source_error(&error, account))?;
    block_on(async {
        let mut batch = Batch::open(source, account, &secret).await?;
        let outcome = match batch.choose(&places, mail).await {
            Ok(place) => act(&mut batch.session, &place)
                .await
                .map_err(|error| batch.failed(&error)),
            Err(error) => Err(error),
        };
        batch.sign_out().await;
        outcome
    })?
}

pub fn delete(source: &LiveSource, mail: &MailRef) -> Result<(), SourceError> {
    first_of(delete_many(source, std::slice::from_ref(mail)))
}

pub fn delete_many(source: &LiveSource, mails: &[MailRef]) -> Vec<Result<(), SourceError>> {
    let served = each_on_server(source, mails, async |batch, mail| {
        let place = batch.place(mail).await?;
        let trash = batch.trash().await?;
        ncrs_mail::move_to(&mut batch.session, &place, &trash)
            .await
            .map_err(|error| batch.failed(&error))
    });
    forget_served(source, mails, served)
}

pub fn move_to(source: &LiveSource, mail: &MailRef, folder: &str) -> Result<(), SourceError> {
    first_of(move_many(source, std::slice::from_ref(mail), folder))
}

pub fn move_many(
    source: &LiveSource,
    mails: &[MailRef],
    folder: &str,
) -> Vec<Result<(), SourceError>> {
    let served = each_on_server(source, mails, async |batch, mail| {
        let place = batch.place(mail).await?;
        let moved = if batch.account.kind == MailKind::Gmail {
            ncrs_mail::move_leaving_label(&mut batch.session, &place, &mail.folder, folder).await
        } else {
            ncrs_mail::move_to(&mut batch.session, &place, folder).await
        };
        moved.map_err(|error| batch.failed(&error))
    });
    forget_served(source, mails, served)
}

fn first_of(mut results: Vec<Result<(), SourceError>>) -> Result<(), SourceError> {
    if results.is_empty() {
        return Err(SourceError::Interrupted);
    }
    results.swap_remove(0)
}

/// What the server did stays in the index: a mail that left its folder is not shown there until
/// the next sync says what it found.
fn forget_served(
    source: &LiveSource,
    mails: &[MailRef],
    served: Vec<Result<(), SourceError>>,
) -> Vec<Result<(), SourceError>> {
    mails
        .iter()
        .zip(served)
        .map(|(mail, outcome)| {
            outcome?;
            forget_place(source, mail)
        })
        .collect()
}

/// Puts the mail back where `mail` says it was: it is found by its Message-ID in `now_in`, or
/// in the trash. The sync brings it back into the index.
pub fn restore(
    source: &LiveSource,
    mail: &MailRef,
    now_in: Option<&str>,
) -> Result<(), SourceError> {
    first_of(restore_many(source, std::slice::from_ref(mail), now_in))
}

pub fn restore_many(
    source: &LiveSource,
    mails: &[MailRef],
    now_in: Option<&str>,
) -> Vec<Result<(), SourceError>> {
    each_on_server(source, mails, async |batch, mail| {
        let message_id = batch
            .index
            .mail_header(mail.id)
            .map_err(|error| SourceError::Failed(error.to_string()))?
            .and_then(|header| header.message_id)
            .ok_or(SourceError::NotFound)?;
        let from = match now_in {
            Some(folder) => folder.to_owned(),
            None => batch.trash().await?,
        };
        ncrs_mail::restore(&mut batch.session, &from, &message_id, &mail.folder)
            .await
            .map_err(|error| batch.failed(&error))
    })
}

pub fn mark_seen(source: &LiveSource, mail: &MailRef) -> Result<(), SourceError> {
    on_server(source, mail, async |session, place| {
        ncrs_mail::mark_seen(session, place).await
    })?;
    let index = source.index()?;
    let flags = seen_flags(&index, mail)?;
    index
        .update_flags(mail.id, &flags)
        .map_err(|error| SourceError::Failed(error.to_string()))
}

fn seen_flags(index: &Index, mail: &MailRef) -> Result<String, SourceError> {
    let flags = index
        .mail_header(mail.id)
        .map_err(|error| SourceError::Failed(error.to_string()))?
        .ok_or(SourceError::NotFound)?
        .flags;
    if flags.split_whitespace().any(|flag| flag == "\\Seen") {
        return Ok(flags);
    }
    Ok(format!("{flags} \\Seen").trim().to_owned())
}

/// The mail left the folder on the server; the list must not show it there until the next sync
/// says what it found.
fn forget_place(source: &LiveSource, mail: &MailRef) -> Result<(), SourceError> {
    let index = source.index()?;
    let places = index
        .mail_places(mail.id)
        .map_err(|error| SourceError::Failed(error.to_string()))?;
    for place in places
        .iter()
        .filter(|place| place.account == mail.account && place.folder == mail.folder)
    {
        index
            .remove_location(mail.id, place)
            .map_err(|error| SourceError::Failed(error.to_string()))?;
    }
    Ok(())
}

/// What the downloaded-file mark names as the origin of an attachment: no host, no login.
const MAIL_ORIGIN: &str = "imap:";

/// The name a sender's attachment name gets on the disk: one plain file name, no folders.
pub fn clean_attachment_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .and_then(|part| ncrs_intake::sanitise_value(&part.to_string_lossy()))
        .unwrap_or_else(|| "attachment".to_owned())
}

/// Writes `bytes` under a cleaned `name` in `folder`: `name`, then `name (2).ext`, `name (3).ext`.
/// The name comes from the sender; `create_new` never follows or replaces what is already there.
fn write_free(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    write_free_marked(folder, name, bytes, |path| {
        ncrs_fs::mark_downloaded(path, MAIL_ORIGIN).map(|_outcome| ())
    })
}

/// A file that could not be written or marked is removed again: a half file under the final
/// name would look like the attachment.
fn write_free_marked(
    folder: &Path,
    name: &str,
    bytes: &[u8],
    mark: impl Fn(&Path) -> std::io::Result<()>,
) -> std::io::Result<PathBuf> {
    let clean = clean_attachment_name(name);
    let stem = Path::new(&clean)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = Path::new(&clean)
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let candidates = std::iter::once(clean.clone())
        .chain((2..).map(|number| format!("{stem} ({number}){extension}")));
    for candidate in candidates.take(1000) {
        let path = folder.join(candidate);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                let written = std::io::Write::write_all(&mut file, bytes);
                drop(file);
                let marked = written.and_then(|()| mark(&path));
                if let Err(error) = marked {
                    let _gone = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

pub fn fetch_attachment(
    source: &LiveSource,
    mail: &MailRef,
    part: &str,
    folder: &Path,
) -> Result<PathBuf, SourceError> {
    let name = source
        .index()?
        .attachments_of(mail.id)
        .map_err(|error| SourceError::Failed(error.to_string()))?
        .into_iter()
        .find(|attachment| attachment.part == part)
        .map(|attachment| attachment.file_name)
        .ok_or(SourceError::NotFound)?;
    let bytes = on_server(source, mail, async |session, place| {
        ncrs_mail::fetch_attachment(session, place, part).await
    })?;
    write_free(folder, &name, &bytes).map_err(|error| SourceError::Failed(error.to_string()))
}

#[cfg(test)]
mod tests {
    use ncrs_index::MailPlace;

    use super::{
        act_until_connection_lost, block_on, by_account, own_places, write_free, write_free_marked,
    };
    use crate::source::{MailRef, SourceError};

    fn place(account: &str, folder: &str) -> MailPlace {
        MailPlace {
            account: account.to_owned(),
            folder: folder.to_owned(),
            uidvalidity: 1,
            uid: 4,
        }
    }

    fn mail_of(account: &str) -> MailRef {
        MailRef {
            id: ncrs_index::DocumentId::from_number(1),
            account: account.to_owned(),
            folder: "INBOX".to_owned(),
        }
    }

    #[test]
    fn marked_mails_share_one_session_per_account_in_order() {
        let mails = [mail_of("a"), mail_of("b"), mail_of("a"), mail_of("a")];
        assert_eq!(
            by_account(&mails),
            vec![("a", vec![0, 2, 3]), ("b", vec![1])]
        );
        assert!(by_account(&[]).is_empty());
    }

    /// Answers for the first mails in order and counts how often the server was asked.
    fn run_scripted(
        answers: Vec<Result<(), SourceError>>,
    ) -> (Vec<Result<(), SourceError>>, usize) {
        let mails: Vec<MailRef> = answers.iter().map(|_| mail_of("a")).collect();
        let wanted: Vec<&MailRef> = mails.iter().collect();
        let mut asked: usize = 0;
        let mut act = async |count: &mut usize, _mail: &MailRef| {
            let answer = answers.get(*count).cloned().expect("scripted answer");
            *count += 1;
            answer
        };
        let outcomes =
            block_on(act_until_connection_lost(&mut asked, &wanted, &mut act)).expect("runtime");
        (outcomes, asked)
    }

    #[test]
    fn a_lost_connection_answers_the_rest_without_asking_the_server_again() {
        let lost = SourceError::Unreachable {
            host: "imap.example.test".to_owned(),
        };
        let (outcomes, asked) = run_scripted(vec![Ok(()), Err(lost.clone()), Ok(()), Ok(())]);
        assert_eq!(
            outcomes,
            vec![Ok(()), Err(lost.clone()), Err(lost.clone()), Err(lost)]
        );
        assert_eq!(asked, 2);
    }

    #[test]
    fn an_error_of_one_mail_lets_the_others_go_on() {
        let (outcomes, asked) = run_scripted(vec![Err(SourceError::NotFound), Ok(()), Ok(())]);
        assert_eq!(outcomes, vec![Err(SourceError::NotFound), Ok(()), Ok(())]);
        assert_eq!(asked, 3);
    }

    #[test]
    fn outside_gmail_an_action_never_falls_back_to_another_folder() {
        let places = vec![place("work", "Archive")];
        assert_eq!(
            own_places(places.clone(), "work", false, "INBOX"),
            Err(SourceError::NotFound)
        );
        assert_eq!(
            own_places(places.clone(), "work", false, "Archive"),
            Ok(places.clone())
        );
        assert_eq!(
            own_places(places.clone(), "work", true, "Label"),
            Ok(places)
        );
    }

    #[test]
    fn a_hostile_attachment_name_stays_one_plain_file_in_the_folder() {
        let folder = tempfile::tempdir().expect("temp dir");
        let first = write_free(folder.path(), "..\\CON:evil\u{202E}.pdf", b"one").expect("first");
        let second = write_free(folder.path(), "..\\CON:evil\u{202E}.pdf", b"two").expect("second");
        assert_eq!(first.parent(), Some(folder.path()));
        assert_eq!(second.parent(), Some(folder.path()));
        let first_name = first
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        assert!(
            !first_name.contains([':', '\\', '\u{202E}']),
            "{first_name}"
        );
        assert_ne!(first, second);
        assert_eq!(std::fs::read(&first).expect("read"), b"one");
        assert_eq!(std::fs::read(&second).expect("read"), b"two");
    }

    #[test]
    fn an_attachment_that_cannot_be_marked_leaves_no_file_behind() {
        let folder = tempfile::tempdir().expect("temp dir");
        let failed = write_free_marked(folder.path(), "bill.pdf", b"data", |_| {
            Err(std::io::Error::other("no mark"))
        });
        assert_eq!(
            failed.map(|_path| ()).map_err(|error| error.to_string()),
            Err("no mark".to_owned())
        );
        assert!(!folder.path().join("bill.pdf").exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_saved_attachment_is_marked_as_downloaded() {
        let folder = tempfile::tempdir().expect("temp dir");
        let saved = write_free(folder.path(), "run.command", b"#!/bin/sh").expect("saved");
        let marked = std::process::Command::new("xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(&saved)
            .output()
            .expect("xattr");
        assert!(
            marked.status.success(),
            "no quarantine on {}",
            saved.display()
        );
    }
}
