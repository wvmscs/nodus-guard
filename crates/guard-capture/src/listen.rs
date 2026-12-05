// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! One thread per relay: subscribe, pass every event on, reconnect after a failure (wait
//! doubling from 5 s to 5 min). The log says which relay and what state, never a content.

use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message, WebSocket};

use crate::nostr::{self, Event};

/// What the relays are asked for.
#[derive(Clone, Debug)]
pub struct Subscription {
    pub kinds: Vec<u32>,
    /// Empty: every geohash.
    pub geohashes: Vec<String>,
}

/// Now, in seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Starts listening to a relay (`wss://…` or `ws://…`); the events go to `out`. The
/// thread ends when `out` is closed.
pub fn spawn(url: String, sub: Subscription, out: Sender<(String, Event)>) {
    thread::spawn(move || {
        let mut wait = Duration::from_secs(5);
        loop {
            match session(&url, &sub, &out) {
                Ok(()) => return,
                Err(e) => eprintln!("{url}: {e}; again in {} s", wait.as_secs()),
            }
            thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_secs(300));
        }
    });
}

/// How long a silent connection is kept before a ping, then before it is dropped.
const SILENCE: Duration = Duration::from_secs(120);

/// One connection. `Ok`: the receiver is gone, stop. `Err`: connect again.
fn session(url: &str, sub: &Subscription, out: &Sender<(String, Event)>) -> Result<(), String> {
    let (mut ws, _) = tungstenite::connect(url).map_err(|e| format!("connect: {e}"))?;
    set_timeout(&mut ws);
    let since = now().saturating_sub(60);
    ws.send(Message::text(nostr::request(
        "nodus-guard",
        &sub.kinds,
        &sub.geohashes,
        since,
    )))
    .map_err(|e| format!("subscribe: {e}"))?;
    eprintln!("{url}: listening");
    let host = url.split("://").nth(1).unwrap_or(url).to_string();
    let mut silent = false;
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => {
                silent = false;
                if let Some(e) = nostr::event(&t) {
                    if out.send((host.clone(), e)).is_err() {
                        return Ok(());
                    }
                } else if t.starts_with("[\"CLOSED\"") {
                    return Err("subscription closed by the relay".into());
                }
            }
            Ok(_) => silent = false,
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                if silent {
                    return Err("no answer to a ping".into());
                }
                silent = true;
                ws.send(Message::Ping(Vec::new().into()))
                    .map_err(|e| format!("ping: {e}"))?;
            }
            Err(e) => return Err(format!("read: {e}")),
        }
    }
}

fn set_timeout(ws: &mut WebSocket<MaybeTlsStream<TcpStream>>) {
    let tcp = match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s,
        MaybeTlsStream::Rustls(s) => &mut s.sock,
        _ => return,
    };
    let _ = tcp.set_read_timeout(Some(SILENCE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[test]
    fn subscribes_and_passes_events_on() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let relay = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let req = ws.read().unwrap().into_text().unwrap().to_string();
            ws.send(Message::text(r#"["EOSE","nodus-guard"]"#)).unwrap();
            ws.send(Message::text(
                r#"["EVENT","nodus-guard",{"id":"1","pubkey":"p","created_at":1,"kind":20000,"tags":[["g","u09"]],"content":"salut"}]"#,
            ))
            .unwrap();
            req
        });
        let (tx, rx) = mpsc::channel();
        spawn(
            url,
            Subscription {
                kinds: vec![nostr::MESSAGE],
                geohashes: vec!["u09".into()],
            },
            tx,
        );
        let (host, e) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(host.starts_with("127.0.0.1:"));
        assert_eq!(e.content, "salut");
        let req: serde_json::Value = serde_json::from_str(&relay.join().unwrap()).unwrap();
        assert_eq!(req[0], "REQ");
        assert_eq!(req[2]["#g"][0], "u09");
    }
}
