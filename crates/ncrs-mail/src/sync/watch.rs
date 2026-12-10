//! The long-running sync of one account: everything once, then wait on the inbox (IDLE, or a poll
//! for a server without IDLE) and read what came. A lost connection is made again with a growing
//! pause. Runs on its own task, not on the job queue; the events come as a stream.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_imap::extensions::idle::IdleResponse;
use chrono::Utc;
use futures_util::Stream;
use ncrs_config::config::{MailAccount, MailKind};
use ncrs_index::{Index, IndexError};
use ncrs_intake::TextChain;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

use crate::connect::Credential;
use crate::error::{Detail, MailError};
use crate::folder_name::FolderName;
use crate::oauth::OAuthClient;
use crate::secrets::{MailSecrets, SecretKind};

use super::folder::{sync_folder_at, system_labels_of, SILENCE};
#[cfg(feature = "test-support")]
use super::session::open_session_plain;
use super::session::{open_session, sign_out, ImapSession};
use super::special::{list_selectable, SpecialFolder};
use super::{command, index_error, is_stopped, Progress, RunOptions, StopSignal, SyncReport};

const POLL_EVERY: Duration = Duration::from_secs(5 * 60);
const FIRST_RETRY: Duration = Duration::from_secs(5);
const LONGEST_RETRY: Duration = Duration::from_secs(5 * 60);
const EVENT_BACKLOG: usize = 64;
const INBOX: &str = "INBOX";
#[cfg(feature = "test-support")]
const CONNECT_TIMEOUT_PLAIN: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncEvent {
    Progress {
        folder: String,
        done: usize,
        total: usize,
    },
    /// The folder got new, known or lost mails.
    Changed { folder: String },
    /// The connection is made and every folder was read once; what failed before is over.
    Online,
    /// A run failed. A sign-in that was refused ends the sync; anything else is tried again.
    Failed(MailError),
}

/// Where a connection goes: the account's server, or (tests) a plain fake server.
#[derive(Clone, Copy)]
enum Endpoint {
    Account,
    #[cfg(feature = "test-support")]
    Plain(std::net::SocketAddr),
}

impl Endpoint {
    async fn open(
        self,
        account: &MailAccount,
        credential: &Credential<'_>,
    ) -> Result<ImapSession, MailError> {
        match self {
            Self::Account => open_session(account, credential).await,
            #[cfg(feature = "test-support")]
            Self::Plain(address) => {
                open_session_plain(address, account, credential, CONNECT_TIMEOUT_PLAIN).await
            }
        }
    }
}

/// Starts the sync of `account` on a task of the running tokio runtime and returns its events. It
/// ends when `stop` turns `true`, when the stream is dropped, or when the sign-in is refused.
/// `open_index` is called once for every connection.
pub fn watch<F>(
    account: MailAccount,
    secrets: Arc<dyn MailSecrets>,
    text_chain: Arc<TextChain>,
    open_index: F,
    stop: StopSignal,
) -> impl Stream<Item = SyncEvent> + Send + 'static
where
    F: Fn() -> Result<Index, IndexError> + Send + Sync + 'static,
{
    watch_at(
        Endpoint::Account,
        account,
        secrets,
        text_chain,
        open_index,
        stop,
    )
}

/// [`watch`] over a plain connection to `address`, for the tests' fake server.
#[cfg(feature = "test-support")]
pub fn watch_plain<F>(
    address: std::net::SocketAddr,
    account: MailAccount,
    secrets: Arc<dyn MailSecrets>,
    text_chain: Arc<TextChain>,
    open_index: F,
    stop: StopSignal,
) -> impl Stream<Item = SyncEvent> + Send + 'static
where
    F: Fn() -> Result<Index, IndexError> + Send + Sync + 'static,
{
    watch_at(
        Endpoint::Plain(address),
        account,
        secrets,
        text_chain,
        open_index,
        stop,
    )
}

fn watch_at<F>(
    endpoint: Endpoint,
    account: MailAccount,
    secrets: Arc<dyn MailSecrets>,
    text_chain: Arc<TextChain>,
    open_index: F,
    stop: StopSignal,
) -> impl Stream<Item = SyncEvent> + Send + 'static
where
    F: Fn() -> Result<Index, IndexError> + Send + Sync + 'static,
{
    let (events, event_stream) = mpsc::channel(EVENT_BACKLOG);
    tokio::spawn(run(
        endpoint, account, secrets, text_chain, open_index, stop, events,
    ));
    futures_util::stream::unfold(event_stream, |mut pending| async move {
        pending.recv().await.map(|event| (event, pending))
    })
}

async fn run<F>(
    endpoint: Endpoint,
    account: MailAccount,
    secrets: Arc<dyn MailSecrets>,
    text_chain: Arc<TextChain>,
    open_index: F,
    mut stop: StopSignal,
    events: mpsc::Sender<SyncEvent>,
) where
    F: Fn() -> Result<Index, IndexError> + Send + Sync + 'static,
{
    let mut pause = FIRST_RETRY;
    while !is_stopped(&stop) {
        let outcome = connected_run(
            (endpoint, &account),
            &secrets,
            &text_chain,
            &open_index,
            &mut stop,
            &events,
            &mut pause,
        )
        .await;
        let Err(error) = outcome else {
            return;
        };
        let gives_up = ends_the_sync(&error);
        if events.send(SyncEvent::Failed(error)).await.is_err() || gives_up {
            return;
        }
        if sleep_or_stop(pause, &mut stop).await {
            return;
        }
        pause = pause.saturating_mul(2).min(LONGEST_RETRY);
    }
}

/// Trying again would only lock the account or repeat the refusal.
fn ends_the_sync(error: &MailError) -> bool {
    matches!(
        error,
        MailError::PasswordRejected(_)
            | MailError::LoginExpired
            | MailError::AccessDenied
            | MailError::NotConfigured
            | MailError::Keychain(_)
    )
}

/// `true` when the stop came during the wait.
async fn sleep_or_stop(duration: Duration, stop: &mut StopSignal) -> bool {
    tokio::select! {
        () = tokio::time::sleep(duration) => false,
        _changed = stop.changed() => true,
    }
}

enum Secret {
    Password(Zeroizing<String>),
    Token(Zeroizing<String>),
}

impl Secret {
    fn credential(&self) -> Credential<'_> {
        match self {
            Self::Password(password) => Credential::AppPassword(password.as_str()),
            Self::Token(token) => Credential::AccessToken(token.as_str()),
        }
    }
}

async fn resolve_secret(
    account: &MailAccount,
    secrets: &Arc<dyn MailSecrets>,
) -> Result<Secret, MailError> {
    let shared_secrets = Arc::clone(secrets);
    let id = account.id.clone();
    let kind = account.kind;
    tokio::task::spawn_blocking(move || match kind {
        MailKind::Outlook => {
            let refresh = shared_secrets
                .get(&id, SecretKind::RefreshToken)?
                .ok_or(MailError::LoginExpired)?;
            let tokens = OAuthClient::microsoft()?.refresh(&refresh)?;
            if let Some(rotated) = &tokens.refresh_token {
                shared_secrets.set(&id, SecretKind::RefreshToken, rotated)?;
            }
            Ok(Secret::Token(tokens.access_token))
        }
        MailKind::Gmail | MailKind::Imap => shared_secrets
            .get(&id, SecretKind::AppPassword)?
            .map(Secret::Password)
            .ok_or_else(|| MailError::PasswordRejected(Detail::default())),
    })
    .await
    .unwrap_or_else(|_| Err(MailError::Unreachable(Detail::default())))
}

/// One connection: every folder once, then waiting and reading again until the stop. `Ok` means
/// stopped; an error means the connection is to be made again.
async fn connected_run<F>(
    (endpoint, account): (Endpoint, &MailAccount),
    secrets: &Arc<dyn MailSecrets>,
    text_chain: &Arc<TextChain>,
    open_index: &F,
    stop: &mut StopSignal,
    events: &mpsc::Sender<SyncEvent>,
    pause: &mut Duration,
) -> Result<(), MailError>
where
    F: Fn() -> Result<Index, IndexError>,
{
    let mut index = open_index().map_err(index_error)?;
    let secret = resolve_secret(account, secrets).await?;
    let mut session = endpoint.open(account, &secret.credential()).await?;
    let (folders, listed, system_labels) = folders_to_sync(&mut session, account).await?;
    index
        .save_mail_server_folders(&account.id, &listed)
        .map_err(index_error)?;
    let mut run = Run {
        account,
        text_chain,
        events,
        stop,
        system_labels,
        inbox_uid_next: None,
    };
    let mut some_folder_failed = !run.sync_all(&mut session, &mut index, &folders).await?;
    let mut last_full_run = Instant::now();
    if !some_folder_failed {
        run.send(SyncEvent::Online).await?;
    }
    *pause = FIRST_RETRY;

    let can_idle = command(SILENCE, session.capabilities())
        .await?
        .has_str("IDLE");
    while !is_stopped(run.stop) {
        let woke = if can_idle {
            let (back, woke) = idle_inbox(session, run.stop, run.inbox_uid_next).await?;
            session = back;
            woke
        } else if sleep_or_stop(POLL_EVERY, run.stop).await {
            Wake::Stopped
        } else {
            Wake::Poll
        };
        match woke {
            Wake::Stopped => break,
            Wake::NewData if !full_run_due(last_full_run.elapsed()) => {
                let inbox: Vec<String> = folders
                    .iter()
                    .filter(|folder| folder.as_str() == INBOX || account.kind == MailKind::Gmail)
                    .cloned()
                    .collect();
                some_folder_failed |= !run.sync_all(&mut session, &mut index, &inbox).await?;
            }
            // A busy inbox wakes the loop again and again, so the poll never comes by itself.
            Wake::NewData | Wake::Poll => {
                let all_read = run.sync_all(&mut session, &mut index, &folders).await?;
                last_full_run = Instant::now();
                if all_read && some_folder_failed {
                    run.send(SyncEvent::Online).await?;
                }
                some_folder_failed = !all_read;
            }
        }
    }
    sign_out(session).await;
    Ok(())
}

/// Whether every folder is owed a run: the last one is as old as the poll time.
fn full_run_due(since_last: Duration) -> bool {
    since_last >= POLL_EVERY
}

/// Whether the folder got mails after the run that is in the index: the run looked at it when
/// `UIDNEXT` was `synced`, and it says `now`.
fn arrived_since(synced: Option<u32>, now: Option<u32>) -> bool {
    matches!((synced, now), (Some(then), Some(later)) if later > then)
}

enum Wake {
    /// The inbox said something.
    NewData,
    /// Nothing was said for a while (IDLE timed out, or the poll time passed).
    Poll,
    Stopped,
}

struct Run<'a> {
    account: &'a MailAccount,
    text_chain: &'a Arc<TextChain>,
    events: &'a mpsc::Sender<SyncEvent>,
    stop: &'a mut StopSignal,
    /// The special folders of the session; they do not change while it lasts.
    system_labels: Vec<(SpecialFolder, String)>,
    /// `UIDNEXT` of the inbox as the last run over it saw it.
    inbox_uid_next: Option<u32>,
}

impl Run<'_> {
    /// A folder that fails for its own reason is reported and skipped; a lost connection ends the
    /// run. `false` means a folder failed: `Online` would then wipe the report.
    async fn sync_all(
        &mut self,
        session: &mut ImapSession,
        index: &mut Index,
        folders: &[String],
    ) -> Result<bool, MailError> {
        let mut all_read = true;
        for folder in folders {
            if is_stopped(self.stop) {
                return Ok(all_read);
            }
            let events = self.events.clone();
            let mut options = RunOptions {
                now: Utc::now(),
                silence: SILENCE,
                system_labels: Some(&self.system_labels),
                on_progress: &mut |progress: Progress| {
                    let _dropped_when_full = events.try_send(SyncEvent::Progress {
                        folder: progress.folder,
                        done: progress.done,
                        total: progress.total,
                    });
                },
            };
            let reported = sync_folder_at(
                session,
                self.account,
                folder,
                index,
                self.text_chain,
                self.stop,
                &mut options,
            )
            .await;
            match reported {
                Ok(report) => {
                    if folder.eq_ignore_ascii_case(INBOX) {
                        self.inbox_uid_next = report.uid_next;
                    }
                    self.announce(folder, &report).await?;
                }
                Err(
                    error @ (MailError::Unreachable(_)
                    | MailError::HostNotFound(_)
                    | MailError::Refused(_)
                    | MailError::TimedOut),
                ) => return Err(error),
                Err(error) => {
                    all_read = false;
                    if folder.eq_ignore_ascii_case(INBOX) {
                        // The old value would make the next EXAMINE look like news again and
                        // the loop retry at once; the next IDLE or poll tries again.
                        self.inbox_uid_next = None;
                    }
                    self.send(SyncEvent::Failed(error)).await?;
                }
            }
        }
        Ok(all_read)
    }

    async fn announce(&self, folder: &str, report: &SyncReport) -> Result<(), MailError> {
        if report.changed() {
            self.send(SyncEvent::Changed {
                folder: folder.to_owned(),
            })
            .await?;
        }
        Ok(())
    }

    /// A listener that is gone ends the sync: there is nobody to read the mails for.
    async fn send(&self, event: SyncEvent) -> Result<(), MailError> {
        self.events
            .send(event)
            .await
            .map_err(|_closed| MailError::Unreachable(Detail::default()))
    }
}

/// The folders to read, every folder the server lists, and its special folders.
type FoldersToSync = (
    Vec<String>,
    Vec<(String, String)>,
    Vec<(SpecialFolder, String)>,
);

/// The folders to read: those the account names (by the server's name or the shown one), else
/// every folder; for Gmail only `All Mail`, where every mail is once. The second part is every
/// folder the server lists, as the server's name and the shown one.
async fn folders_to_sync(
    session: &mut ImapSession,
    account: &MailAccount,
) -> Result<FoldersToSync, MailError> {
    let listed = list_selectable(session).await?;
    let system_labels = system_labels_of(&listed);
    let shown: Vec<(String, String)> = listed
        .iter()
        .map(|(name, _purposes)| (name.raw.clone(), name.display.clone()))
        .collect();
    if account.kind == MailKind::Gmail {
        let all_mail = listed
            .into_iter()
            .find(|(_name, purposes)| purposes.contains(&SpecialFolder::AllMail))
            .map(|(name, _purposes)| vec![name.raw])
            .ok_or_else(|| MailError::Protocol("the server has no All Mail folder".to_owned()))?;
        return Ok((all_mail, shown, system_labels));
    }
    let chosen = |name: &FolderName| {
        account.folders.is_empty()
            || account
                .folders
                .iter()
                .any(|wanted| *wanted == name.raw || *wanted == name.display)
    };
    let to_sync = listed
        .into_iter()
        .map(|(name, _purposes)| name)
        .filter(chosen)
        .map(|name| name.raw)
        .collect();
    Ok((inbox_first(to_sync), shown, system_labels))
}

/// The inbox is read before the other folders: it is what the mail tab opens on, and the
/// server lists the folders in its own order.
fn inbox_first(mut folders: Vec<String>) -> Vec<String> {
    folders.sort_by_key(|folder| !folder.eq_ignore_ascii_case(INBOX));
    folders
}

/// Waits on the inbox until it says something, the wait times out, or the stop comes.
async fn idle_inbox(
    mut session: ImapSession,
    stop: &mut StopSignal,
    synced_uid_next: Option<u32>,
) -> Result<(ImapSession, Wake), MailError> {
    let inbox = command(SILENCE, session.examine(INBOX)).await?;
    // What came between the last run and this EXAMINE is not announced by IDLE any more.
    if arrived_since(synced_uid_next, inbox.uid_next) {
        return Ok((session, Wake::NewData));
    }
    let mut handle = session.idle();
    command(SILENCE, handle.init()).await?;
    let answer = {
        let (waiting, interrupt) = handle.wait();
        let answer = tokio::select! {
            result = waiting => Some(result),
            _changed = stop.changed() => None,
        };
        drop(interrupt);
        answer
    };
    let back = command(SILENCE, handle.done()).await?;
    let woke = match answer {
        None => Wake::Stopped,
        Some(Ok(IdleResponse::NewData(_))) => Wake::NewData,
        Some(Ok(IdleResponse::Timeout | IdleResponse::ManualInterrupt)) => Wake::Poll,
        Some(Err(error)) => return Err(crate::connect::protocol_error(error)),
    };
    Ok((back, woke))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{arrived_since, full_run_due, inbox_first, POLL_EVERY};

    #[test]
    fn a_busy_inbox_does_not_keep_the_other_folders_from_their_run() {
        assert!(!full_run_due(Duration::from_secs(10)));
        assert!(full_run_due(POLL_EVERY));
    }

    #[test]
    fn mails_that_came_before_the_idle_began_are_noticed() {
        assert!(arrived_since(Some(5), Some(6)));
        assert!(!arrived_since(Some(5), Some(5)));
        assert!(!arrived_since(None, Some(6)));
        assert!(!arrived_since(Some(5), None));
    }

    #[test]
    fn the_inbox_is_read_first_and_the_rest_keeps_the_server_order() {
        let listed = ["Archive", "Deleted Items", "Inbox", "Sent Items"].map(str::to_owned);
        assert_eq!(
            inbox_first(listed.to_vec()),
            ["Inbox", "Archive", "Deleted Items", "Sent Items"]
        );
    }
}
