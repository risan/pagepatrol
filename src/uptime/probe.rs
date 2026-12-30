//! One check of a website: a new connection, a GET, and only the start of the answer. Nothing is kept for the next check,
//! neither a connection nor a TLS session: a session that goes on would hide that the certificate has expired.

use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::client::Resumption;
use rustls::pki_types::ServerName;
use rustls::{CertificateError, ClientConfig, RootCertStore};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio_rustls::TlsConnector;
use url::{Host, Position, Url};

/// For a whole check, with its redirects.
const TIME_LIMIT: Duration = Duration::from_secs(10);
/// For one of several IP addresses, so that a dead one leaves time for the next.
const ADDRESS_LIMIT: Duration = Duration::from_secs(3);
const MAX_ADDRESSES: usize = 4;
const MAX_REDIRECTS: usize = 5;
const MAX_HEAD: usize = 16 << 10;
const NO_ANSWER: &str = "No answer within 10 seconds";

pub struct Outcome {
    /// The milliseconds until the answer, or why the website counts as failed.
    pub result: Result<i64, String>,
    /// Whether a server proved with its certificate that it is the right one: then our own internet works.
    pub is_online: bool,
}

/// The time that is left. Waiting for a turn does not count.
struct Budget(Duration);

impl Budget {
    async fn spend<T>(&mut self, limit: Duration, work: impl Future<Output = T>) -> Option<T> {
        let begin = Instant::now();
        let result = tokio::time::timeout(limit.min(self.0), work).await.ok();

        self.0 = self.0.saturating_sub(begin.elapsed());

        result
    }
}

pub struct Probe {
    tls: TlsConnector,
    /// A lookup of a name takes one of the two threads for blocking work, so there is one at a time.
    lookups: Arc<Mutex<()>>,
}

impl Probe {
    /// With the certificate authorities that browsers trust.
    pub fn new() -> Probe {
        Probe::with_roots(RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()))
    }

    fn with_roots(roots: RootCertStore) -> Probe {
        let mut config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("the provider has the default versions")
            .with_root_certificates(roots)
            .with_no_client_auth();

        config.resumption = Resumption::disabled();

        Probe { tls: Arc::new(config).into(), lookups: Default::default() }
    }

    pub async fn check(&self, address: Url) -> Outcome {
        let mut budget = Budget(TIME_LIMIT);
        let mut is_online = false;
        let result = self.follow(address, &mut budget, &mut is_online).await;

        Outcome { result: result.map(|()| (TIME_LIMIT - budget.0).as_millis() as i64), is_online }
    }

    async fn follow(&self, mut address: Url, budget: &mut Budget, is_online: &mut bool) -> Result<(), String> {
        for _ in 0..=MAX_REDIRECTS {
            let answer = self.ask(&address, budget).await?;

            *is_online |= address.scheme() == "https";

            if answer.status >= 400 {
                return Err(format!("Answered with error {}", answer.status));
            }

            match answer.location.and_then(|location| address.join(&location).ok()) {
                // A redirect to another website is a good answer of this one.
                Some(next) if is_same_website(&address, &next) => address = next,
                _ => return Ok(()),
            }
        }

        Err("Too many redirects".to_string())
    }

    /// Whether a connection to one of `hosts`, such as `example.com:443`, works.
    pub async fn reaches_one_of(&self, hosts: &[String]) -> bool {
        for host in hosts {
            if let Ok(address) = Url::parse(&format!("https://{host}"))
                && self.connect(&address, &mut Budget(TIME_LIMIT)).await.is_ok()
            {
                return true;
            }
        }

        false
    }

    async fn ask(&self, address: &Url, budget: &mut Budget) -> Result<Answer, String> {
        let mut stream = self.connect(address, budget).await?;

        if address.scheme() == "http" {
            return budget.spend(TIME_LIMIT, exchange(&mut stream, address)).await.ok_or(NO_ANSWER)?;
        }

        let host = address.host_str().unwrap_or_default().trim_matches(['[', ']']).to_string();
        let name = ServerName::try_from(host).map_err(|_| "The address is not valid")?;
        let mut stream = budget
            .spend(TIME_LIMIT, self.tls.connect(name, stream))
            .await
            .ok_or(NO_ANSWER)?
            .map_err(|error| tls_reason(&error))?;

        budget.spend(TIME_LIMIT, exchange(&mut stream, address)).await.ok_or(NO_ANSWER)?
    }

    async fn connect(&self, address: &Url, budget: &mut Budget) -> Result<TcpStream, String> {
        let addresses = self.look_up(address, budget).await?;
        let mut reason = "The domain name has no address";

        for (index, socket) in addresses.iter().enumerate() {
            let limit = if index + 1 == addresses.len() { TIME_LIMIT } else { ADDRESS_LIMIT };

            reason = match budget.spend(limit, TcpStream::connect(socket)).await {
                Some(Ok(stream)) => return Ok(stream),
                Some(Err(error)) if error.kind() == io::ErrorKind::ConnectionRefused => {
                    "The server refused the connection"
                }
                Some(Err(_)) => "Could not connect to the server",
                None => NO_ANSWER,
            };
        }

        Err(reason.to_string())
    }

    async fn look_up(&self, address: &Url, budget: &mut Budget) -> Result<Vec<SocketAddr>, String> {
        let port = address.port_or_known_default().unwrap_or(443);
        let name = match address.host() {
            Some(Host::Ipv4(ip)) => return Ok(vec![(ip, port).into()]),
            Some(Host::Ipv6(ip)) => return Ok(vec![(ip, port).into()]),
            Some(Host::Domain(name)) => name.to_string(),
            None => return Err("The address is not valid".to_string()),
        };
        let turn = self.lookups.clone().lock_owned().await;
        // Measured on the thread, because a report or an email can keep both threads busy for a while.
        let (took, found) = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let begin = Instant::now();
            let found = (name.as_str(), port).to_socket_addrs().map(|all| all.take(MAX_ADDRESSES).collect::<Vec<_>>());

            (begin.elapsed(), found)
        })
        .await
        .expect("a lookup panicked");

        budget.0 = budget.0.saturating_sub(took);

        found.map_err(|_| "The domain name was not found".to_string())
    }
}

/// With or without "www.", on any port.
fn is_same_website(one: &Url, other: &Url) -> bool {
    fn bare(address: &Url) -> Option<&str> {
        let host = address.host_str()?;

        Some(host.strip_prefix("www.").unwrap_or(host))
    }

    matches!(other.scheme(), "http" | "https") && bare(one) == bare(other)
}

fn tls_reason(error: &io::Error) -> String {
    let cause = error.get_ref().and_then(|cause| cause.downcast_ref::<rustls::Error>());

    match cause {
        Some(rustls::Error::InvalidCertificate(
            CertificateError::Expired | CertificateError::ExpiredContext { .. },
        )) => "The certificate has expired",
        Some(rustls::Error::InvalidCertificate(_)) => "The certificate is not valid",
        _ => "Could not make a secure connection",
    }
    .to_string()
}

#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    /// Only of a redirect.
    location: Option<String>,
}

async fn exchange(stream: &mut (impl AsyncRead + AsyncWrite + Unpin), address: &Url) -> Result<Answer, String> {
    const CLOSED: &str = "The server closed the connection without an answer";

    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Mozilla/5.0 (compatible; PagePatrol uptime check)\r\nAccept: */*\r\nConnection: close\r\n\r\n",
        &address[Position::BeforePath..Position::AfterQuery],
        &address[Position::BeforeHost..Position::AfterPort],
    );
    let mut head = Vec::with_capacity(1024);

    stream.write_all(request.as_bytes()).await.map_err(|_| CLOSED)?;
    stream.flush().await.map_err(|_| CLOSED)?;

    loop {
        let has_ended = stream.read_buf(&mut head).await.map_err(|_| CLOSED)? == 0 || head.len() >= MAX_HEAD;

        if let Some(answer) = read_head(&head, has_ended) {
            return Ok(answer);
        }

        if has_ended {
            return Err(if head.is_empty() { CLOSED } else { "The answer is not a web page" }.to_string());
        }
    }
}

/// None when more is needed, or when it is no answer at all.
fn read_head(head: &[u8], has_ended: bool) -> Option<Answer> {
    let text = String::from_utf8_lossy(head);
    let (line, fields) = text.split_once('\n')?;
    let status = line.strip_prefix("HTTP/1.")?.split_ascii_whitespace().nth(1)?.parse().ok()?;

    if !(300..400).contains(&status) {
        return Some(Answer { status, location: None });
    }

    for field in fields.split_inclusive('\n') {
        if !field.ends_with('\n') {
            break;
        }

        if field.trim().is_empty() {
            return Some(Answer { status, location: None });
        }

        if let Some((name, value)) = field.split_once(':')
            && name.eq_ignore_ascii_case("location")
        {
            return Some(Answer { status, location: Some(value.trim().to_string()) });
        }
    }

    has_ended.then_some(Answer { status, location: None })
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::routing::get;
    use mcp_starter::test_support::tls::{CA_PEM, serve_https};
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;

    use super::*;

    async fn check(probe: &Probe, address: &str) -> Outcome {
        probe.check(Url::parse(address).unwrap()).await
    }

    #[tokio::test]
    async fn a_certificate_must_be_valid() {
        let address = serve_https(Router::new().route("/", get(|| async { "x".repeat(100_000) }))).await;
        let mut roots = RootCertStore::empty();

        roots.add(CertificateDer::from_pem_slice(CA_PEM).unwrap()).unwrap();

        let trusted = check(&Probe::with_roots(roots), &address).await;

        assert!(trusted.result.is_ok_and(|ms| ms < 5000) && trusted.is_online);

        let unknown = check(&Probe::new(), &address).await;

        assert_eq!(unknown.result, Err("The certificate is not valid".to_string()));
        assert!(!unknown.is_online);
    }

    #[tokio::test]
    async fn a_server_that_is_not_there_is_told_from_one_that_says_nothing() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let silent = async {
            drop(listener.accept().await.unwrap());
            drop(listener);
        };
        let probe = Probe::new();
        let (first, ()) = tokio::join!(check(&probe, &address), silent);

        assert_eq!(first.result, Err("The server closed the connection without an answer".to_string()));
        assert_eq!(check(&probe, &address).await.result, Err("The server refused the connection".to_string()));
    }

    #[tokio::test]
    async fn a_server_that_never_answers_does_not_hold_the_check() {
        // Connections wait in its queue.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = Url::parse(&format!("https://{}/", listener.local_addr().unwrap())).unwrap();
        let result = Probe::new().follow(address, &mut Budget(Duration::from_millis(50)), &mut false).await;

        assert_eq!(result, Err(NO_ANSWER.to_string()));
    }

    #[test]
    fn an_answer_is_read_as_soon_as_it_is_enough() {
        let answer = |status, location: Option<&str>| Some(Answer { status, location: location.map(String::from) });

        for (head, has_ended, expected) in [
            ("HTTP/1.1 20", false, None),
            ("HTTP/1.1 200 OK\r\n", false, answer(200, None)),
            ("HTTP/1.0 503\r\n", false, answer(503, None)),
            ("HTTP/1.1 302 Found\r\nLocation: /a", false, None),
            ("HTTP/1.1 302 Found\r\nLOCATION:  /a \r\n", false, answer(302, Some("/a"))),
            ("HTTP/1.1 304 Not Modified\r\n\r\nLocation: /body\r\n", false, answer(304, None)),
            ("HTTP/1.1 302 Found\r\nServer: x\r\n", true, answer(302, None)),
            ("SSH-2.0-OpenSSH_9\r\n", true, None),
            ("", true, None),
        ] {
            assert_eq!(read_head(head.as_bytes(), has_ended), expected, "{head}");
        }
    }

    #[test]
    fn www_is_the_same_website() {
        let is_same = |one: &str, other: &str| is_same_website(&Url::parse(one).unwrap(), &Url::parse(other).unwrap());

        assert!(is_same("http://a.com/", "https://www.a.com/x"));
        assert!(is_same("https://www.a.com/", "https://a.com/"));
        assert!(!is_same("https://a.com/", "https://login.a.com/"));
        assert!(!is_same("https://a.com/", "http://127.0.0.1/"));
        assert!(!is_same("https://a.com/", "file://a.com/"));
    }
}
