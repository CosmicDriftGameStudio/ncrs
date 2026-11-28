//! What the dialog starts on a blocking thread: the check of the connection
//! and the sign-in in the browser. The app's tests replace both by fakes
//! through `Services`.

use std::sync::Arc;
use std::time::Duration;

use ncrs_ai::Secret;
use ncrs_config::config::MailAccount;
use ncrs_fs::{system_open_command, Launcher as _, SystemLauncher};
use ncrs_i18n::Language;
use ncrs_mail::{Credential, FolderName, MailError, OAuthClient, Redirect, SignIn, SystemRandom};
use tokio::runtime::Handle;
use tokio::sync::Notify;

/// How long the browser has to come back.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

/// What the check signs in with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    AppPassword(Secret),
    AccessToken(Secret),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckJob {
    pub account: MailAccount,
    pub login: Login,
}

#[derive(Debug, Clone)]
pub struct OutlookJob {
    pub address: String,
    pub language: Language,
    /// Pressing Cancel on the dialog ends the wait.
    pub cancel: Arc<Notify>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlookTokens {
    pub access: Secret,
    pub refresh: Secret,
}

/// Connects, signs in and lists the folders. Blocks: run it on the blocking pool.
pub fn check_connection(job: &CheckJob) -> Result<Vec<FolderName>, MailError> {
    let credential = match &job.login {
        Login::AppPassword(secret) => Credential::AppPassword(secret.expose()),
        Login::AccessToken(secret) => Credential::AccessToken(secret.expose()),
    };
    Handle::current()
        .block_on(ncrs_mail::test_connection(&job.account, &credential))
        .map(|info| info.folders)
}

/// Opens the browser at Microsoft and waits for it to come back. Blocks: run it
/// on the blocking pool.
pub fn sign_in_outlook(job: &OutlookJob) -> Result<OutlookTokens, MailError> {
    let client = OAuthClient::microsoft()?;
    let (sign_in, code) = Handle::current().block_on(async {
        let mut random = SystemRandom;
        let sign_in = SignIn::begin(
            &client,
            Redirect::Loopback,
            job.language,
            Some(&job.address),
            &mut random,
        )
        .await?;
        open_link(sign_in.url()).map_err(MailError::Protocol)?;
        let code = sign_in
            .wait_for_code(SIGN_IN_TIMEOUT, job.cancel.notified())
            .await?;
        Ok::<_, MailError>((sign_in, code))
    })?;
    let tokens = sign_in.finish(&client, &code)?;
    let refresh = tokens
        .refresh_token
        .as_ref()
        .ok_or_else(|| MailError::Protocol("no refresh token in the answer".to_owned()))?;
    Ok(OutlookTokens {
        access: Secret::new(tokens.access_token.to_string()),
        refresh: Secret::new(refresh.to_string()),
    })
}

/// Opens `url` in the system's browser.
pub fn open_link(url: &str) -> Result<(), String> {
    SystemLauncher.launch(&system_open_command(url))
}
