// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Transport T3: the analysis node (specification §5.0 and §5.2; B2 PR 263).
//!
//! nodus-guard drives a B2 node of its own through `b2 mcp --allow-send`. A B2 node whose
//! admin chose it (`{"kind": "agent", "fingerprint": …}`) sends each request in a private
//! message `b2-ai/2 {…}` (with the field `type`), in numbered parts
//! `b2-ai/2 #<id>/<i>/<n> <piece>` when it is long. A file goes first, as an ordinary B2
//! file named `<request id>-<name>`; the request names it (`"source": {"b2_file": …}`).
//! The answer goes back the same way, with the same `type` and `id`.
//!
//! Only the nodes the operator lists (`--client`) are served, unless `--any-client`.
//! The requests and the answers are erased from the node once answered
//! (`b2_delete_messages`), and a received file once read (`b2_delete_files`, B2 0.33);
//! nothing is written by nodus-guard. The journal holds the
//! operation, the status and the duration.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::mcp::{result, B2};
use crate::serve::Service;

/// The start of a T3 message (B2: `b2_guard::v2::PREFIX`).
pub const PREFIX: &str = "b2-ai/2 ";

/// The start of a line of the dialogue between an app and a service (B2 0.34:
/// `b2_app_core::dialog_wire::PREFIX`; format in nodus-changements
/// `docs/dialogue-interface.md`). The app that accepted the invitation of the analysis
/// node says `hello` with it, again and again while the node is in reach (B2:
/// `b2_app_node::agent::HELLO_AGAIN`), until the node says `welcome`. A long line comes
/// in numbered parts, as a T3 request.
pub const DIALOG: &str = "b2-dialog/1 ";

/// The answer to a `hello`: the app stops saying `hello`. No `service` field: the app
/// keeps the name that the invitation gave.
fn welcome() -> String {
    format!("{DIALOG}{}", json!({"kind": "welcome"}))
}

/// A message that fits in one B2 private message (255 bytes of text at most); a longer
/// one goes in numbered parts of [`PART_MAX`] bytes, as B2 does.
const WHOLE_MAX: usize = 250;
const PART_MAX: usize = 200;

/// Longest request, whole (B2: 64 KiB).
const MAX_LINE: usize = 64 * 1024;

/// Parts or files left waiting this long are dropped.
const TTL: Duration = Duration::from_secs(600);

/// How long a request waits for its file, which B2 sends just before.
const FILE_WAIT: Duration = Duration::from_secs(30);

/// Requests read at once beyond those at work (they are answered `busy`).
const MAX_QUEUE: usize = 16;

/// A fingerprint without spaces or colons, in lower case (B2: `dialog::normalise`).
pub fn normalise(fp: &str) -> String {
    fp.chars()
        .filter(|c| !c.is_whitespace() && *c != ':')
        .collect::<String>()
        .to_lowercase()
}

fn is_fingerprint(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The messages that carry `line` (which starts with [`PREFIX`]), as B2 cuts them.
pub fn parts(line: &str) -> Vec<String> {
    let Some(body) = line.strip_prefix(PREFIX) else {
        return vec![line.to_string()];
    };
    if line.len() <= WHOLE_MAX {
        return vec![line.to_string()];
    }
    let mut pieces = Vec::new();
    let mut rest = body;
    while !rest.is_empty() {
        let mut cut = rest.len().min(PART_MAX);
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        pieces.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    let mut id = [0u8; 3];
    let _ = getrandom::fill(&mut id);
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    let n = pieces.len();
    pieces
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{PREFIX}#{id}/{}/{n} {p}", i + 1))
        .collect()
}

struct Numbered {
    n: usize,
    got: std::collections::BTreeMap<usize, String>,
    bytes: usize,
    ids: Vec<String>,
    at: Instant,
}

/// Puts a line back together: numbered parts in any order, or a line that B2 cut
/// into pieces arriving in order (B2: `dialog::Joiner`). The lines start with `prefix`:
/// [`PREFIX`] for the T3 requests, [`DIALOG`] for the dialogue.
pub struct Joiner {
    prefix: &'static str,
    pieces: HashMap<String, (String, Vec<String>, Instant)>,
    numbered: HashMap<(String, String), Numbered>,
}

impl Default for Joiner {
    fn default() -> Joiner {
        Joiner::with_prefix(PREFIX)
    }
}

impl Joiner {
    /// A joiner of the lines that start with `prefix`.
    pub fn with_prefix(prefix: &'static str) -> Joiner {
        Joiner {
            prefix,
            pieces: HashMap::new(),
            numbered: HashMap::new(),
        }
    }

    /// Drops what waited longer than [`TTL`]; gives the IDs of their messages, to erase.
    pub fn purge(&mut self) -> Vec<String> {
        let mut gone = Vec::new();
        self.pieces.retain(|_, (_, ids, at)| {
            let keep = at.elapsed() < TTL;
            if !keep {
                gone.append(ids);
            }
            keep
        });
        self.numbered.retain(|_, e| {
            let keep = e.at.elapsed() < TTL;
            if !keep {
                gone.append(&mut e.ids);
            }
            keep
        });
        gone
    }

    /// The whole line and the IDs of its messages, once its last part has come.
    pub fn push(&mut self, peer: &str, msg_id: &str, text: &str) -> Option<(String, Vec<String>)> {
        let prefix = self.prefix;
        if let Some(head) = text.strip_prefix(prefix).and_then(|t| t.strip_prefix('#')) {
            return self.push_part(peer, msg_id, head);
        }
        let (line, mut ids) = if text.trim_start().starts_with(prefix.trim_end()) {
            (text.to_string(), Vec::new())
        } else {
            let (mut line, ids, _) = self.pieces.remove(peer)?;
            line.push_str(text);
            (line, ids)
        };
        ids.push(msg_id.to_string());
        let done = line
            .trim()
            .strip_prefix(prefix.trim_end())
            .is_some_and(|j| serde_json::from_str::<Value>(j.trim()).is_ok());
        if done {
            self.pieces.remove(peer);
            return Some((line, ids));
        }
        if line.len() <= MAX_LINE {
            self.pieces
                .insert(peer.to_string(), (line, ids, Instant::now()));
        }
        None
    }

    fn push_part(&mut self, peer: &str, msg_id: &str, text: &str) -> Option<(String, Vec<String>)> {
        let (head, piece) = text.split_once(' ')?;
        let mut f = head.split('/');
        let (id, i, n): (&str, usize, usize) =
            (f.next()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?);
        if f.next().is_some() || !(1..=n).contains(&i) || n > MAX_LINE / 64 {
            return None;
        }
        let key = (peer.to_string(), id.to_string());
        let e = self.numbered.entry(key.clone()).or_insert(Numbered {
            n,
            got: Default::default(),
            bytes: 0,
            ids: Vec::new(),
            at: Instant::now(),
        });
        e.ids.push(msg_id.to_string());
        if e.got.insert(i, piece.to_string()).is_none() {
            e.bytes += piece.len();
        }
        // Longer than a request may be: dropped (its messages are erased by `purge`).
        if e.bytes > MAX_LINE {
            e.got.clear();
            e.n = usize::MAX;
        }
        if e.got.len() < e.n {
            return None;
        }
        let e = self.numbered.remove(&key)?;
        let line = format!("{}{}", self.prefix, e.got.into_values().collect::<String>());
        Some((line, e.ids))
    }
}

/// Who may ask.
pub enum Clients {
    Any,
    Listed(Vec<String>),
}

impl Clients {
    fn allows(&self, fp: &str) -> bool {
        match self {
            Clients::Any => true,
            Clients::Listed(l) => l.iter().any(|c| normalise(c) == fp),
        }
    }
}

/// A file received from a client, waiting for its request.
struct File {
    id: String,
    at: Instant,
}

/// The analysis node.
pub struct Agent {
    b2: Arc<dyn B2>,
    service: Arc<Service>,
    clients: Clients,
    keep: bool,
    joiner: Mutex<Joiner>,
    dialog: Mutex<Joiner>,
    files: Mutex<HashMap<(String, String), File>>,
    queued: AtomicUsize,
}

impl Agent {
    pub fn new(b2: Arc<dyn B2>, service: Arc<Service>, clients: Clients, keep: bool) -> Agent {
        Agent {
            b2,
            service,
            clients,
            keep,
            joiner: Mutex::default(),
            dialog: Mutex::new(Joiner::with_prefix(DIALOG)),
            files: Mutex::default(),
            queued: AtomicUsize::new(0),
        }
    }

    /// Reads the node's events until `b2 mcp` stops.
    pub fn run(self: Arc<Self>) -> Result<(), String> {
        let mut after: Option<u64> = None;
        loop {
            let mut args = json!({"wait_ms": 60_000, "max": 100});
            if let Some(a) = after {
                args["after"] = json!(a);
            }
            let r = self.b2.call("b2_events", args)?;
            // At least once a minute, even without events.
            self.purge();
            for e in result(&r).as_array().into_iter().flatten() {
                if let Some(seq) = e.get("seq").and_then(Value::as_u64) {
                    after = Some(after.map_or(seq, |a| a.max(seq)));
                }
                if let Some((from, line, ids)) = self.event(e) {
                    let me = self.clone();
                    std::thread::spawn(move || me.answer(&from, &line, ids));
                }
            }
        }
    }

    /// An event: a whole request to answer (client, line, message IDs), if any.
    pub fn event(&self, e: &Value) -> Option<(String, String, Vec<String>)> {
        self.purge();
        let conv = e.get("conversation")?;
        if conv.get("type")?.as_str()? != "private" || e["outgoing"].as_bool() == Some(true) {
            return None;
        }
        let from = normalise(conv.get("id")?.as_str()?);
        if !is_fingerprint(&from) {
            return None;
        }
        match e.get("event")?.as_str()? {
            "file" if self.clients.allows(&from) => {
                let name = e.get("name")?.as_str()?.to_string();
                let id = e.get("id")?.as_str()?.to_string();
                let mut files = self.files.lock().ok()?;
                files.insert(
                    (from, name),
                    File {
                        id,
                        at: Instant::now(),
                    },
                );
                None
            }
            "message" => {
                let text = e.get("text")?.as_str()?;
                if text.trim_start().starts_with(DIALOG.trim_end())
                    || self.dialog.lock().ok()?.pieces.contains_key(&from)
                {
                    let msg_id = e.get("msg_id").and_then(Value::as_str).unwrap_or("");
                    let (line, ids) = self.dialog.lock().ok()?.push(&from, msg_id, text)?;
                    self.dialogue(&from, &line, ids);
                    return None;
                }
                if !text.trim_start().starts_with(PREFIX.trim_end())
                    && !self.joiner.lock().ok()?.pieces.contains_key(&from)
                {
                    return None;
                }
                if !self.clients.allows(&from) {
                    eprintln!("nodus-guard: a request from a node not listed is ignored");
                    if let Some(id) = e.get("msg_id").and_then(Value::as_str) {
                        self.erase(vec![id.to_string()]);
                    }
                    return None;
                }
                let msg_id = e.get("msg_id").and_then(Value::as_str).unwrap_or("");
                let (line, ids) = self.joiner.lock().ok()?.push(&from, msg_id, text)?;
                Some((from, line, ids))
            }
            _ => None,
        }
    }

    /// Answers one request of `from` and erases it from the node.
    pub fn answer(&self, from: &str, line: &str, mut ids: Vec<String>) {
        let start = Instant::now();
        let reply = if self.queued.fetch_add(1, Ordering::SeqCst) >= MAX_QUEUE {
            Some(json!({"status": "busy", "retry_after_s": 5}))
        } else {
            None
        };
        let (kind, reply) = match reply {
            Some(r) => (decode(line).map(|(k, _)| k), r),
            None => match decode(line) {
                None => (None, json!({"status": "failed", "reason": "failed"})),
                Some((kind, v)) => (Some(kind.clone()), self.reply(from, &kind, v)),
            },
        };
        self.queued.fetch_sub(1, Ordering::SeqCst);
        let Some(kind) = kind else {
            // Not a request of version 2: no type to answer with.
            eprintln!("nodus-guard: a T3 message without a known type is ignored");
            self.erase(ids);
            return;
        };
        let mut reply = reply;
        reply["type"] = json!(kind);
        if reply.get("id").is_none() {
            reply["id"] = json!(request_id(line));
        }
        let status = reply
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("analysed")
            .to_string();
        for part in parts(&format!("{PREFIX}{reply}")) {
            match self
                .b2
                .call("b2_private", json!({"to": from, "text": part}))
            {
                Ok(r) => {
                    if let Some(id) = result(&r).get("msg_id").and_then(Value::as_str) {
                        ids.push(id.to_string());
                    }
                }
                Err(e) => {
                    eprintln!("nodus-guard: answer not sent: {e}");
                    break;
                }
            }
        }
        self.erase(ids);
        eprintln!(
            "nodus-guard: T3 {} {status} {} ms",
            kind.trim_start_matches("ai."),
            start.elapsed().as_millis()
        );
    }

    /// A whole line of the dialogue (`ids`: its messages): a `hello` gets `welcome`, so
    /// that its app stops saying `hello`. Every node gets it, also a node not listed:
    /// `welcome` admits to the dialogue only, and the T3 requests of a node not listed
    /// stay ignored. Without it, the app of a node not listed says `hello` again and
    /// again (it ignores a refusal of an agent: B2 0.34, `b2_app_node::agent::keep`). Every dialogue line is erased, as the
    /// `welcome` (unless `--keep-messages`). The analysis node has nothing else to say
    /// in the dialogue: any other line is only erased.
    fn dialogue(&self, from: &str, line: &str, mut ids: Vec<String>) {
        if is_hello(line) {
            match self
                .b2
                .call("b2_private", json!({"to": from, "text": welcome()}))
            {
                Ok(r) => {
                    if let Some(id) = result(&r).get("msg_id").and_then(Value::as_str) {
                        ids.push(id.to_string());
                    }
                    eprintln!("nodus-guard: dialogue hello, welcome sent");
                }
                Err(e) => eprintln!("nodus-guard: welcome not sent: {e}"),
            }
        }
        ids.retain(|i| !i.is_empty());
        self.erase(ids);
    }

    /// Erases messages from the node, unless `--keep-messages`.
    fn erase(&self, ids: Vec<String>) {
        if self.keep || ids.is_empty() {
            return;
        }
        if let Err(e) = self.b2.call("b2_delete_messages", json!({"ids": ids})) {
            eprintln!("nodus-guard: messages not erased: {e}");
        }
    }

    /// Deletes received files from the node's folder (`b2_delete_files`), unless
    /// `--keep-messages`.
    fn delete_files(&self, ids: Vec<String>) {
        if self.keep || ids.is_empty() {
            return;
        }
        if let Err(e) = self.b2.call("b2_delete_files", json!({"ids": ids})) {
            eprintln!("nodus-guard: files not deleted: {e}");
        }
    }

    /// Drops the parts and file names that waited too long, and erases their messages.
    fn purge(&self) {
        if let Ok(mut f) = self.files.lock() {
            f.retain(|_, f| f.at.elapsed() < TTL);
        }
        let mut gone = self
            .joiner
            .lock()
            .map(|mut j| j.purge())
            .unwrap_or_default();
        gone.extend(
            self.dialog
                .lock()
                .map(|mut j| j.purge())
                .unwrap_or_default(),
        );
        self.erase(gone);
    }

    /// The answer to a decoded request, as the T2 service gives it.
    fn reply(&self, from: &str, kind: &str, mut v: Value) -> Value {
        let (method, path) = match kind {
            "ai.capabilities" => ("GET", "/v2/capabilities"),
            "ai.screen" => ("POST", "/v2/screen"),
            "ai.language" => ("POST", "/v2/language"),
            "ai.translate" => ("POST", "/v2/translate"),
            "ai.correct" => ("POST", "/v2/correct"),
            _ => return json!({"status": "failed", "reason": "unsupported"}),
        };
        if kind == "ai.screen" {
            self.fetch_file(from, &mut v);
        }
        let body = serde_json::to_vec(&v).unwrap_or_default();
        // One place in the queue per B2 node.
        let r = self
            .service
            .handle_from(Some(from), method, path, None, &body);
        let answer: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
        let error = answer
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("failed");
        match r.status {
            200 => answer,
            503 => json!({"status": "busy", "retry_after_s": answer["retry_after_s"]}),
            413 => json!({"status": "failed", "reason": "too_large"}),
            404 | 405 => json!({"status": "failed", "reason": "unsupported"}),
            _ => json!({"status": "failed", "reason": error}),
        }
    }

    /// A file named `b2_file` in the request: read from the node and put in the request
    /// (`data`). A file that did not come stays named: its categories stay unchecked.
    fn fetch_file(&self, from: &str, v: &mut Value) {
        let Some(name) = v
            .pointer("/media/source/b2_file")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return;
        };
        let key = (from.to_string(), name);
        let start = Instant::now();
        let id = loop {
            if let Some(f) = self.files.lock().ok().and_then(|mut f| f.remove(&key)) {
                break f.id;
            }
            if start.elapsed() > FILE_WAIT {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let r = self.b2.call("b2_file", json!({"id": &id}));
        self.delete_files(vec![id]);
        let Ok(r) = r else {
            return;
        };
        let block = r.pointer("/content/1");
        let data = block
            .and_then(|b| b.get("data"))
            .or_else(|| block.and_then(|b| b.pointer("/resource/blob")))
            .and_then(Value::as_str);
        if let Some(data) = data {
            v["media"]["source"] = json!({ "data": data });
        }
    }
}

/// The type and the JSON of a T3 request.
fn decode(line: &str) -> Option<(String, Value)> {
    let body = line.trim().strip_prefix(PREFIX.trim_end())?;
    let v: Value = serde_json::from_str(body.trim()).ok()?;
    let kind = v.get("type")?.as_str()?.to_string();
    kind.starts_with("ai.").then_some((kind, v))
}

/// Whether a whole dialogue line (put back together) is a `hello`.
fn is_hello(line: &str) -> bool {
    if line.len() > MAX_LINE {
        return false;
    }
    let Some(body) = line.trim_start().strip_prefix(DIALOG.trim_end()) else {
        return false;
    };
    serde_json::from_str::<Value>(body.trim())
        .ok()
        .is_some_and(|v| v.get("kind").and_then(Value::as_str) == Some("hello"))
}

fn request_id(line: &str) -> String {
    decode(line)
        .and_then(|(_, v)| v.get("id").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use guard_engine::{Cascade, PersonalRules};
    use guard_wire::v2::{Capabilities, Function, Media};

    /// A B2 node in memory: what was called, and the files it holds.
    #[derive(Default)]
    struct FakeB2 {
        calls: Mutex<Vec<(String, Value)>>,
        files: HashMap<String, String>,
    }

    impl B2 for FakeB2 {
        fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
            self.calls.lock().unwrap().push((tool.into(), args.clone()));
            match tool {
                "b2_private" => {
                    let n = self.calls.lock().unwrap().len();
                    Ok(json!({"structuredContent": {"result": {"msg_id": format!("out{n}")}}}))
                }
                "b2_file" => {
                    let data = self.files.get(args["id"].as_str().unwrap()).ok_or("none")?;
                    Ok(json!({"content": [{"type": "text", "text": "{}"},
                        {"type": "image", "data": data, "mimeType": "image/png"}]}))
                }
                _ => Ok(json!({"structuredContent": {"result": null}})),
            }
        }
    }

    const FP: &str = "AB12CD34ab12cd34ab12cd34ab12cd34ab12cd34ab12cd34ab12cd34ab12cd34";

    fn agent(b2: Arc<FakeB2>, clients: Clients) -> Agent {
        let caps = Capabilities {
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
        };
        let service = Service::new(
            Cascade::new(vec![Box::new(PersonalRules)]).without_paths(),
            caps,
            None,
            None,
            2,
        );
        Agent::new(b2, Arc::new(service), clients, false)
    }

    fn message(from: &str, msg_id: &str, text: &str) -> Value {
        json!({"event": "message", "seq": 1, "msg_id": msg_id,
               "conversation": {"type": "private", "id": from},
               "from_peer": "3f9a1c0b7d2e4a65", "text": text, "outgoing": false})
    }

    /// The whole answer the fake node received, put back together.
    fn answer_of(b2: &FakeB2) -> Value {
        let mut j = Joiner::default();
        let mut out = None;
        for (tool, a) in b2.calls.lock().unwrap().iter() {
            if tool == "b2_private" {
                assert!(a["text"].as_str().unwrap().len() <= 255);
                if let Some((l, _)) = j.push("me", "x", a["text"].as_str().unwrap()) {
                    out = decode(&l).map(|(_, v)| v);
                }
            }
        }
        out.expect("an answer")
    }

    #[test]
    fn answers_a_request_in_parts_and_erases_it() {
        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Listed(vec![FP.into()]));
        let req = format!(
            "{PREFIX}{}",
            json!({"version": 2, "type": "ai.screen", "id": "r1",
                   "categories": ["personal_data", "nudity"],
                   "text": format!("appelle-moi au 06 12 34 56 78 {}", "x".repeat(300))})
        );
        let ps = parts(&req);
        assert!(ps.len() > 1);
        let mut whole = None;
        // In any order.
        for (i, p) in ps.iter().enumerate().rev() {
            whole = a.event(&message(&FP.to_lowercase(), &format!("in{i}"), p));
        }
        let (from, line, ids) = whole.expect("whole");
        assert_eq!(ids.len(), ps.len());
        a.answer(&from, &line, ids);
        let v = answer_of(&b2);
        assert_eq!(v["type"], "ai.screen");
        assert_eq!(v["id"], "r1");
        assert_eq!(v["status"], "analysed");
        assert_eq!(v["findings"][0]["category"], "personal_data");
        assert_eq!(v["unchecked"], json!(["nudity"]));
        let calls = b2.calls.lock().unwrap();
        let (tool, args) = calls.last().unwrap();
        assert_eq!(tool, "b2_delete_messages");
        let erased = args["ids"].as_array().unwrap();
        assert!(
            erased.contains(&json!("in0"))
                && erased
                    .iter()
                    .any(|i| i.as_str().unwrap().starts_with("out"))
        );
    }

    #[test]
    fn only_the_listed_nodes() {
        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Listed(vec![FP.into()]));
        let other = "ff".repeat(32);
        let req = format!(
            "{PREFIX}{}",
            json!({"version": 2, "type": "ai.capabilities", "id": "c"})
        );
        assert!(a.event(&message(&other, "m", &req)).is_none());
        assert!(a
            .event(&message("peer:3f9a1c0b7d2e4a65", "m", &req))
            .is_none());
        assert!(a.event(&message(FP, "m", "bonjour")).is_none());
        let any = agent(b2, Clients::Any);
        assert!(any.event(&message(&other, "m", &req)).is_some());
    }

    #[test]
    fn capabilities_and_errors() {
        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Any);
        let caps = format!(
            "{PREFIX}{}",
            json!({"version": 2, "type": "ai.capabilities", "id": "c1"})
        );
        a.answer(&FP.to_lowercase(), &caps, vec!["m".into()]);
        let v = answer_of(&b2);
        assert_eq!(
            (v["type"].as_str(), v["id"].as_str()),
            (Some("ai.capabilities"), Some("c1"))
        );
        assert_eq!(v["service"], "nodus-guard");

        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Any);
        let old = format!(
            "{PREFIX}{}",
            json!({"version": 1, "type": "ai.screen", "id": "v"})
        );
        a.answer(&FP.to_lowercase(), &old, vec![]);
        let v = answer_of(&b2);
        assert_eq!(
            (v["status"].as_str(), v["reason"].as_str()),
            (Some("failed"), Some("version"))
        );

        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Any);
        let lang = format!(
            "{PREFIX}{}",
            json!({"version": 2, "type": "ai.language", "id": "l", "text": "x"})
        );
        a.answer(&FP.to_lowercase(), &lang, vec![]);
        assert_eq!(answer_of(&b2)["reason"], "unsupported");
    }

    #[test]
    fn a_file_sent_before_its_request() {
        let mut b2 = FakeB2::default();
        b2.files.insert("1764-3f9a-r2-a.png".into(), "bnU=".into());
        let b2 = Arc::new(b2);
        let a = agent(b2.clone(), Clients::Any);
        let fp = FP.to_lowercase();
        let file = json!({"event": "file", "seq": 2, "id": "1764-3f9a-r2-a.png",
            "conversation": {"type": "private", "id": fp}, "name": "r2-a.png",
            "mime": "image/png", "size": 2});
        assert!(a.event(&file).is_none());
        let mut v = json!({"version": 2, "type": "ai.screen", "id": "r2",
            "categories": ["personal_data"], "text": "a.png",
            "media": {"mime": "image/png", "size": 2, "sha256": "", "source": {"b2_file": "r2-a.png"}}});
        a.fetch_file(&fp, &mut v);
        assert_eq!(v["media"]["source"], json!({"data": "bnU="}));
        let calls = b2.calls.lock().unwrap();
        assert!(calls.iter().any(|(t, _)| t == "b2_file"));
        assert!(calls
            .iter()
            .any(|(t, a)| t == "b2_delete_files" && a["ids"] == json!(["1764-3f9a-r2-a.png"])));
    }

    fn hello() -> String {
        // As B2 writes it: the kind first (serde, internally tagged).
        format!(
            "{DIALOG}{}",
            r#"{"kind":"hello","lang":"fr","app":"NodusRetis 0.35.0","primitives":["text","choice","input","media","uri"],"code":"k7q2m9x4t1w8r5z3b6n0c2v4h8"}"#
        )
    }

    #[test]
    fn a_hello_gets_welcome_and_both_are_erased() {
        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Listed(vec![FP.into()]));
        assert!(a.event(&message(FP, "h1", &hello())).is_none());
        let calls = b2.calls.lock().unwrap();
        assert_eq!(calls[0].0, "b2_private");
        assert_eq!(calls[0].1["to"], FP.to_lowercase());
        assert_eq!(calls[0].1["text"], welcome());
        assert_eq!(welcome(), r#"b2-dialog/1 {"kind":"welcome"}"#);
        assert_eq!(calls[1].0, "b2_delete_messages");
        assert_eq!(calls[1].1["ids"], json!(["h1", "out1"]));
        assert_eq!(calls.len(), 2);
    }

    #[test]
    fn a_hello_in_parts_gets_one_welcome_whatever_the_order_of_its_fields() {
        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Any);
        // The kind last: only the whole line says it is a `hello`.
        let line = format!(
            "{DIALOG}{}",
            r#"{"lang":"fr","app":"NodusRetis 0.35.0","code":"k7q2m9x4t1w8r5z3b6n0c2v4h8","kind":"hello"}"#
        );
        let cut = 40;
        let ps = [
            format!("{DIALOG}#a1b2c3/1/2 {}", &line[DIALOG.len()..cut]),
            format!("{DIALOG}#a1b2c3/2/2 {}", &line[cut..]),
        ];
        // In any order.
        for (i, p) in ps.iter().enumerate().rev() {
            assert!(a.event(&message(FP, &format!("p{i}"), p)).is_none());
        }
        let calls = b2.calls.lock().unwrap();
        let welcomes = calls.iter().filter(|(t, _)| t == "b2_private").count();
        assert_eq!(welcomes, 1);
        let (tool, args) = calls.last().unwrap();
        assert_eq!(tool, "b2_delete_messages");
        assert_eq!(args["ids"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn keep_messages_keeps_the_dialogue() {
        let b2 = Arc::new(FakeB2::default());
        let caps = agent(b2.clone(), Clients::Any);
        let a = Agent::new(b2.clone(), caps.service.clone(), Clients::Any, true);
        assert!(a.event(&message(FP, "h", &hello())).is_none());
        let calls = b2.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "b2_private");
    }

    #[test]
    fn a_node_not_listed_gets_welcome_but_no_analysis() {
        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Listed(vec![FP.into()]));
        let other = "ff".repeat(32);
        assert!(a.event(&message(&other, "h", &hello())).is_none());
        {
            let calls = b2.calls.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert_eq!(
                (calls[0].0.as_str(), &calls[0].1["to"]),
                ("b2_private", &json!(other))
            );
            assert_eq!(calls[1].1["ids"], json!(["h", "out1"]));
        }
        let req = format!(
            "{PREFIX}{}",
            json!({"version": 2, "type": "ai.capabilities", "id": "c"})
        );
        assert!(a.event(&message(&other, "r", &req)).is_none());
    }

    #[test]
    fn other_dialogue_lines_are_only_erased() {
        let b2 = Arc::new(FakeB2::default());
        let a = agent(b2.clone(), Clients::Any);
        let answer = format!("{DIALOG}{}", json!({"kind": "answer", "ask": "remark"}));
        assert!(a.event(&message(FP, "d", &answer)).is_none());
        let calls = b2.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "b2_delete_messages");
    }

    #[test]
    fn short_lines_go_whole() {
        assert_eq!(parts("b2-ai/2 {}"), vec!["b2-ai/2 {}".to_string()]);
        let long = format!("{PREFIX}{}", "é".repeat(300));
        for p in parts(&long) {
            assert!(p.len() <= 255, "{}", p.len());
        }
    }
}
