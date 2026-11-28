//! The answer of the browser sign-in in the App Store build, which may not
//! listen on a port: the system opens the app with its own URL, the app hands
//! that URL to the sign-in that waits for it.

use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use ncrs_mail::MailError;
use tokio::sync::oneshot;

/// The redirect registered at Microsoft and in the app's Info.plist.
pub const REDIRECT_URI: &str = "msauth.dev.cosmicdrift.ncrs://auth";

/// The sign-in that waits for its URL; a new sign-in replaces an older one.
static WAITING: Mutex<Option<oneshot::Sender<String>>> = Mutex::new(None);

/// Starts waiting; the receiver gets the next redirect URL.
pub fn expect_redirect() -> oneshot::Receiver<String> {
    let (sender, receiver) = oneshot::channel();
    *WAITING.lock().unwrap_or_else(|p| p.into_inner()) = Some(sender);
    receiver
}

/// Whether `url` is the redirect of the sign-in: the scheme and host, then
/// nothing, a path or a query.
pub fn is_redirect(url: &str) -> bool {
    url.strip_prefix(REDIRECT_URI)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?']))
}

/// Hands `url` to the waiting sign-in. False when it is not the redirect or
/// nobody waits.
pub fn deliver_redirect(url: &str) -> bool {
    if !is_redirect(url) {
        return false;
    }
    let waiting = WAITING.lock().unwrap_or_else(|p| p.into_inner()).take();
    waiting.is_some_and(|sender| sender.send(url.to_owned()).is_ok())
}

/// Waits for the URL, the timeout or the cancel of the dialog.
pub async fn wait_for_redirect(
    receiver: oneshot::Receiver<String>,
    timeout: Duration,
    cancel: impl Future<Output = ()>,
) -> Result<String, MailError> {
    tokio::select! {
        url = receiver => url.map_err(|_closed| MailError::LoginCancelled),
        () = tokio::time::sleep(timeout) => Err(MailError::TimedOut),
        () = cancel => Err(MailError::LoginCancelled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_redirect_reaches_the_waiting_sign_in_and_nothing_else_does() {
        let receiver = expect_redirect();
        assert!(!deliver_redirect("https://example.com/?code=x"));
        assert!(!deliver_redirect(
            "msauth.dev.cosmicdrift.ncrs://authx?code=x"
        ));
        assert!(deliver_redirect(
            "msauth.dev.cosmicdrift.ncrs://auth?code=abc&state=s"
        ));
        let url = wait_for_redirect(receiver, Duration::from_secs(5), std::future::pending())
            .await
            .unwrap();
        assert_eq!(url, "msauth.dev.cosmicdrift.ncrs://auth?code=abc&state=s");
        drop(expect_redirect());
        assert!(!deliver_redirect(
            "msauth.dev.cosmicdrift.ncrs://auth?code=x"
        ));
    }
}
