// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! A client of `b2 mcp` (NodusRetis, `docs/mcp/interface.md`): JSON-RPC 2.0, one message
//! per line, on the standard input and output of the program. Several calls may wait at
//! once (16 at most on the side of `b2 mcp`); a thread reads the answers and gives each
//! to its caller.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

/// The tools of a B2 node, as the analysis node uses them.
pub trait B2: Send + Sync {
    /// Calls a tool; gives its whole result (`content`, `structuredContent`), or the
    /// cause of the error.
    fn call(&self, tool: &str, args: Value) -> Result<Value, String>;
}

/// The value of a result (`structuredContent.result`).
pub fn result(v: &Value) -> &Value {
    v.pointer("/structuredContent/result")
        .unwrap_or(&Value::Null)
}

type Pending = Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>;

/// `b2 mcp`, started by this program.
pub struct Mcp {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    pending: Pending,
    next: AtomicU64,
}

/// Longest wait for one answer (`b2_events` waits 60 s at most).
const CALL_TIMEOUT: Duration = Duration::from_secs(90);

impl Mcp {
    /// Starts `program` with `args` (such as `mcp --allow-send`) and opens the session.
    pub fn start(program: &str, args: &[String]) -> Result<Mcp, String> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let stdin = child.stdin.take().ok_or("no standard input")?;
        let stdout = child.stdout.take().ok_or("no standard output")?;
        let pending: Pending = Arc::default();
        let readers = pending.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let Some(id) = v.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                if let Some(tx) = readers.lock().ok().and_then(|mut p| p.remove(&id)) {
                    let _ = tx.send(v);
                }
            }
            // The program stopped: every waiting call fails.
            if let Ok(mut p) = readers.lock() {
                p.clear();
            }
        });
        let mcp = Mcp {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            pending,
            next: AtomicU64::new(1),
        };
        mcp.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "nodus-guard", "version": env!("CARGO_PKG_VERSION")},
            }),
        )?;
        mcp.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(mcp)
    }

    fn send(&self, v: &Value) -> Result<(), String> {
        let mut w = self.stdin.lock().map_err(|_| "b2 mcp: lock")?;
        writeln!(w, "{v}")
            .and_then(|_| w.flush())
            .map_err(|e| format!("b2 mcp stopped: {e}"))
    }

    fn request(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.pending
            .lock()
            .map_err(|_| "b2 mcp: lock")?
            .insert(id, tx);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let v = rx.recv_timeout(CALL_TIMEOUT).map_err(|_| {
            if let Ok(mut p) = self.pending.lock() {
                p.remove(&id);
            }
            format!("b2 mcp: no answer to {method}")
        })?;
        if let Some(e) = v.get("error") {
            return Err(format!(
                "b2 mcp: {}",
                e["message"].as_str().unwrap_or("error")
            ));
        }
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    }
}

impl B2 for Mcp {
    fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        let r = self.request("tools/call", json!({"name": tool, "arguments": args}))?;
        if r.get("isError").and_then(Value::as_bool) == Some(true) {
            let cause = r
                .pointer("/content/0/text")
                .and_then(Value::as_str)
                .unwrap_or("error");
            return Err(format!("{tool}: {cause}"));
        }
        Ok(r)
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// `cat` sends each request back: an answer with the request's `id`, which shows the
    /// way there and back.
    #[test]
    fn talks_json_rpc_over_the_standard_input_and_output() {
        let mcp = Mcp::start("cat", &[]).unwrap();
        let r = mcp.call("b2_status", json!({})).unwrap();
        assert_eq!(r, Value::Null);
        assert!(Mcp::start("/no/such/b2", &[]).is_err());
    }
}
