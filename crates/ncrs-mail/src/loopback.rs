//! The one request the browser makes when the user has signed in: a loopback
//! listener that reads it and answers with a small page.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use ncrs_i18n::{Language, Msg};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use crate::error::MailError;
use crate::oauth::answer_from_query;
use crate::query::parameters;

const MAX_REQUEST_BYTES: usize = 8 * 1024;
const MAX_HEADERS: usize = 32;
const READ_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct LoopbackListener {
    listener: TcpListener,
    port: u16,
    language: Language,
}

fn page(language: Language, message: Msg) -> String {
    format!(
        "<!doctype html><html lang=\"{}\"><meta charset=utf-8><title>ncrs</title><p>{}</html>",
        language.base().code(),
        language.text(message)
    )
}

enum Request {
    /// A request that carries the answer of the sign-in.
    Answer(String),
    Other,
    Malformed,
}

impl LoopbackListener {
    /// Listens on a free port of 127.0.0.1 only; the page the browser gets is in `language`.
    pub async fn bind(language: Language) -> Result<Self, MailError> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .await
            .map_err(|error| MailError::Protocol(format!("no loopback port: {error}")))?;
        let port = listener
            .local_addr()
            .map_err(|error| MailError::Protocol(format!("no loopback port: {error}")))?
            .port();
        Ok(Self {
            listener,
            port,
            language,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// Waits for the request that carries the answer and returns its code.
    /// Requests for anything else (a favicon, a stray connection) are answered
    /// and skipped. `cancel` ends the wait with `LoginCancelled`.
    pub async fn wait_for_code(
        &self,
        expected_state: &str,
        timeout: Duration,
        cancel: impl Future<Output = ()>,
    ) -> Result<String, MailError> {
        let waiting = tokio::time::timeout(timeout, self.serve_until_answer(expected_state));
        tokio::select! {
            outcome = waiting => outcome.unwrap_or(Err(MailError::TimedOut)),
            () = cancel => Err(MailError::LoginCancelled),
        }
    }

    async fn serve_until_answer(&self, expected_state: &str) -> Result<String, MailError> {
        loop {
            let Ok((mut stream, _peer)) = self.listener.accept().await else {
                continue;
            };
            let request = tokio::time::timeout(READ_TIMEOUT, read_request(&mut stream))
                .await
                .unwrap_or(Request::Malformed);
            match request {
                Request::Answer(query) => {
                    let outcome = answer_from_query(&query, expected_state);
                    let message = if outcome.is_ok() {
                        Msg::MailLoginPageDone
                    } else {
                        Msg::MailLoginPageFailed
                    };
                    respond(&mut stream, "200 OK", &page(self.language, message)).await;
                    return outcome;
                }
                Request::Other => {
                    let body = page(self.language, Msg::MailLoginPageNotFound);
                    respond(&mut stream, "404 Not Found", &body).await;
                }
                Request::Malformed => {
                    let body = page(self.language, Msg::MailLoginPageFailed);
                    respond(&mut stream, "400 Bad Request", &body).await;
                }
            }
        }
    }
}

async fn read_request(stream: &mut TcpStream) -> Request {
    let mut received: Vec<u8> = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
        let mut parsed = httparse::Request::new(&mut headers);
        match parsed.parse(&received) {
            Ok(httparse::Status::Complete(_)) => {
                let target_query = parsed
                    .path
                    .and_then(|path| path.split_once('?'))
                    .map(|(_path, query_text)| query_text);
                let is_answer = parsed.method == Some("GET")
                    && target_query.is_some_and(|query_text| {
                        parameters(query_text)
                            .iter()
                            .any(|(key, _)| matches!(key.as_str(), "code" | "error" | "state"))
                    });
                return match (is_answer, target_query) {
                    (true, Some(query)) => Request::Answer(query.to_owned()),
                    _ => Request::Other,
                };
            }
            Ok(httparse::Status::Partial) if received.len() < MAX_REQUEST_BYTES => {}
            Ok(httparse::Status::Partial) | Err(_) => return Request::Malformed,
        }
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return Request::Malformed,
            Ok(count) => received.extend_from_slice(chunk.get(..count).unwrap_or_default()),
        }
    }
}

async fn respond(stream: &mut TcpStream, status: &str, page: &str) {
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    // The browser may already have gone; the answer of the sign-in is read either way.
    let _written = stream.write_all(answer.as_bytes()).await;
    let _closed = stream.shutdown().await;
}
