// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Transport T2: HTTP/1 and JSON on a listening point (specification §5.0 and §5.2; B2
//! PR 263, `b2_guard::v2`).
//!
//! - `GET /v2/capabilities`, `POST /v2/screen`, `/v2/language`, `/v2/translate`,
//!   `/v2/correct`; `GET /metrics` (OpenMetrics, counts and durations only).
//! - The access key, when set (`B2_AI_KEY`), in `Authorization: Bearer <key>`; else 401.
//! - 400 `{"error":"version"}` for another version; 413 `too_large`; 404 `unsupported`.
//! - When `--max-parallel` requests are at work, a request waits its turn in a queue
//!   (first come, first served; `--queue` places, at most `--queue-wait-s`). A full
//!   queue, or a wait too long (expected or real), gets 503 `busy` with `retry_after_s`,
//!   computed from the length of the queue and the mean duration of a request.
//! - `POST /v2/screen` also takes `multipart/form-data` (B2 PR 278): the part `request`
//!   (the JSON) first, then the part its `{"part": …}` source names (the bytes of the
//!   file, no base64). The capabilities say `"multipart": true`.
//! - One request per connection. Nothing of a content is written anywhere: the journal
//!   (standard error) holds the operation, the status and the duration.

use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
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

/// After an answer given before the body was read (503, 401…), how long the rest of the
/// body is read and dropped, so that closing does not reset the connection before the
/// client reads the answer (RFC 9112 §9.6).
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

/// What the client is told to wait when the service is busy, before any request was
/// measured.
const RETRY_AFTER_S: f64 = 5.0;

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
    queue: Mutex<Queue>,
    turn: Condvar,
    places: usize,
    wait: Duration,
    metrics: Mutex<Metrics>,
}

/// The requests at work and those waiting their turn.
#[derive(Default)]
struct Queue {
    working: usize,
    /// Tickets of the waiting requests, in their order of arrival, with their client
    /// (T3: the B2 node; T2 does not know the node).
    waiting: VecDeque<(u64, Option<String>)>,
    next: u64,
    /// Mean duration of a request at work, in seconds (none measured yet: `None`).
    mean_s: Option<f64>,
}

/// A place among the requests at work; freed when dropped, after a panic too.
struct Place<'a> {
    service: &'a Service,
    /// When the work started.
    taken: Instant,
    /// Answered 200: its duration counts in the mean.
    ok: bool,
}

impl Place<'_> {
    /// The work starts now (T2: once the body is read).
    fn start(&mut self) {
        self.taken = Instant::now();
    }

    /// The request was answered with this status.
    fn done(&mut self, status: u16) {
        self.ok = status == 200;
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.service.release(self.ok.then_some(self.taken));
    }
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
            queue: Mutex::default(),
            turn: Condvar::new(),
            places: 0,
            wait: Duration::ZERO,
            metrics: Mutex::default(),
        }
    }

    /// A queue of `places` requests, each waiting at most `wait` for its turn. Without
    /// it (0 places), a request beyond `--max-parallel` gets 503 at once.
    pub fn with_queue(mut self, places: usize, wait: Duration) -> Service {
        self.places = places;
        self.wait = wait;
        self
    }

    /// One request whose body is already read, from no known client (tests).
    /// `auth` is the `Authorization` header. A `POST` waits its turn when
    /// `--max-parallel` requests are at work (see [`Service::with_queue`]).
    #[cfg(test)]
    pub fn handle(&self, method: &str, path: &str, auth: Option<&str>, body: &[u8]) -> Response {
        self.handle_from(None, method, path, auth, body)
    }

    /// One request whose body is already read (the analysis node of T3). `client`: its
    /// B2 node, which has at most one place in the queue.
    pub fn handle_from(
        &self,
        client: Option<&str>,
        method: &str,
        path: &str,
        auth: Option<&str>,
        body: &[u8],
    ) -> Response {
        let start = Instant::now();
        let mut place = None;
        if method == "POST" {
            match self.reserve(client) {
                Ok(p) => place = Some(p),
                Err(r) => {
                    self.record(path, r.status, start);
                    return r;
                }
            }
        }
        let r = self.answer(method, path, auth, None, body, start);
        if let Some(p) = place.as_mut() {
            p.done(r.status);
        }
        r
    }

    /// True when the request may be served: no access key set, or the right one.
    fn allowed(&self, auth: Option<&str>) -> bool {
        self.key.as_ref().is_none_or(|key| {
            let given = auth.and_then(|a| a.strip_prefix("Bearer ")).unwrap_or("");
            same(given.trim().as_bytes(), key.as_bytes())
        })
    }

    /// Takes a place among the `--max-parallel` requests at work, after the requests
    /// that came before. Else 503 `busy`: queue full, a place of this client already in
    /// it, a turn expected after `--queue-wait-s`, or a turn that did not come in time.
    fn reserve(&self, client: Option<&str>) -> Result<Place<'_>, Response> {
        let Ok(mut q) = self.queue.lock() else {
            return Err(busy(RETRY_AFTER_S));
        };
        let place = || Place {
            service: self,
            taken: Instant::now(),
            ok: false,
        };
        if q.waiting.is_empty() && q.working < self.max_parallel {
            q.working += 1;
            return Ok(place());
        }
        let mine = client.is_some_and(|c| q.waiting.iter().any(|(_, w)| w.as_deref() == Some(c)));
        // The turn expected from the mean duration: after the wait, the work is lost.
        let late = q.mean_s.is_some_and(|mean| {
            let ahead = (q.waiting.len() + q.working + 1).saturating_sub(self.max_parallel);
            ahead as f64 / self.max_parallel as f64 * mean > self.wait.as_secs_f64()
        });
        if q.waiting.len() >= self.places || mine || late {
            return Err(busy(self.retry_after(&q)));
        }
        let ticket = q.next;
        q.next += 1;
        q.waiting.push_back((ticket, client.map(str::to_owned)));
        let until = Instant::now() + self.wait;
        loop {
            if q.waiting.front().is_some_and(|(t, _)| *t == ticket) && q.working < self.max_parallel
            {
                q.waiting.pop_front();
                q.working += 1;
                // The next one may go too.
                self.turn.notify_all();
                return Ok(place());
            }
            let now = Instant::now();
            if now >= until {
                q.waiting.retain(|(t, _)| *t != ticket);
                self.turn.notify_all();
                return Err(busy(self.retry_after(&q)));
            }
            q = match self.turn.wait_timeout(q, until - now) {
                Ok((q, _)) => q,
                Err(_) => return Err(busy(RETRY_AFTER_S)),
            };
        }
    }

    /// Frees a place. `taken`: when the work of a request answered 200 started; its
    /// duration updates the mean (`None`: any other request).
    fn release(&self, taken: Option<Instant>) {
        if let Ok(mut q) = self.queue.lock() {
            q.working = q.working.saturating_sub(1);
            if let Some(t) = taken {
                let d = t.elapsed().as_secs_f64();
                q.mean_s = Some(q.mean_s.map_or(d, |m| 0.8 * m + 0.2 * d));
            }
        }
        self.turn.notify_all();
    }

    /// The wait to give a client: the requests waiting and at work, shared by the places
    /// at work, times the mean duration of a request (at least 1 s).
    fn retry_after(&self, q: &Queue) -> f64 {
        let mean = q.mean_s.unwrap_or(RETRY_AFTER_S);
        let ahead = (q.waiting.len() + q.working) as f64;
        (ahead / self.max_parallel as f64 * mean).ceil().max(1.0)
    }

    /// A request whose place is taken (for a `POST`).
    fn answer(
        &self,
        method: &str,
        path: &str,
        auth: Option<&str>,
        content_type: Option<&str>,
        body: &[u8],
        start: Instant,
    ) -> Response {
        let response = self.route(method, path, auth, content_type, body);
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

    fn route(
        &self,
        method: &str,
        path: &str,
        auth: Option<&str>,
        content_type: Option<&str>,
        body: &[u8],
    ) -> Response {
        if !self.allowed(auth) {
            return Response::error(401, "key");
        }
        match (method, path) {
            ("GET", "/v2/capabilities") => Response::json(200, &self.capabilities),
            ("GET", "/metrics") => self.metrics(),
            ("POST", "/v2/screen") => self.screen(content_type, body),
            ("POST", "/v2/language") => self.text(body, "ai.language", |t, r| t.language(r)),
            ("POST", "/v2/translate") => self.text(body, "ai.translate", |t, r| t.translate(r)),
            ("POST", "/v2/correct") => self.text(body, "ai.correct", |t, r| t.correct(r)),
            (_, "/v2/capabilities" | "/metrics" | "/v2/screen" | "/v2/language")
            | (_, "/v2/translate" | "/v2/correct") => Response::error(405, "method"),
            _ => Response::error(404, "unsupported"),
        }
    }

    fn screen(&self, content_type: Option<&str>, body: &[u8]) -> Response {
        // A `multipart/form-data` request: the JSON, then the bytes of the file.
        let (json, files) = match content_type.and_then(boundary) {
            Some(b) => match multipart(b, body) {
                Some(mut parts) if !parts.is_empty() && parts[0].0 == v2::PART_REQUEST => {
                    let json = parts.remove(0).1;
                    (json, parts)
                }
                _ => return Response::error(400, "request"),
            },
            None => (body, Vec::new()),
        };
        let req: ScreenRequest = match parse(json, "ai.screen") {
            Ok(r) => r,
            Err(e) => return e,
        };
        if let Err(e) = req.validate() {
            return Response::json(400, &e);
        }
        if req.media.as_ref().is_some_and(|m| m.size > MAX_FILE_BYTES) {
            return Response::error(413, "too_large");
        }
        Response::json(200, &self.cascade.screen_parts(&req, &files))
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
        let (working, waiting) = self
            .queue
            .lock()
            .map(|q| (q.working, q.waiting.len()))
            .unwrap_or_default();
        s.push_str("# TYPE nodus_guard_working gauge\n");
        s.push_str(&format!("nodus_guard_working {working}\n"));
        s.push_str("# TYPE nodus_guard_waiting gauge\n");
        s.push_str(&format!("nodus_guard_waiting {waiting}\n"));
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

/// The boundary of a `multipart/form-data` content type, if it is one. At most 70
/// characters (RFC 2046 §5.1.1).
fn boundary(content_type: &str) -> Option<&str> {
    let mut items = content_type.split(';');
    let kind = items.next()?.trim();
    if !kind.eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    items.find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case("boundary")
            .then(|| v.trim().trim_matches('"'))
            .filter(|b| !b.is_empty() && b.len() <= 70)
    })
}

/// The parts of a `multipart/form-data` body (RFC 7578, RFC 2046 §5.1.1): name and
/// bytes, borrowed from the body, in their order. `None` when the body does not follow
/// the format.
fn multipart<'b>(boundary: &str, body: &'b [u8]) -> Option<Vec<(&'b str, &'b [u8])>> {
    // More parts than a request and its files: refused.
    const MAX_PARTS: usize = 8;
    let delimiter = format!("\r\n--{boundary}");
    let finder = memchr::memmem::Finder::new(delimiter.as_bytes());
    // The first delimiter may start the body (no line break before it).
    let first = &delimiter.as_bytes()[2..];
    let mut at = if body.starts_with(first) {
        first.len()
    } else {
        finder.find(body)? + delimiter.len()
    };
    let mut parts = Vec::new();
    loop {
        let rest = &body[at..];
        if rest.starts_with(b"--") {
            return Some(parts);
        }
        // Spaces and tabs may follow a delimiter (transport padding).
        let pad = rest
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
        let rest = rest[pad..].strip_prefix(b"\r\n")?;
        let end = finder.find(rest)?;
        let part = &rest[..end];
        let mut headers = [httparse::EMPTY_HEADER; 8];
        let Ok(httparse::Status::Complete((used, headers))) =
            httparse::parse_headers(part, &mut headers)
        else {
            return None;
        };
        if parts.len() == MAX_PARTS {
            return None;
        }
        parts.push((part_name(headers)?, &part[used..]));
        at = body.len() - rest.len() + end + delimiter.len();
    }
}

/// The `name` of a part, from its `Content-Disposition: form-data; name="…"` header.
fn part_name<'b>(headers: &[httparse::Header<'b>]) -> Option<&'b str> {
    let h = headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-disposition"))?;
    std::str::from_utf8(h.value)
        .ok()?
        .split(';')
        .skip(1)
        .find_map(|p| {
            let (k, v) = p.split_once('=')?;
            k.trim()
                .eq_ignore_ascii_case("name")
                .then(|| v.trim().trim_matches('"'))
        })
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
                // Counted out when the thread ends, after a panic too.
                let _open = Open(open);
                connection(stream, &service, busy);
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

/// An open connection, counted until dropped.
struct Open(Arc<AtomicUsize>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A connection: TCP or Unix socket.
trait Stream: Read + Write + Send {
    /// Says the answer is complete, and reads for [`DRAIN_TIMEOUT`] at most.
    fn finish(&self);
}

impl Stream for std::net::TcpStream {
    fn finish(&self) {
        let _ = self.shutdown(std::net::Shutdown::Write);
        let _ = self.set_read_timeout(Some(DRAIN_TIMEOUT));
    }
}

#[cfg(unix)]
impl Stream for std::os::unix::net::UnixStream {
    fn finish(&self) {
        let _ = self.shutdown(std::net::Shutdown::Write);
        let _ = self.set_read_timeout(Some(DRAIN_TIMEOUT));
    }
}

fn busy(retry_after_s: f64) -> Response {
    Response::json(
        503,
        &json!({"error": "busy", "retry_after_s": retry_after_s as u64}),
    )
}

/// Reads one request, answers it, closes. The body of a `POST` is read only once its
/// place among the requests at work is taken: memory stays bounded by `--max-parallel`.
fn connection(mut s: Box<dyn Stream>, service: &Service, too_many: bool) {
    let start = Instant::now();
    let response = if too_many {
        let r = busy(RETRY_AFTER_S);
        service.record("", r.status, start);
        r
    } else {
        match read_request(s.as_mut(), service) {
            Ok(mut r) => {
                let a = service.answer(
                    &r.method,
                    &r.path,
                    r.auth.as_deref(),
                    r.content_type.as_deref(),
                    &r.body,
                    start,
                );
                if let Some(p) = r.place.as_mut() {
                    p.done(a.status);
                }
                // The place is free before the answer is written.
                drop(r);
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
    // The rest of a body not read (an answer given before it): read and dropped, so that
    // the client gets the answer, not a reset connection.
    s.finish();
    let mut chunk = [0u8; 16 * 1024];
    let mut left = MAX_BODY + MAX_HEAD as u64;
    while left > 0 {
        match s.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => left = left.saturating_sub(n as u64),
        }
    }
}

struct Request<'a> {
    /// The place of a `POST` among the requests at work.
    place: Option<Place<'a>>,
    method: String,
    path: String,
    auth: Option<String>,
    content_type: Option<String>,
    body: Vec<u8>,
}

/// A request, or the answer to give at once (with the path, for the journal). A `POST`
/// that is read has its place taken: it is freed when the request is dropped.
fn read_request<'a>(
    s: &mut dyn Stream,
    service: &'a Service,
) -> Result<Request<'a>, (String, Response)> {
    let (head, buf) = read_head(s).map_err(|r| (String::new(), r))?;
    let path = head.path.clone();
    // The key first: a client without it takes no place in the queue.
    if !service.allowed(head.auth.as_deref()) {
        return Err((path, Response::error(401, "key")));
    }
    let mut place = None;
    if head.method == "POST" {
        // T2 does not know the B2 node of a connection: no client.
        place = Some(service.reserve(None).map_err(|r| (path.clone(), r))?);
    }
    let body = read_body(s, buf, head.length).map_err(|r| (path, r))?;
    if let Some(p) = place.as_mut() {
        p.start();
    }
    Ok(Request {
        place,
        method: head.method,
        path: head.path,
        auth: head.auth,
        content_type: head.content_type,
        body,
    })
}

struct Head {
    method: String,
    path: String,
    auth: Option<String>,
    content_type: Option<String>,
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
    let content_type = header("content-type").map(str::to_owned);
    let rest = buf[head_end..].to_vec();
    Ok((
        Head {
            method,
            path,
            auth,
            content_type,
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
            multipart: false,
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
        // No queue: 503 at once.
        let s = service(None);
        s.queue.lock().unwrap().working = 1;
        let r = s.handle("POST", "/v2/screen", None, SCREEN);
        assert_eq!(r.status, 503);
        assert!(r.body.contains("\"retry_after_s\":5"), "{}", r.body);
        s.queue.lock().unwrap().working = 0;
        assert_eq!(s.handle("POST", "/v2/screen", None, SCREEN).status, 200);
    }

    #[test]
    fn a_request_waits_its_turn() {
        let s = Arc::new(service(None).with_queue(1, Duration::from_secs(5)));
        s.queue.lock().unwrap().working = 1;
        let first = {
            let s = s.clone();
            std::thread::spawn(move || s.handle_from(Some("A"), "POST", "/v2/screen", None, SCREEN))
        };
        while s.queue.lock().unwrap().waiting.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        // The queue is full: 503, with a wait computed on it.
        let r = s.handle_from(Some("B"), "POST", "/v2/screen", None, SCREEN);
        assert_eq!(r.status, 503);
        assert!(r.body.contains("\"retry_after_s\":10"), "{}", r.body);
        // The place at work is freed: the waiting request goes.
        s.release(None);
        assert_eq!(first.join().unwrap().status, 200);
        assert_eq!(s.queue.lock().unwrap().working, 0);
    }

    #[test]
    fn busy_at_once_when_the_turn_would_come_too_late() {
        let s = service(None).with_queue(4, Duration::from_secs(5));
        {
            let mut q = s.queue.lock().unwrap();
            q.working = 1;
            q.mean_s = Some(10.0);
        }
        let start = Instant::now();
        let r = s.handle_from(Some("A"), "POST", "/v2/screen", None, SCREEN);
        assert_eq!(r.status, 503);
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(r.body.contains("\"retry_after_s\":10"), "{}", r.body);
    }

    #[test]
    fn one_place_per_node_and_a_wait_at_most() {
        let s = Arc::new(service(None).with_queue(4, Duration::from_millis(300)));
        s.queue.lock().unwrap().working = 1;
        let first = {
            let s = s.clone();
            std::thread::spawn(move || s.handle_from(Some("A"), "POST", "/v2/screen", None, SCREEN))
        };
        while s.queue.lock().unwrap().waiting.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        // The same node already waits: 503.
        let r = s.handle_from(Some("A"), "POST", "/v2/screen", None, SCREEN);
        assert_eq!(r.status, 503);
        // Its turn does not come in time: 503, and it leaves the queue.
        assert_eq!(first.join().unwrap().status, 503);
        assert!(s.queue.lock().unwrap().waiting.is_empty());
    }

    /// A body as a B2 node builds it (B2 PR 278, `b2-app-node/src/ai.rs`).
    fn form(boundary: &str, json: &str, file: &[u8]) -> Vec<u8> {
        let mut b = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"request\"\r\n\
             Content-Type: application/json\r\n\r\n{json}\r\n--{boundary}\r\n\
             Content-Disposition: form-data; name=\"file\"; filename=\"file\"\r\n\
             Content-Type: image/png\r\n\r\n"
        )
        .into_bytes();
        b.extend_from_slice(file);
        b.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        b
    }

    #[test]
    fn reads_a_file_sent_as_bytes() {
        let b = "xYz0";
        // Bytes that hold line breaks and dashes, as any file may.
        let file = b"\r\n--xY\r\n\x00\xff";
        assert_eq!(
            multipart(b, &form(b, "{}", file)).unwrap(),
            [("request", &b"{}"[..]), ("file", &file[..])]
        );
        assert_eq!(
            boundary("multipart/form-data; boundary=\"xYz0\""),
            Some("xYz0")
        );
        assert_eq!(boundary("Multipart/Form-Data;boundary=xYz0"), Some("xYz0"));
        assert_eq!(boundary("application/json"), None);
        // Padding after a delimiter, a parameter name in capitals: read.
        let padded =
            b"--xYz0 \t\r\nContent-Disposition: form-data; NAME=request\r\n\r\n{}\r\n--xYz0--";
        assert_eq!(multipart(b, padded).unwrap(), [("request", &b"{}"[..])]);
        // Not the format: no end, or no name.
        assert!(multipart(b, b"--xYz0\r\nX: y\r\n\r\nabc").is_none());
        assert!(multipart(b, b"--xYz0\r\nX: y\r\n\r\nabc\r\n--xYz0--").is_none());

        let s = service(None);
        let json = format!(
            r#"{{"version":2,"type":"ai.screen","id":"m1","categories":["personal_data"],"text":"06 12 34 56 78","media":{{"mime":"image/png","size":{},"sha256":"","source":{{"part":"file"}}}}}}"#,
            file.len()
        );
        let ct = Some("multipart/form-data; boundary=xYz0");
        let body = form(b, &json, file);
        let r = s.answer("POST", "/v2/screen", None, ct, &body, Instant::now());
        assert_eq!(r.status, 200, "{}", r.body);
        assert!(r.body.contains("\"id\":\"m1\""), "{}", r.body);
        assert!(r.body.contains("\"personal_data\""), "{}", r.body);
        // The JSON part must come first.
        let wrong = form(b, &json, file);
        let wrong = String::from_utf8_lossy(&wrong).replace("name=\"request\"", "name=\"other\"");
        let r = s.answer(
            "POST",
            "/v2/screen",
            None,
            ct,
            wrong.as_bytes(),
            Instant::now(),
        );
        assert_eq!(r.status, 400);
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
        // A body not read (a refusal before it): the client still gets the answer.
        let mut raw = format!(
            "POST /v2/screen HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            4 << 20
        )
        .into_bytes();
        raw.resize(raw.len() + (4 << 20), b'x');
        let mut c = std::net::TcpStream::connect(&addr).unwrap();
        let writer = {
            let mut c = c.try_clone().unwrap();
            std::thread::spawn(move || {
                let _ = c.write_all(&raw);
            })
        };
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        writer.join().unwrap();
        assert!(out.starts_with("HTTP/1.1 401"), "{out}");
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
