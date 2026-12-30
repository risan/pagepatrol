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

/// A lookup of a name takes one of the two threads for blocking work, so there is one at a time, also when the one before
/// belongs to a round that has ended.
static LOOKUP: Mutex<()> = Mutex::const_new(());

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

        Probe { tls: Arc::new(config).into() }
    }

    /// The milliseconds until the answer, or why the website counts as failed.
    pub async fn check(&self, address: Url) -> Result<i64, String> {
        let mut budget = Budget(TIME_LIMIT);

        self.follow(address, &mut budget).await?;

        Ok((TIME_LIMIT - budget.0).as_millis() as i64)
    }

    async fn follow(&self, mut address: Url, budget: &mut Budget) -> Result<(), String> {
        for _ in 0..=MAX_REDIRECTS {
            let answer = self.ask(&address, budget).await?;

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

    /// Whether one of `addresses` answers. With https its certificate proves that it was not a device on the way.
    pub async fn reaches_one_of(&self, addresses: &[String]) -> bool {
        for address in addresses {
            if let Ok(address) = Url::parse(address)
                && self.ask(&address, &mut Budget(TIME_LIMIT / 2)).await.is_ok()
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
        let turn = LOOKUP.lock().await;
        // Measured on the thread, because a report or an email can keep both threads busy for a while.
        let (took, found) = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let begin = Instant::now();
            let found = (name.as_str(), port).to_socket_addrs().map(|all| mixed(all.collect()));

            (begin.elapsed(), found)
        })
        .await
        .expect("a lookup panicked");

        budget.0 = budget.0.saturating_sub(took);

        found.map_err(|_| "The domain name was not found".to_string())
    }
}

/// The first addresses, IPv6 and IPv4 in turns, because often one of the two does not work at all.
fn mixed(all: Vec<SocketAddr>) -> Vec<SocketAddr> {
    let is_first_v6 = all.first().is_some_and(SocketAddr::is_ipv6);
    let (first, second): (Vec<_>, Vec<_>) = all.into_iter().partition(|address| address.is_ipv6() == is_first_v6);
    let mut mixed = Vec::with_capacity(MAX_ADDRESSES);

    for index in 0..MAX_ADDRESSES {
        mixed.extend(first.get(index));
        mixed.extend(second.get(index));
    }

    mixed.truncate(MAX_ADDRESSES);

    mixed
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
        let has_ended = stream.read_buf(&mut head).await.map_err(|_| CLOSED)? == 0;
        let is_full = head.len() >= MAX_HEAD;

        if let Some(answer) = read_head(&head, is_full) {
            return Ok(answer);
        }

        if has_ended || is_full {
            return Err(if head.is_empty() { CLOSED } else { "The answer is not a web page" }.to_string());
        }
    }
}

/// None when more is needed, or when it is no answer at all. `is_full` when no more is read.
fn read_head(head: &[u8], is_full: bool) -> Option<Answer> {
    let text = String::from_utf8_lossy(head);
    let mut rest = &*text;
    let (status, fields) = loop {
        let (line, fields) = rest.split_once('\n')?;
        let status: u16 = line.strip_prefix("HTTP/1.")?.split_ascii_whitespace().nth(1)?.parse().ok()?;

        match status {
            0..100 => return None,
            // Such as "103 Early Hints": the answer comes after it.
            100..200 => rest = rest.split_once("\r\n\r\n")?.1,
            _ => break (status, fields),
        }
    };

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

    is_full.then_some(Answer { status, location: None })
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::routing::get;
    use mcp_starter::test_support::tls::{CA_PEM, serve_https};
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;

    use super::*;

    async fn check(probe: &Probe, address: &str) -> Result<i64, String> {
        probe.check(Url::parse(address).unwrap()).await
    }

    #[tokio::test]
    async fn a_certificate_must_be_valid() {
        let address = serve_https(Router::new().route("/", get(|| async { "x".repeat(100_000) }))).await;
        let mut roots = RootCertStore::empty();

        roots.add(CertificateDer::from_pem_slice(CA_PEM).unwrap()).unwrap();

        let trusted = check(&Probe::with_roots(roots), &address).await;

        assert!(trusted.is_ok_and(|ms| ms < 5000));

        let unknown = check(&Probe::new(), &address).await;

        assert_eq!(unknown, Err("The certificate is not valid".to_string()));
        // So a device on the way that answers for everyone is no proof of internet either.
        assert!(!Probe::new().reaches_one_of(&[address]).await);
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

        assert_eq!(first, Err("The server closed the connection without an answer".to_string()));
        assert_eq!(check(&probe, &address).await, Err("The server refused the connection".to_string()));
    }

    #[tokio::test]
    async fn a_server_that_never_answers_does_not_hold_the_check() {
        // Connections wait in its queue.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = Url::parse(&format!("https://{}/", listener.local_addr().unwrap())).unwrap();
        let result = Probe::new().follow(address, &mut Budget(Duration::from_millis(50))).await;

        assert_eq!(result, Err(NO_ANSWER.to_string()));
    }

    #[test]
    fn an_answer_is_read_as_soon_as_it_is_enough() {
        let answer = |status, location: Option<&str>| Some(Answer { status, location: location.map(String::from) });

        for (head, is_full, expected) in [
            ("HTTP/1.1 20", false, None),
            ("HTTP/1.1 200 OK\r\n", false, answer(200, None)),
            ("HTTP/1.0 503\r\n", false, answer(503, None)),
            ("HTTP/1.1 302 Found\r\nLocation: /a", false, None),
            ("HTTP/1.1 302 Found\r\nLOCATION:  /a \r\n", false, answer(302, Some("/a"))),
            ("HTTP/1.1 304 Not Modified\r\n\r\nLocation: /body\r\n", false, answer(304, None)),
            ("HTTP/1.1 302 Found\r\nServer: x\r\n", false, None),
            ("HTTP/1.1 302 Found\r\nServer: x\r\n", true, answer(302, None)),
            ("HTTP/1.1 103 Early Hints\r\nLink: </a>\r\n", false, None),
            ("HTTP/1.1 103 Early Hints\r\nLink: </a>\r\n\r\n", false, None),
            (
                "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early Hints\r\n\r\nHTTP/1.1 503 Oops\r\n",
                false,
                answer(503, None),
            ),
            ("HTTP/1.1 0\r\n", true, None),
            ("SSH-2.0-OpenSSH_9\r\n", true, None),
            ("", true, None),
        ] {
            assert_eq!(read_head(head.as_bytes(), is_full), expected, "{head}");
        }
    }

    #[test]
    fn both_kinds_of_ip_addresses_are_tried() {
        let all =
            ["[::1]:1", "[::2]:1", "[::3]:1", "[::4]:1", "[::5]:1", "1.1.1.1:1"].map(|text| text.parse().unwrap());

        assert_eq!(mixed(all.to_vec()), [all[0], all[5], all[1], all[2]]);
        assert_eq!(mixed(vec![all[5]]), [all[5]]);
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
