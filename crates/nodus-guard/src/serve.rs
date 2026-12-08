// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Transport T2: HTTP/1 and JSON on a listening point (specification §5.0 and §5.2; B2
//! PR 263, `b2_guard::v2`).
//!
//! - `GET /v2/capabilities`, `POST /v2/screen`, `/v2/language`, `/v2/translate`,
//!   `/v2/correct`; `GET /metrics` (OpenMetrics, counts and durations only).
//! - The access key, when set (`B2_AI_KEY`), in `Authorization: Bearer <key>`; else 401.
//! - 400 `{"error":"version"}` for another version; 413 `too_large`; 503 `busy` with
//!   `retry_after_s` when the models are all at work; 404 `unsupported`.
//! - One request per connection. Nothing of a content is written anywhere: the journal
//!   (standard error) holds the operation, the status and the duration.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use guard_engine::text::TextTools;
use guard_engine::{Cascade, MAX_FILE_BYTES};
use guard_wire::v2::{self, Capabilities, ScreenRequest};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

/// The environment variable that holds the access key (B2: `v2::KEY_ENV`).
pub const KEY_ENV: &str = "B2_AI_KEY";

/// The largest body: a file of [`MAX_FILE_BYTES`] in base64, and the rest of the request.
const MAX_BODY: u64 = MAX_FILE_BYTES / 3 * 4 + 1024 * 1024;

/// The largest head of a request.
const MAX_HEAD: usize = 16 * 1024;

/// Connections open at once; above, an answer 503 at once.
const MAX_CONNECTIONS: usize = 64;

/// How long a client may take to send its request or read the answer.
const IO_TIMEOUT: Duration = Duration::from_secs(30);

/// What the client is told to wait when the service is busy.
const RETRY_AFTER_S: u32 = 5;

/// An answer: status and JSON (or text) body.
#[derive(Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: String,
    pub content_type: &'static str,
}

impl Response {
    fn json(status: u16, body: &impl Serialize) -> Response {
        Response {
            status,
            body: serde_json::to_string(body).unwrap_or_else(|_| "{}".into()),
            content_type: "application/json",
        }
    }

    fn error(status: u16, error: &str) -> Response {
        Response::json(status, &json!({ "error": error }))
    }
}

/// Counts and durations, per operation and status. No content, no client.
#[derive(Default)]
struct Metrics {
    requests: BTreeMap<(&'static str, u16), u64>,
    seconds: BTreeMap<&'static str, f64>,
}

/// The service: what it checks, with which models, and who may ask.
pub struct Service {
    cascade: Cascade,
    capabilities: Capabilities,
    tools: Option<TextTools>,
    key: Option<String>,
    max_parallel: usize,
    working: AtomicUsize,
    metrics: Mutex<Metrics>,
}

impl Service {
    pub fn new(
        cascade: Cascade,
        capabilities: Capabilities,
        tools: Option<TextTools>,
        key: Option<String>,
        max_parallel: usize,
    ) -> Service {
        Service {
            cascade,
            capabilities,
            tools,
            key,
            max_parallel: max_parallel.max(1),
            working: AtomicUsize::new(0),
            metrics: Mutex::default(),
        }
    }

    /// One request whose body is already read (tests, and the analysis node of T3).
    /// `auth` is the `Authorization` header. A `POST` waits for no model: when
    /// `--max-parallel` requests are at work, the answer is 503 at once.
    pub fn handle(&self, method: &str, path: &str, auth: Option<&str>, body: &[u8]) -> Response {
        let start = Instant::now();
        if method == "POST" && !self.reserve() {
            let r = busy();
            self.record(path, r.status, start);
            return r;
        }
        let r = self.answer(method, path, auth, body, start);
        if method == "POST" {
            self.release();
        }
        r
    }

    /// Takes a place among the `--max-parallel` requests at work.
    fn reserve(&self) -> bool {
        if self.working.fetch_add(1, Ordering::SeqCst) >= self.max_parallel {
            self.working.fetch_sub(1, Ordering::SeqCst);
            return false;
        }
        true
    }

    fn release(&self) {
        self.working.fetch_sub(1, Ordering::SeqCst);
    }

    /// A request whose place is taken (for a `POST`).
    fn answer(
        &self,
        method: &str,
        path: &str,
        auth: Option<&str>,
        body: &[u8],
        start: Instant,
    ) -> Response {
        let response = self.route(method, path, auth, body);
        self.record(path, response.status, start);
        response
    }

    /// One line in the journal and the metrics: operation, status, duration.
    fn record(&self, path: &str, status: u16, start: Instant) {
        let op = operation(path);
        if let Ok(mut m) = self.metrics.lock() {
            *m.requests.entry((op, status)).or_default() += 1;
            *m.seconds.entry(op).or_default() += start.elapsed().as_secs_f64();
        }
        eprintln!(
            "nodus-guard: {op} {status} {} ms",
            start.elapsed().as_millis()
        );
    }

    fn route(&self, method: &str, path: &str, auth: Option<&str>, body: &[u8]) -> Response {
        if let Some(key) = &self.key {
            let given = auth.and_then(|a| a.strip_prefix("Bearer ")).unwrap_or("");
            if !same(given.trim().as_bytes(), key.as_bytes()) {
                return Response::error(401, "key");
            }
        }
        match (method, path) {
            ("GET", "/v2/capabilities") => Response::json(200, &self.capabilities),
            ("GET", "/metrics") => self.metrics(),
            ("POST", "/v2/screen") => self.screen(body),
            ("POST", "/v2/language") => self.text(body, "ai.language", |t, r| t.language(r)),
            ("POST", "/v2/translate") => self.text(body, "ai.translate", |t, r| t.translate(r)),
            ("POST", "/v2/correct") => self.text(body, "ai.correct", |t, r| t.correct(r)),
            (_, "/v2/capabilities" | "/metrics" | "/v2/screen" | "/v2/language")
            | (_, "/v2/translate" | "/v2/correct") => Response::error(405, "method"),
            _ => Response::error(404, "unsupported"),
        }
    }

    fn screen(&self, body: &[u8]) -> Response {
        let req: ScreenRequest = match parse(body, "ai.screen") {
            Ok(r) => r,
            Err(e) => return e,
        };
        if let Err(e) = req.validate() {
            return Response::json(400, &e);
        }
        if req.media.as_ref().is_some_and(|m| m.size > MAX_FILE_BYTES) {
            return Response::error(413, "too_large");
        }
        Response::json(200, &self.cascade.screen(&req))
    }

    fn text<R: DeserializeOwned, A: Serialize>(
        &self,
        body: &[u8],
        kind: &str,
        f: impl FnOnce(&TextTools, &R) -> Result<A, String>,
    ) -> Response {
        let Some(tools) = &self.tools else {
            return Response::error(404, "unsupported");
        };
        let req: R = match parse(body, kind) {
            Ok(r) => r,
            Err(e) => return e,
        };
        match f(tools, &req) {
            Ok(a) => Response::json(200, &a),
            Err(e) if e.starts_with("text: more than") => Response::error(413, "too_large"),
            Err(e) if e.starts_with("text:") || e.contains("not a language code") => {
                Response::error(400, "request")
            }
            // The reason stays in the journal of the service, never the content.
            Err(e) => {
                eprintln!("nodus-guard: {kind}: {e}");
                Response::error(500, "failed")
            }
        }
    }

    fn metrics(&self) -> Response {
        let mut s = String::from("# TYPE nodus_guard_requests counter\n");
        let m = self.metrics.lock().map(|m| {
            (
                m.requests.clone(),
                m.seconds.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>(),
            )
        });
        let (requests, seconds) = m.unwrap_or_default();
        for ((op, status), n) in requests {
            s.push_str(&format!(
                "nodus_guard_requests_total{{op=\"{op}\",status=\"{status}\"}} {n}\n"
            ));
        }
        s.push_str("# TYPE nodus_guard_request_seconds counter\n");
        for (op, secs) in seconds {
            s.push_str(&format!(
                "nodus_guard_request_seconds_total{{op=\"{op}\"}} {secs:.3}\n"
            ));
        }
        s.push_str("# TYPE nodus_guard_working gauge\n");
        s.push_str(&format!(
            "nodus_guard_working {}\n",
            self.working.load(Ordering::SeqCst)
        ));
        s.push_str("# EOF\n");
        Response {
            status: 200,
            body: s,
            content_type: "application/openmetrics-text; version=1.0.0; charset=utf-8",
        }
    }
}

/// The operation of a path, for the journal and the metrics.
fn operation(path: &str) -> &'static str {
    match path {
        "/v2/capabilities" => "capabilities",
        "/v2/screen" => "screen",
        "/v2/language" => "language",
        "/v2/translate" => "translate",
        "/v2/correct" => "correct",
        "/metrics" => "metrics",
        _ => "other",
    }
}

/// A version 2 request. The field `type`, when there (B2 PR 263), must be the
/// operation's. The errors name no value of the request.
fn parse<R: DeserializeOwned>(body: &[u8], kind: &str) -> Result<R, Response> {
    let v: Value = serde_json::from_slice(body).map_err(|_| Response::error(400, "request"))?;
    if v.get("version").and_then(Value::as_u64) != Some(v2::VERSION.into()) {
        return Err(Response::error(400, "version"));
    }
    if v.get("type").is_some_and(|t| t.as_str() != Some(kind)) {
        return Err(Response::error(400, "type"));
    }
    serde_json::from_value(v).map_err(|_| Response::error(400, "request"))
}

/// Compares two keys in a time that does not depend on where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Where the service listens.
pub enum Listener {
    Tcp(TcpListener),
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixListener),
}

impl Listener {
    /// `unix:/path`, `pipe:\\.\pipe\name` (not in this build yet), or `address:port`
    /// (`[::]:8080`, `localhost:8080`…; IPv6 first).
    pub fn bind(listen: &str) -> Result<Listener> {
        if let Some(path) = listen.strip_prefix("unix:") {
            return unix(path);
        }
        if listen.starts_with("pipe:") {
            bail!("named pipes are not in this build yet: use an address and port");
        }
        let mut addrs: Vec<SocketAddr> = listen
            .to_socket_addrs()
            .with_context(|| format!("listening point {listen}"))?
            .collect();
        addrs.sort_by_key(|a| !a.is_ipv6());
        let mut last = None;
        for a in addrs {
            match TcpListener::bind(a) {
                Ok(l) => return Ok(Listener::Tcp(l)),
                Err(e) => last = Some(e),
            }
        }
        Err(last.map_or_else(|| anyhow::anyhow!("no address"), Into::into))
            .with_context(|| format!("listening point {listen}"))
    }

    /// True when only this machine can connect: a Unix socket, or a loopback address.
    pub fn local(&self) -> bool {
        match self {
            Listener::Tcp(l) => l.local_addr().is_ok_and(|a| a.ip().is_loopback()),
            #[cfg(unix)]
            Listener::Unix(_) => true,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Listener::Tcp(l) => l
                .local_addr()
                .map_or_else(|_| "?".into(), |a| a.to_string()),
            #[cfg(unix)]
            Listener::Unix(l) => l
                .local_addr()
                .ok()
                .and_then(|a| a.as_pathname().map(|p| format!("unix:{}", p.display())))
                .unwrap_or_else(|| "unix:?".into()),
        }
    }

    /// Serves until the process ends: one thread per connection.
    pub fn serve(self, service: Arc<Service>) -> Result<()> {
        let open = Arc::new(AtomicUsize::new(0));
        loop {
            let stream: Box<dyn Stream> = match &self {
                Listener::Tcp(l) => match l.accept() {
                    Ok((s, _)) => {
                        let _ = s.set_read_timeout(Some(IO_TIMEOUT));
                        let _ = s.set_write_timeout(Some(IO_TIMEOUT));
                        Box::new(s)
                    }
                    Err(_) => continue,
                },
                #[cfg(unix)]
                Listener::Unix(l) => match l.accept() {
                    Ok((s, _)) => {
                        let _ = s.set_read_timeout(Some(IO_TIMEOUT));
                        let _ = s.set_write_timeout(Some(IO_TIMEOUT));
                        Box::new(s)
                    }
                    Err(_) => continue,
                },
            };
            let service = service.clone();
            let open = open.clone();
            std::thread::spawn(move || {
                let busy = open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS;
                connection(stream, &service, busy);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }
}

#[cfg(unix)]
fn unix(path: &str) -> Result<Listener> {
    use std::os::unix::net::{UnixListener, UnixStream};
    let p = std::path::Path::new(path);
    if p.exists() {
        // A socket left by a service that stopped: replaced. One in use: an error.
        if UnixStream::connect(p).is_ok() {
            bail!("{path}: another service listens there");
        }
        std::fs::remove_file(p).with_context(|| path.to_string())?;
    }
    Ok(Listener::Unix(
        UnixListener::bind(p).with_context(|| path.to_string())?,
    ))
}

#[cfg(not(unix))]
fn unix(_: &str) -> Result<Listener> {
    bail!("Unix sockets are not on this system: use an address and port")
}

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

fn busy() -> Response {
    Response::json(
        503,
        &json!({"error": "busy", "retry_after_s": RETRY_AFTER_S}),
    )
}

/// Reads one request, answers it, closes. The body of a `POST` is read only once its
/// place among the requests at work is taken: memory stays bounded by `--max-parallel`.
fn connection(mut s: Box<dyn Stream>, service: &Service, too_many: bool) {
    let start = Instant::now();
    let response = if too_many {
        let r = busy();
        service.record("", r.status, start);
        r
    } else {
        match read_request(&mut s, service) {
            Ok(r) => {
                let a = service.answer(&r.method, &r.path, r.auth.as_deref(), &r.body, start);
                if r.method == "POST" {
                    service.release();
                }
                a
            }
            Err((path, r)) => {
                service.record(&path, r.status, start);
                r
            }
        }
    };
    let reason = match response.status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Content Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    };
    let _ = write!(
        s,
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        response.status,
        response.content_type,
        response.body.len(),
        response.body
    );
    let _ = s.flush();
}

struct Request {
    method: String,
    path: String,
    auth: Option<String>,
    body: Vec<u8>,
}

/// A request, or the answer to give at once (with the path, for the journal). A `POST`
/// that is read has its place taken: the caller releases it.
fn read_request(s: &mut dyn Stream, service: &Service) -> Result<Request, (String, Response)> {
    let mut path = String::new();
    match read_head(s) {
        Err(r) => Err((path, r)),
        Ok((head, buf)) => {
            path.clone_from(&head.path);
            if head.method == "POST" && !service.reserve() {
                return Err((path, busy()));
            }
            match read_body(s, buf, head.length) {
                Ok(body) => Ok(Request {
                    method: head.method,
                    path: head.path,
                    auth: head.auth,
                    body,
                }),
                Err(r) => {
                    if head.method == "POST" {
                        service.release();
                    }
                    Err((path, r))
                }
            }
        }
    }
}

struct Head {
    method: String,
    path: String,
    auth: Option<String>,
    length: u64,
}

/// The head of a request, and the bytes of the body already read.
fn read_head(s: &mut dyn Stream) -> Result<(Head, Vec<u8>), Response> {
    let bad = || Response::error(400, "request");
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = s.read(&mut chunk).map_err(|_| bad())?;
        if n == 0 {
            return Err(bad());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > MAX_HEAD {
            return Err(bad());
        }
    };
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut req = httparse::Request::new(&mut headers);
    match req.parse(&buf[..head_end]) {
        Ok(httparse::Status::Complete(_)) => {}
        _ => return Err(bad()),
    }
    let header = |name: &str| {
        req.headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .and_then(|h| std::str::from_utf8(h.value).ok())
    };
    if header("transfer-encoding").is_some() {
        return Err(Response::error(411, "length"));
    }
    let length: u64 = match header("content-length") {
        Some(v) => v.trim().parse().map_err(|_| bad())?,
        None => 0,
    };
    if length > MAX_BODY {
        return Err(Response::error(413, "too_large"));
    }
    let method = req.method.unwrap_or("").to_string();
    // The query, if any, is not used.
    let path = req
        .path
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .into();
    let auth = header("authorization").map(str::to_owned);
    let rest = buf[head_end..].to_vec();
    Ok((
        Head {
            method,
            path,
            auth,
            length,
        },
        rest,
    ))
}

fn read_body(s: &mut dyn Stream, mut body: Vec<u8>, length: u64) -> Result<Vec<u8>, Response> {
    let bad = || Response::error(400, "request");
    let mut chunk = [0u8; 4096];
    body.truncate(length as usize);
    let mut rest = (length as usize).saturating_sub(body.len());
    while rest > 0 {
        let n = s.read(&mut chunk).map_err(|_| bad())?;
        if n == 0 {
            return Err(bad());
        }
        let take = n.min(rest);
        body.extend_from_slice(&chunk[..take]);
        rest -= take;
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use guard_engine::PersonalRules;
    use guard_wire::v2::{Function, Media};

    fn caps() -> Capabilities {
        Capabilities {
            version: 2,
            service: "nodus-guard".into(),
            service_version: "0".into(),
            models: Vec::new(),
            categories: vec![guard_wire::Category::PersonalData],
            media: vec![Media::Text],
            max_bytes: 0,
            languages: Vec::new(),
            functions: vec![Function::Screen],
            remote: false,
        }
    }

    fn service(key: Option<&str>) -> Service {
        Service::new(
            Cascade::new(vec![Box::new(PersonalRules)]),
            caps(),
            None,
            key.map(Into::into),
            1,
        )
    }

    const SCREEN: &[u8] =
        br#"{"version":2,"type":"ai.screen","id":"r1","categories":["personal_data"],"text":"06 12 34 56 78"}"#;

    #[test]
    fn screens_and_says_what_it_can_do() {
        let s = service(None);
        let r = s.handle("POST", "/v2/screen", None, SCREEN);
        assert_eq!(r.status, 200, "{}", r.body);
        let v: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["id"], "r1");
        assert_eq!(v["status"], "analysed");
        assert_eq!(v["findings"][0]["category"], "personal_data");
        let r = s.handle("GET", "/v2/capabilities", None, b"");
        assert!(r.body.contains("\"functions\":[\"screen\"]"));
        // A category no detector checks: unchecked, never "nothing found".
        let r = s.handle(
            "POST",
            "/v2/screen",
            None,
            br#"{"version":2,"id":"r2","categories":["nudity"],"text":"bonjour"}"#,
        );
        assert!(r.body.contains("\"unchecked\":[\"nudity\"]"), "{}", r.body);
    }

    #[test]
    fn errors_of_the_specification() {
        let s = service(Some("sesame"));
        assert_eq!(s.handle("POST", "/v2/screen", None, SCREEN).status, 401);
        let wrong = Some("Bearer sesamE");
        assert_eq!(s.handle("POST", "/v2/screen", wrong, SCREEN).status, 401);
        let k = Some("Bearer sesame");
        assert_eq!(s.handle("POST", "/v2/screen", k, SCREEN).status, 200);
        let v1 = br#"{"version":1,"id":"x","categories":[],"text":""}"#;
        let r = s.handle("POST", "/v2/screen", k, v1);
        assert_eq!((r.status, r.body.as_str()), (400, r#"{"error":"version"}"#));
        let other = br#"{"version":2,"type":"ai.correct","id":"x","categories":[],"text":""}"#;
        assert_eq!(s.handle("POST", "/v2/screen", k, other).status, 400);
        let big = br#"{"version":2,"id":"x","categories":["nudity"],"text":"",
            "media":{"mime":"image/png","size":99999999999,"sha256":"","source":{"data":""}}}"#;
        assert_eq!(s.handle("POST", "/v2/screen", k, big).status, 413);
        assert_eq!(s.handle("POST", "/v2/dance", k, b"{}").status, 404);
        assert_eq!(s.handle("GET", "/v2/screen", k, b"").status, 405);
        // No text model: these functions are not offered.
        let lang = br#"{"version":2,"id":"x","text":"bonjour"}"#;
        assert_eq!(s.handle("POST", "/v2/language", k, lang).status, 404);
    }

    #[test]
    fn busy_when_the_models_are_at_work() {
        let s = service(None);
        s.working.store(1, Ordering::SeqCst);
        let r = s.handle("POST", "/v2/screen", None, SCREEN);
        assert_eq!(r.status, 503);
        assert!(r.body.contains("\"retry_after_s\":5"));
        s.working.store(0, Ordering::SeqCst);
        assert_eq!(s.handle("POST", "/v2/screen", None, SCREEN).status, 200);
    }

    #[test]
    fn metrics_hold_no_content() {
        let s = service(None);
        s.handle("POST", "/v2/screen", None, SCREEN);
        let m = s.handle("GET", "/metrics", None, b"").body;
        assert!(m.contains("nodus_guard_requests_total{op=\"screen\",status=\"200\"} 1"));
        assert!(m.ends_with("# EOF\n"));
        assert!(!m.contains("06 12"));
    }

    #[test]
    fn over_a_socket() {
        let l = Listener::bind("localhost:0").unwrap();
        assert!(l.local());
        let addr = l.describe();
        let s = Arc::new(service(Some("k")));
        std::thread::spawn(move || l.serve(s));
        let ask = |raw: Vec<u8>| {
            let mut c = std::net::TcpStream::connect(&addr).unwrap();
            c.write_all(&raw).unwrap();
            let mut out = String::new();
            c.read_to_string(&mut out).unwrap();
            out
        };
        let mut raw = format!(
            "POST /v2/screen HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer k\r\nContent-Length: {}\r\n\r\n",
            SCREEN.len()
        )
        .into_bytes();
        raw.extend_from_slice(SCREEN);
        let out = ask(raw);
        assert!(out.starts_with("HTTP/1.1 200 OK\r\n"), "{out}");
        assert!(out.contains("\"personal_data\""));
        let out = ask(b"GET /v2/capabilities HTTP/1.1\r\n\r\n".to_vec());
        assert!(out.starts_with("HTTP/1.1 401"), "{out}");
        let out = ask(b"POST /v2/screen HTTP/1.1\r\nContent-Length: 999999999\r\n\r\n".to_vec());
        assert!(out.starts_with("HTTP/1.1 413"), "{out}");
    }

    #[cfg(unix)]
    #[test]
    fn over_a_unix_socket() {
        use std::os::unix::net::UnixStream;
        let path = std::env::temp_dir().join(format!("nodus-guard-{}.sock", std::process::id()));
        let l = Listener::bind(&format!("unix:{}", path.display())).unwrap();
        assert!(l.local());
        let s = Arc::new(service(None));
        std::thread::spawn(move || l.serve(s));
        let mut c = UnixStream::connect(&path).unwrap();
        c.write_all(b"GET /v2/capabilities HTTP/1.1\r\n\r\n")
            .unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200 OK"), "{out}");
        assert!(
            Listener::bind(&format!("unix:{}", path.display())).is_err(),
            "in use"
        );
        let _ = std::fs::remove_file(&path);
        assert!(Listener::bind("pipe:\\\\.\\pipe\\x").is_err());
    }
}
