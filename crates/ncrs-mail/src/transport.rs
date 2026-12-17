//! The connection to an IMAP server: TCP, then TLS from the first byte or
//! after STARTTLS. The plain variant exists only for the tests' fake server.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

use ncrs_config::config::{MailSecurity, MailServer};

use crate::error::{Detail, MailError};

const MAX_LINE_BYTES: usize = 8 * 1024;
const STARTTLS_TAG: &str = "a001";

#[derive(Debug)]
pub enum Transport {
    Tls(Box<TlsStream<TcpStream>>),
    #[cfg(feature = "test-support")]
    Plain(TcpStream),
}

impl AsyncRead for Transport {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Tls(stream) => Pin::new(&mut **stream).poll_read(cx, buf),
            #[cfg(feature = "test-support")]
            Self::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Transport {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Tls(stream) => Pin::new(&mut **stream).poll_write(cx, buf),
            #[cfg(feature = "test-support")]
            Self::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Tls(stream) => Pin::new(&mut **stream).poll_flush(cx),
            #[cfg(feature = "test-support")]
            Self::Plain(stream) => Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Tls(stream) => Pin::new(&mut **stream).poll_shutdown(cx),
            #[cfg(feature = "test-support")]
            Self::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
        }
    }
}

/// Connects to `server`. With `Tls` the greeting is still to be read; after
/// STARTTLS it was read before the upgrade, and the flag says so.
#[derive(Debug)]
pub struct Opened {
    pub transport: Transport,
    pub greeting_read: bool,
}

/// What a failed TCP connection means: a closed port, no answer, or no way there at all.
fn connect_failure(error: &io::Error, detail: Detail) -> MailError {
    match error.kind() {
        io::ErrorKind::ConnectionRefused => MailError::Refused(detail),
        io::ErrorKind::TimedOut => MailError::TimedOut,
        _ => MailError::Unreachable(detail),
    }
}

/// Looks the name up and connects; a name that does not resolve is told apart from a port that
/// is closed.
pub async fn connect_tcp(host: &str, port: u16) -> Result<TcpStream, MailError> {
    let server = format!("{host}:{port}");
    let addresses: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|error| MailError::HostNotFound(Detail::new(server.clone(), &error.to_string())))?
        .collect();
    if addresses.is_empty() {
        return Err(MailError::HostNotFound(Detail::new(
            server,
            "the name has no address",
        )));
    }
    let mut failure = io::Error::from(io::ErrorKind::NotConnected);
    for address in addresses {
        match TcpStream::connect(address).await {
            Ok(connection) => return Ok(connection),
            Err(error) => failure = error,
        }
    }
    Err(connect_failure(
        &failure,
        Detail::new(server, &failure.to_string()),
    ))
}

pub async fn open(server: &MailServer) -> Result<Opened, MailError> {
    let connection = connect_tcp(&server.host, server.port).await?;
    match server.security {
        MailSecurity::Tls => Ok(Opened {
            transport: upgrade(connection, &server.host).await?,
            greeting_read: false,
        }),
        MailSecurity::StartTls => {
            let negotiated = negotiate_starttls(connection).await?;
            Ok(Opened {
                transport: upgrade(negotiated, &server.host).await?,
                greeting_read: true,
            })
        }
    }
}

#[cfg(feature = "test-support")]
pub async fn open_plain(address: std::net::SocketAddr) -> Result<Opened, MailError> {
    let tcp = TcpStream::connect(address).await.map_err(|error| {
        let detail = Detail::new(address.to_string(), &error.to_string());
        connect_failure(&error, detail)
    })?;
    Ok(Opened {
        transport: Transport::Plain(tcp),
        greeting_read: false,
    })
}

async fn upgrade(tcp: TcpStream, host: &str) -> Result<Transport, MailError> {
    let name = ServerName::try_from(host.to_owned())
        .map_err(|_invalid| MailError::Protocol("the server name is not valid".to_owned()))?;
    let stream = TlsConnector::from(tls_config()?)
        .connect(name, tcp)
        .await
        .map_err(|error| MailError::Protocol(format!("TLS: {error}")))?;
    Ok(Transport::Tls(Box::new(stream)))
}

#[allow(
    deprecated,
    reason = "rustls 0.23.48 deprecates the ring provider for lacking post-quantum key exchange and names no replacement that keeps ring; mail servers do not need it"
)]
fn tls_config() -> Result<Arc<ClientConfig>, MailError> {
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| MailError::Protocol(format!("TLS: {error}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Reads the greeting, asks for STARTTLS and waits for the yes. Byte by byte,
/// so nothing of the TLS handshake is read into a buffer that is then lost.
async fn negotiate_starttls(mut tcp: TcpStream) -> Result<TcpStream, MailError> {
    let greeting = read_line(&mut tcp).await?;
    if !greeting.starts_with("* OK") {
        return Err(MailError::Protocol("the server did not greet".to_owned()));
    }
    tcp.write_all(format!("{STARTTLS_TAG} STARTTLS\r\n").as_bytes())
        .await
        .map_err(|error| MailError::Unreachable(Detail::said(&error.to_string())))?;
    loop {
        let line = read_line(&mut tcp).await?;
        if let Some(rest) = line.strip_prefix(STARTTLS_TAG) {
            return if rest.trim_start().starts_with("OK") {
                Ok(tcp)
            } else {
                Err(MailError::Protocol(
                    "the server does not offer STARTTLS".to_owned(),
                ))
            };
        }
    }
}

async fn read_line(tcp: &mut TcpStream) -> Result<String, MailError> {
    let mut line = Vec::new();
    loop {
        let byte = tcp
            .read_u8()
            .await
            .map_err(|error| MailError::Unreachable(Detail::said(&error.to_string())))?;
        if byte == b'\n' {
            break;
        }
        line.push(byte);
        if line.len() > MAX_LINE_BYTES {
            return Err(MailError::Protocol(
                "a line of the server is too long".to_owned(),
            ));
        }
    }
    Ok(String::from_utf8_lossy(&line)
        .trim_end_matches('\r')
        .to_owned())
}
