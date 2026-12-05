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
    /// Gets the address of the sign-in as soon as the browser is sent there.
    pub link: super::SignInLink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlookTokens {
    pub access: Secret,
    pub refresh: Secret,
    /// The address the browser sign-in was for, when Microsoft named one.
    pub address: Option<String>,
}

/// Connects, signs in and lists the folders; with a password it signs in to the outgoing server
/// as well, so a mailbox that reads but cannot send is found now. Blocks: run it on the
/// blocking pool.
pub fn check_connection(job: &CheckJob) -> Result<Vec<FolderName>, MailError> {
    let credential = match &job.login {
        Login::AppPassword(secret) => Credential::AppPassword(secret.expose()),
        Login::AccessToken(secret) => Credential::AccessToken(secret.expose()),
    };
    Handle::current().block_on(async {
        let info = ncrs_mail::test_connection(&job.account, &credential).await?;
        if matches!(job.login, Login::AppPassword(_)) {
            ncrs_mail::test_send_login(&job.account, &credential).await?;
        }
        Ok(info.folders)
    })
}

/// Opens the browser at Microsoft and waits for it to come back. Blocks: run it
/// on the blocking pool.
pub fn sign_in_outlook(job: &OutlookJob) -> Result<OutlookTokens, MailError> {
    let client = OAuthClient::microsoft()?;
    let (sign_in, code) = Handle::current().block_on(async {
        let mut random = SystemRandom;
        let sign_in = SignIn::begin(
            &client,
            redirect(),
            job.language,
            Some(&job.address),
            &mut random,
        )
        .await?;
        if let Ok(mut slot) = job.link.0.lock() {
            *slot = Some(sign_in.url().to_owned());
        }
        #[cfg(all(target_os = "macos", feature = "sandbox"))]
        let answer = super::app_scheme::expect_redirect();
        open_link(sign_in.url()).map_err(MailError::Protocol)?;
        #[cfg(all(target_os = "macos", feature = "sandbox"))]
        let code = {
            let url = super::app_scheme::wait_for_redirect(
                answer,
                SIGN_IN_TIMEOUT,
                job.cancel.notified(),
            )
            .await?;
            sign_in.code_from_redirect_url(&url)?
        };
        #[cfg(not(all(target_os = "macos", feature = "sandbox")))]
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
        address: tokens.signed_in_address,
    })
}

/// The App Store build may not listen on a port: the browser comes back
/// through the app's own URL.
#[cfg(all(target_os = "macos", feature = "sandbox"))]
fn redirect() -> Redirect {
    Redirect::AppScheme(super::app_scheme::REDIRECT_URI.to_owned())
}

#[cfg(not(all(target_os = "macos", feature = "sandbox")))]
fn redirect() -> Redirect {
    Redirect::Loopback
}

/// Opens `url` in the system's browser.
pub fn open_link(url: &str) -> Result<(), String> {
    SystemLauncher.launch(&system_open_command(url))
}
