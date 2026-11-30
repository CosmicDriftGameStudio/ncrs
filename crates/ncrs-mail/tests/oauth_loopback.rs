#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::future::pending;
use std::time::Duration;

use ncrs_i18n::Language;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use ncrs_mail::{LoopbackListener, MailError, OAuthClient, RandomSource, Redirect, SignIn};

const LONG: Duration = Duration::from_secs(30);

async fn browser(port: u16, target: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    answer
}

#[tokio::test]
async fn the_right_state_gives_the_code_and_the_browser_gets_a_page() {
    let listener = LoopbackListener::bind(Language::English).await.unwrap();
    let port = listener.port();
    let (code, page) = tokio::join!(
        listener.wait_for_code("st", LONG, pending()),
        browser(port, "/?code=a%2Fb&state=st")
    );
    assert_eq!(code.unwrap(), "a/b");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("signed in"), "{page}");
}

#[tokio::test]
async fn a_wrong_state_is_refused() {
    let listener = LoopbackListener::bind(Language::English).await.unwrap();
    let port = listener.port();
    let (code, page) = tokio::join!(
        listener.wait_for_code("st", LONG, pending()),
        browser(port, "/?code=abc&state=other")
    );
    assert!(matches!(code, Err(MailError::Protocol(_))), "{code:?}");
    assert!(page.contains("did not work"), "{page}");
}

#[tokio::test]
async fn a_refusal_in_the_browser_is_access_denied() {
    let listener = LoopbackListener::bind(Language::English).await.unwrap();
    let port = listener.port();
    let (code, _page) = tokio::join!(
        listener.wait_for_code("st", LONG, pending()),
        browser(
            port,
            "/?error=access_denied&error_description=nope&state=st"
        )
    );
    assert_eq!(code.unwrap_err(), MailError::AccessDenied);
}

#[tokio::test]
async fn a_request_for_something_else_is_skipped() {
    let listener = LoopbackListener::bind(Language::English).await.unwrap();
    let port = listener.port();
    let (code, (icon, _page)) =
        tokio::join!(listener.wait_for_code("st", LONG, pending()), async {
            let icon = browser(port, "/favicon.ico").await;
            let page = browser(port, "/?code=abc&state=st").await;
            (icon, page)
        });
    assert_eq!(code.unwrap(), "abc");
    assert!(icon.starts_with("HTTP/1.1 404"), "{icon}");
}

#[tokio::test(start_paused = true)]
async fn without_a_request_the_wait_times_out() {
    let listener = LoopbackListener::bind(Language::English).await.unwrap();
    let code = listener
        .wait_for_code("st", Duration::from_secs(300), pending())
        .await;
    assert_eq!(code.unwrap_err(), MailError::TimedOut);
}

#[tokio::test]
async fn cancelling_ends_the_wait() {
    let listener = LoopbackListener::bind(Language::English).await.unwrap();
    let code = listener.wait_for_code("st", LONG, async {}).await;
    assert_eq!(code.unwrap_err(), MailError::LoginCancelled);
}

struct Counting(u8);

impl RandomSource for Counting {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), MailError> {
        for byte in dest {
            self.0 = self.0.wrapping_add(1);
            *byte = self.0;
        }
        Ok(())
    }
}

#[tokio::test]
async fn a_loopback_sign_in_points_the_browser_back_to_its_own_port() {
    let client = OAuthClient::microsoft_with_client_id("cid").unwrap();
    let sign_in = SignIn::begin(
        &client,
        Redirect::Loopback,
        Language::English,
        None,
        &mut Counting(0),
    )
    .await
    .unwrap();
    assert!(sign_in.redirect_uri().starts_with("http://127.0.0.1:"));
    assert!(sign_in.url().contains("code_challenge_method=S256"));
    let port: u16 = sign_in
        .redirect_uri()
        .trim_start_matches("http://127.0.0.1:")
        .trim_end_matches('/')
        .parse()
        .unwrap();
    let state = sign_in
        .url()
        .split('&')
        .find_map(|pair| pair.strip_prefix("state="))
        .unwrap()
        .to_owned();
    let target = format!("/?code=xyz&state={state}");
    let (code, _page) = tokio::join!(
        sign_in.wait_for_code(LONG, pending()),
        browser(port, &target)
    );
    assert_eq!(code.unwrap(), "xyz");
}

#[tokio::test]
async fn an_app_scheme_sign_in_reads_the_answer_from_the_url_the_app_got() {
    let client = OAuthClient::microsoft_with_client_id("cid").unwrap();
    let sign_in = SignIn::begin(
        &client,
        Redirect::AppScheme("ncrs://mail-login".to_owned()),
        Language::English,
        None,
        &mut Counting(0),
    )
    .await
    .unwrap();
    assert_eq!(sign_in.redirect_uri(), "ncrs://mail-login");
    assert!(sign_in
        .url()
        .contains("redirect_uri=ncrs%3A%2F%2Fmail-login"));
    let state = sign_in
        .url()
        .split('&')
        .find_map(|pair| pair.strip_prefix("state="))
        .unwrap();
    assert_eq!(
        sign_in
            .code_from_redirect_url(&format!("ncrs://mail-login?code=c1&state={state}"))
            .unwrap(),
        "c1"
    );
    sign_in
        .code_from_redirect_url("ncrs://mail-login?code=c1&state=forged")
        .unwrap_err();
    assert!(matches!(
        sign_in.wait_for_code(LONG, pending()).await,
        Err(MailError::Protocol(_))
    ));
}
