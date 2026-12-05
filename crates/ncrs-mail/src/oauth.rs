//! Outlook sign-in: OAuth2 authorization code with PKCE on the Microsoft
//! identity platform, in the user's browser. Gmail has no part in it: it takes
//! an app password.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use zeroize::Zeroizing;

use ncrs_i18n::Language;

use crate::error::MailError;
use crate::loopback::LoopbackListener;
use crate::pkce::{random_state, Pkce};
use crate::query::{parameters, percent_encode};
use crate::random::RandomSource;
use crate::token::{post_token_form, TokenSet};

/// The ID of the app registration "ncrs" at Microsoft Entra (Cosmic Drift Game Studio).
pub const MICROSOFT_CLIENT_ID: &str = "b7d648ac-d1f0-4d0c-be71-2b7015125d4d";

const MICROSOFT_AUTHORIZE_URL: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const MICROSOFT_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
pub const OUTLOOK_SCOPES: &str = "https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send offline_access openid email";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthClient {
    client_id: String,
    authorize_url: String,
    token_url: String,
    scopes: String,
}

/// Where the browser sends the user back to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Redirect {
    /// A listener of this process on 127.0.0.1.
    Loopback,
    /// The app's own URL scheme, for the build that may not listen (the sandbox);
    /// the app receives the answer and hands it to
    /// [`SignIn::code_from_redirect_url`].
    AppScheme(String),
}

impl OAuthClient {
    pub fn microsoft() -> Result<Self, MailError> {
        Self::microsoft_with_client_id(MICROSOFT_CLIENT_ID)
    }

    pub fn microsoft_with_client_id(client_id: &str) -> Result<Self, MailError> {
        if client_id.trim().is_empty() {
            return Err(MailError::NotConfigured);
        }
        Ok(Self {
            client_id: client_id.trim().to_owned(),
            authorize_url: MICROSOFT_AUTHORIZE_URL.to_owned(),
            token_url: MICROSOFT_TOKEN_URL.to_owned(),
            scopes: OUTLOOK_SCOPES.to_owned(),
        })
    }

    /// The URL the browser opens: it asks the user to sign in and allow ncrs.
    pub fn authorization_url(
        &self,
        redirect_uri: &str,
        state: &str,
        challenge: &str,
        login_hint: Option<&str>,
    ) -> String {
        let mut pairs: Vec<(&str, &str)> = vec![
            ("client_id", self.client_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", redirect_uri),
            ("response_mode", "query"),
            ("scope", self.scopes.as_str()),
            ("state", state),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
        ];
        if let Some(hint) = login_hint {
            pairs.push(("login_hint", hint));
        }
        let query: Vec<String> = pairs
            .iter()
            .map(|(key, value)| format!("{key}={}", percent_encode(value)))
            .collect();
        format!("{}?{}", self.authorize_url, query.join("&"))
    }

    /// Blocks; run it on the blocking pool.
    pub fn exchange_code(
        &self,
        code: &str,
        verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenSet, MailError> {
        post_token_form(
            &self.token_url,
            &[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect_uri),
                ("code_verifier", verifier),
                ("scope", self.scopes.as_str()),
            ],
        )
    }

    /// A new access token from the saved refresh token. A refresh token the
    /// server no longer accepts is `LoginExpired`. Blocks; run it on the
    /// blocking pool.
    pub fn refresh(&self, refresh_token: &str) -> Result<TokenSet, MailError> {
        post_token_form(
            &self.token_url,
            &[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("scope", self.scopes.as_str()),
            ],
        )
    }
}

/// One sign-in in progress: what the browser opens and what is needed to finish it.
pub struct SignIn {
    url: String,
    redirect_uri: String,
    state: String,
    verifier: Zeroizing<String>,
    listener: Option<LoopbackListener>,
}

impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignIn")
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

impl SignIn {
    /// The address the browser opens.
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    pub async fn begin(
        client: &OAuthClient,
        redirect: Redirect,
        language: Language,
        login_hint: Option<&str>,
        random: &mut dyn RandomSource,
    ) -> Result<Self, MailError> {
        let (listener, redirect_uri) = match redirect {
            Redirect::Loopback => {
                let listener = LoopbackListener::bind(language).await?;
                let uri = listener.redirect_uri();
                (Some(listener), uri)
            }
            Redirect::AppScheme(uri) => (None, uri),
        };
        let pkce = Pkce::generate(random)?;
        let state = random_state(random)?;
        let url = client.authorization_url(&redirect_uri, &state, &pkce.challenge, login_hint);
        Ok(Self {
            url,
            redirect_uri,
            state,
            verifier: pkce.verifier,
            listener,
        })
    }

    /// Waits until the browser comes back to the loopback listener. With
    /// `Redirect::AppScheme` there is nothing to wait for here.
    pub async fn wait_for_code(
        &self,
        timeout: Duration,
        cancel: impl Future<Output = ()>,
    ) -> Result<String, MailError> {
        match &self.listener {
            Some(listener) => listener.wait_for_code(&self.state, timeout, cancel).await,
            None => Err(MailError::Protocol(
                "this sign-in is answered through the app's own URL".to_owned(),
            )),
        }
    }

    /// The code in the URL the app was opened with after the sign-in.
    pub fn code_from_redirect_url(&self, url: &str) -> Result<String, MailError> {
        let query = url.split_once('?').map_or("", |(_address, query)| query);
        answer_from_query(query, &self.state)
    }

    /// Blocks; run it on the blocking pool.
    pub fn finish(&self, client: &OAuthClient, code: &str) -> Result<TokenSet, MailError> {
        client.exchange_code(code, &self.verifier, &self.redirect_uri)
    }
}

/// The code in the query of the answer, after the state and a refusal were checked.
pub fn answer_from_query(query: &str, expected_state: &str) -> Result<String, MailError> {
    let pairs = parameters(query);
    let value = |name: &str| {
        pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    if value("state") != Some(expected_state) {
        return Err(MailError::Protocol(
            "the sign-in answer belongs to another sign-in".to_owned(),
        ));
    }
    if let Some(error) = value("error") {
        return Err(match error {
            "access_denied" => MailError::AccessDenied,
            other => MailError::Protocol(format!("the sign-in was refused: {other}")),
        });
    }
    value("code")
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| MailError::Protocol("the sign-in answer has no code".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_client_id_there_is_no_sign_in() {
        assert_eq!(
            OAuthClient::microsoft_with_client_id("  ").unwrap_err(),
            MailError::NotConfigured
        );
    }

    #[test]
    fn the_authorization_url_carries_pkce_state_and_scopes() {
        let client = OAuthClient::microsoft_with_client_id("cid").unwrap();
        let url =
            client.authorization_url("http://127.0.0.1:5000/", "st", "ch", Some("a@outlook.de"));
        assert!(url.starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?"));
        for part in [
            "client_id=cid",
            "response_type=code",
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A5000%2F",
            "state=st",
            "code_challenge=ch",
            "code_challenge_method=S256",
            "login_hint=a%40outlook.de",
            "IMAP.AccessAsUser.All",
            "SMTP.Send",
            "offline_access",
            "openid",
            "email",
        ] {
            assert!(url.contains(part), "{part} in {url}");
        }
    }

    #[test]
    fn the_answer_is_checked() {
        assert_eq!(answer_from_query("code=abc&state=s", "s").unwrap(), "abc");
        assert_eq!(
            answer_from_query("error=access_denied&state=s", "s").unwrap_err(),
            MailError::AccessDenied
        );
        assert!(matches!(
            answer_from_query("code=abc&state=other", "s"),
            Err(MailError::Protocol(_))
        ));
        assert!(matches!(
            answer_from_query("code=abc", "s"),
            Err(MailError::Protocol(_))
        ));
        assert!(matches!(
            answer_from_query("state=s", "s"),
            Err(MailError::Protocol(_))
        ));
    }
}
