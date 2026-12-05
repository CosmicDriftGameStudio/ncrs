use std::fmt;
use std::time::Duration;

use jsonc_parser::{parse_to_value, JsonValue, ParseOptions};
use zeroize::Zeroizing;

use crate::error::{Detail, MailError};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_ANSWER_BYTES: u64 = 64 * 1024;

/// What the token endpoint hands out.
pub struct TokenSet {
    pub access_token: Zeroizing<String>,
    /// Absent when the server keeps the old one valid.
    pub refresh_token: Option<Zeroizing<String>>,
    pub expires_in_seconds: u64,
    /// The address the sign-in was for, read from the `id_token`. For display only: the token is
    /// not verified and never decides what an account may do.
    pub signed_in_address: Option<String>,
}

impl fmt::Debug for TokenSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenSet")
            .field("expires_in_seconds", &self.expires_in_seconds)
            .finish_non_exhaustive()
    }
}

/// Reads the answer of the token endpoint. `error` in it decides over the
/// status: an invalid or expired grant is the user's sign-in that ran out.
pub fn parse_token_response(status: u16, body: &str) -> Result<TokenSet, MailError> {
    let parsed = parse_to_value(body, &ParseOptions::default())
        .map_err(|_broken| MailError::Protocol("the token answer is not JSON".to_owned()))?;
    let Some(JsonValue::Object(mut answer)) = parsed else {
        return Err(MailError::Protocol(
            "the token answer is not an object".to_owned(),
        ));
    };
    if let Some(error) = answer.take_string("error") {
        return Err(match error.as_ref() {
            "invalid_grant" => MailError::LoginExpired,
            "access_denied" => MailError::AccessDenied,
            "invalid_client" | "unauthorized_client" => MailError::NotConfigured,
            other => MailError::Protocol(format!("the token endpoint refused: {other}")),
        });
    }
    if !(200..300).contains(&status) {
        return Err(MailError::Protocol(format!(
            "the token endpoint answered {status}"
        )));
    }
    let access_token = answer
        .take_string("access_token")
        .map(|token| Zeroizing::new(token.into_owned()))
        .ok_or_else(|| MailError::Protocol("the token answer has no access_token".to_owned()))?;
    let refresh_token = answer
        .take_string("refresh_token")
        .map(|token| Zeroizing::new(token.into_owned()));
    let expires_in_seconds = answer
        .get_number("expires_in")
        .and_then(|number| number.parse().ok())
        .or_else(|| {
            answer
                .get_string("expires_in")
                .and_then(|text| text.parse().ok())
        })
        .ok_or_else(|| MailError::Protocol("the token answer has no expires_in".to_owned()))?;
    let signed_in_address = answer
        .get_string("id_token")
        .and_then(|token| address_from_id_token(token.as_ref()));
    Ok(TokenSet {
        access_token,
        refresh_token,
        expires_in_seconds,
        signed_in_address,
    })
}

/// The address in the claims of an `id_token`: `email`, else `preferred_username`. The token comes
/// from the token endpoint over TLS and is only read for the line "Signed in as"; a token that
/// does not parse gives no address.
fn address_from_id_token(token: &str) -> Option<String> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;

    let claims = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(claims.trim_end_matches('=')).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let Some(JsonValue::Object(object)) = parse_to_value(text, &ParseOptions::default()).ok()?
    else {
        return None;
    };
    ["email", "preferred_username"]
        .into_iter()
        .find_map(|claim| object.get_string(claim))
        .map(|address| address.trim().to_owned())
        .filter(|address| !address.is_empty())
}

/// Blocks; run it on the blocking pool.
pub fn post_token_form(url: &str, form: &[(&str, &str)]) -> Result<TokenSet, MailError> {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .post(url)
        .send_form(form.iter().copied())
        .map_err(network_error)?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER_BYTES)
        .read_to_string()
        .map_err(network_error)?;
    parse_token_response(status, &body)
}

fn network_error(error: ureq::Error) -> MailError {
    match error {
        ureq::Error::Timeout(_) => MailError::TimedOut,
        ureq::Error::HostNotFound => MailError::HostNotFound(Detail::default()),
        ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
            MailError::Unreachable(Detail::default())
        }
        other => MailError::Protocol(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_answer_is_read() {
        let body = r#"{"token_type":"Bearer","scope":"https://outlook.office.com/IMAP.AccessAsUser.All","expires_in":3599,"ext_expires_in":3599,"access_token":"AT","refresh_token":"RT"}"#;
        let tokens = parse_token_response(200, body).unwrap();
        assert_eq!(tokens.access_token.as_str(), "AT");
        assert_eq!(
            tokens.refresh_token.as_deref().map(String::as_str),
            Some("RT")
        );
        assert_eq!(tokens.expires_in_seconds, 3599);
    }

    #[test]
    fn an_answer_without_a_refresh_token_is_fine() {
        let tokens =
            parse_token_response(200, r#"{"access_token":"AT","expires_in":"60"}"#).unwrap();
        assert!(tokens.refresh_token.is_none());
        assert_eq!(tokens.expires_in_seconds, 60);
    }

    #[test]
    fn an_expired_grant_means_the_login_expired() {
        let body = r#"{"error":"invalid_grant","error_description":"AADSTS70008: The refresh token has expired."}"#;
        assert_eq!(
            parse_token_response(400, body).unwrap_err(),
            MailError::LoginExpired
        );
    }

    #[test]
    fn other_errors_are_told_apart() {
        assert_eq!(
            parse_token_response(400, r#"{"error":"access_denied"}"#).unwrap_err(),
            MailError::AccessDenied
        );
        assert_eq!(
            parse_token_response(401, r#"{"error":"invalid_client"}"#).unwrap_err(),
            MailError::NotConfigured
        );
        assert!(matches!(
            parse_token_response(500, "<html>").unwrap_err(),
            MailError::Protocol(_)
        ));
        assert!(matches!(
            parse_token_response(500, "{}").unwrap_err(),
            MailError::Protocol(_)
        ));
        assert!(matches!(
            parse_token_response(200, r#"{"expires_in":1}"#).unwrap_err(),
            MailError::Protocol(_)
        ));
    }

    fn id_token(claims: &str) -> String {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine as _;
        format!(
            "{}.{}.signature",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#),
            URL_SAFE_NO_PAD.encode(claims)
        )
    }

    fn answer_with(id_token: &str) -> String {
        format!(r#"{{"access_token":"AT","expires_in":60,"id_token":"{id_token}"}}"#)
    }

    #[test]
    fn the_address_comes_from_the_email_claim_of_the_id_token() {
        let token = id_token(r#"{"email":"alex@example.org","preferred_username":"other"}"#);
        let tokens = parse_token_response(200, &answer_with(&token)).unwrap();
        assert_eq!(
            tokens.signed_in_address.as_deref(),
            Some("alex@example.org")
        );
    }

    #[test]
    fn without_an_email_claim_the_preferred_username_is_the_address() {
        let token = id_token(r#"{"preferred_username":"alex@example.org"}"#);
        let tokens = parse_token_response(200, &answer_with(&token)).unwrap();
        assert_eq!(
            tokens.signed_in_address.as_deref(),
            Some("alex@example.org")
        );
    }

    #[test]
    fn an_id_token_without_a_claim_or_a_broken_one_gives_no_address() {
        for broken in [
            id_token(r#"{"name":"Marc"}"#),
            id_token("not json"),
            "only-one-part".to_owned(),
            "a.%%%.c".to_owned(),
            String::new(),
        ] {
            let tokens = parse_token_response(200, &answer_with(&broken)).unwrap();
            assert_eq!(tokens.signed_in_address, None, "{broken}");
        }
        let tokens = parse_token_response(200, r#"{"access_token":"AT","expires_in":1}"#).unwrap();
        assert_eq!(tokens.signed_in_address, None);
    }

    #[test]
    fn debug_never_shows_a_token() {
        let tokens =
            parse_token_response(200, r#"{"access_token":"AT-SECRET","expires_in":1}"#).unwrap();
        assert!(!format!("{tokens:?}").contains("AT-SECRET"));
    }
}
