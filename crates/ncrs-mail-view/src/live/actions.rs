//! What the user does to a mail: the server is asked first, the index follows when it said yes.
//! Every call blocks; the tab runs it off the interface thread.

use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};

use ncrs_config::config::{MailAccount, MailKind};
use ncrs_index::{Index, MailPlace};
use ncrs_mail::{
    find_special_folder, open_session, ImapSession, MailError, OAuthClient, SecretKind,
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

/// A signed-in session of the account of `mail` and the place of the mail the server knows.
struct Target {
    session: ImapSession,
    place: MailPlace,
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
/// folder. A Gmail label place shares its uid with `All Mail`, where `connect` acts.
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

async fn connect(
    source: &LiveSource,
    mail: &MailRef,
    places: Vec<MailPlace>,
    secret: &Secret,
) -> Result<Target, MailError> {
    let account = source
        .accounts
        .iter()
        .find(|account| account.id == mail.account)
        .ok_or(MailError::NotConfigured)?
        .clone();
    let mut session = open_session(&account, &secret.credential()).await?;
    let mut chosen = places
        .iter()
        .find(|place| place.folder == mail.folder)
        .or_else(|| places.first())
        .cloned()
        .ok_or_else(|| MailError::Protocol("the mail has no place".to_owned()))?;
    if account.kind == MailKind::Gmail {
        // The uid of a label place is the one in `All Mail`, where the action is done.
        if let Some(all_mail) = find_special_folder(&mut session, SpecialFolder::AllMail).await? {
            if let Some(place) = places.iter().find(|place| place.folder == all_mail) {
                chosen = place.clone();
            }
        }
    }
    Ok(Target {
        session,
        place: chosen,
    })
}

/// Opens the session for `mail` and runs `act` on it; a refused sign-in or a lost connection
/// comes back in the words of the tab.
fn on_server<T>(
    source: &LiveSource,
    mail: &MailRef,
    act: impl AsyncFnOnce(&mut Target) -> Result<T, MailError>,
) -> Result<T, SourceError> {
    let account = source.account(&mail.account)?;
    let index = source.index()?;
    let places = place_of(&index, mail, account)?;
    let secret = secret_of(source, account).map_err(|error| source_error(&error, account))?;
    block_on(async {
        let mut target = connect(source, mail, places, &secret).await?;
        act(&mut target).await
    })?
    .map_err(|error| source_error(&error, account))
}

pub fn delete(source: &LiveSource, mail: &MailRef) -> Result<(), SourceError> {
    on_server(source, mail, async |target| {
        ncrs_mail::to_trash(&mut target.session, &target.place).await
    })?;
    forget_place(source, mail)
}

pub fn move_to(source: &LiveSource, mail: &MailRef, folder: &str) -> Result<(), SourceError> {
    on_server(source, mail, async |target| {
        ncrs_mail::move_to(&mut target.session, &target.place, folder).await
    })?;
    forget_place(source, mail)
}

/// Puts the mail back where `mail` says it was: it is found by its Message-ID in `now_in`, or
/// in the trash. The sync brings it back into the index.
pub fn restore(
    source: &LiveSource,
    mail: &MailRef,
    now_in: Option<&str>,
) -> Result<(), SourceError> {
    let account = source.account(&mail.account)?;
    let message_id = source
        .index()?
        .mail_header(mail.id)
        .map_err(|error| SourceError::Failed(error.to_string()))?
        .and_then(|header| header.message_id)
        .ok_or(SourceError::NotFound)?;
    let secret = secret_of(source, account).map_err(|error| source_error(&error, account))?;
    block_on(async {
        let mut session = open_session(account, &secret.credential()).await?;
        let from = match now_in {
            Some(folder) => folder.to_owned(),
            None => ncrs_mail::trash_folder(&mut session).await?,
        };
        ncrs_mail::restore(&mut session, &from, &message_id, &mail.folder).await
    })?
    .map_err(|error| source_error(&error, account))
}

pub fn mark_seen(source: &LiveSource, mail: &MailRef) -> Result<(), SourceError> {
    on_server(source, mail, async |target| {
        ncrs_mail::mark_seen(&mut target.session, &target.place).await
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
    let bytes = on_server(source, mail, async |target| {
        ncrs_mail::fetch_attachment(&mut target.session, &target.place, part).await
    })?;
    write_free(folder, &name, &bytes).map_err(|error| SourceError::Failed(error.to_string()))
}

#[cfg(test)]
mod tests {
    use ncrs_index::MailPlace;

    use super::{own_places, write_free, write_free_marked};
    use crate::source::SourceError;

    fn place(account: &str, folder: &str) -> MailPlace {
        MailPlace {
            account: account.to_owned(),
            folder: folder.to_owned(),
            uidvalidity: 1,
            uid: 4,
        }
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
