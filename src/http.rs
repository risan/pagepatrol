//! Small helpers for requests and responses.

use std::pin::Pin;
use std::task::{Context, Poll, ready};

use axum::body::{Body, Bytes, HttpBody, to_bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http_body::Frame;
use serde::Serialize;
use serde_json::{Map, Value, json};

/// An unexpected failure: logged, and answered with a bare 500.
pub struct Failure(String);

impl<E: std::error::Error> From<E> for Failure {
    fn from(error: E) -> Failure {
        Failure(error.to_string())
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        eprintln!("request failed: {}", self.0);

        error(StatusCode::INTERNAL_SERVER_ERROR, "Internal error")
    }
}

pub type Answer = Result<Response, Failure>;

pub fn json(status: StatusCode, body: &impl Serialize) -> Response {
    let bytes = serde_json::to_vec(body).expect("the answer is plain data");

    (status, [(header::CONTENT_TYPE, "application/json; charset=utf-8")], bytes).into_response()
}

pub fn ok(body: &impl Serialize) -> Answer {
    Ok(json(StatusCode::OK, body))
}

pub fn error(status: StatusCode, message: &str) -> Response {
    json(status, &json!({ "error": message }))
}

pub fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    response
}

/// Lets a page of any website read the answer.
pub fn cors(mut response: Response) -> Response {
    response.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));

    response
}

pub enum BodyError {
    TooLarge,
    Broken,
}

/// The body as bytes, or an error as soon as it passes `limit`.
pub async fn read_body(request: Request<Body>, limit: usize) -> Result<Bytes, BodyError> {
    to_bytes(request.into_body(), limit).await.map_err(|error| {
        let too_large =
            std::error::Error::source(&error).is_some_and(|cause| cause.to_string().contains("length limit"));

        if too_large { BodyError::TooLarge } else { BodyError::Broken }
    })
}

/// A body that ends after `left` bytes, whatever comes.
struct Cut {
    body: Body,
    left: usize,
}

impl HttpBody for Cut {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        if self.left == 0 {
            return Poll::Ready(None);
        }

        let frame = ready!(Pin::new(&mut self.body).poll_frame(context));

        Poll::Ready(frame.map(|frame| {
            frame.map(|frame| {
                frame.map_data(|mut data| {
                    data.truncate(self.left);
                    self.left -= data.len();

                    data
                })
            })
        }))
    }
}

/// Middleware: the handler gets the first `limit` bytes of the body.
pub async fn cut_body(State(limit): State<usize>, request: Request<Body>, next: Next) -> Response {
    next.run(request.map(|body| Body::new(Cut { body, left: limit }))).await
}

pub fn json_object(bytes: &[u8]) -> Option<Map<String, Value>> {
    match serde_json::from_slice(bytes) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

pub fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default()
}

/// The visitor's address. Only cloudflared or a reverse proxy on this machine can reach the server from outside, so
/// its header is trusted; see docs/setup.md.
pub fn client_ip(headers: &HeaderMap) -> &str {
    for name in ["cf-connecting-ip", "x-real-ip"] {
        let value = header(headers, name);

        if !value.is_empty() {
            return value;
        }
    }

    "127.0.0.1"
}

/// Whether a browser sent the request from a page of this server itself.
pub fn same_origin(headers: &HeaderMap) -> bool {
    let host = header(headers, "host");
    let origin = header(headers, "origin");

    !host.is_empty()
        && origin
            .strip_prefix("https://")
            .or_else(|| origin.strip_prefix("http://"))
            .is_some_and(|authority| authority.eq_ignore_ascii_case(host))
}

/// The query of an address, decoded. The first value of a name wins.
pub struct Query(Vec<(String, String)>);

impl Query {
    pub fn of(request: &Request<Body>) -> Query {
        Query::parse(request.uri().query().unwrap_or_default())
    }

    pub fn parse(text: &str) -> Query {
        Query(url::form_urlencoded::parse(text.as_bytes()).into_owned().collect())
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs.iter().map(|(name, value)| (name.parse().unwrap(), HeaderValue::from_static(value))).collect()
    }

    #[test]
    fn only_the_same_host_is_the_same_origin() {
        assert!(same_origin(&headers(&[("host", "a.com"), ("origin", "https://a.com")])));
        assert!(same_origin(&headers(&[("host", "10.0.0.2:8090"), ("origin", "http://10.0.0.2:8090")])));
        assert!(!same_origin(&headers(&[("host", "a.com"), ("origin", "https://b.com")])));
        assert!(!same_origin(&headers(&[("host", "a.com"), ("origin", "https://a.com.b.com")])));
        assert!(!same_origin(&headers(&[("host", "a.com"), ("origin", "null")])));
        assert!(!same_origin(&headers(&[("host", "a.com")])));
    }

    #[tokio::test]
    async fn a_large_body_is_told_from_a_broken_one() {
        let request = || Request::new(Body::from(vec![b'x'; 11]));

        assert!(matches!(read_body(request(), 10).await, Err(BodyError::TooLarge)));
        assert_eq!(read_body(request(), 11).await.ok().unwrap().len(), 11);
    }
}
