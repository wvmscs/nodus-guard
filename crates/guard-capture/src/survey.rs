// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which location channels are busy: counts only, per geohash. No text and no key is
//! written; keys are held in memory, hashed, to count distinct authors.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::nostr::{Event, MESSAGE, PRESENCE};
use crate::relays;

/// A short hash, to count without keeping.
pub fn digest(s: &str) -> u64 {
    let h = Sha256::digest(s.as_bytes());
    u64::from_le_bytes(h[..8].try_into().expect("8 bytes"))
}

#[derive(Default)]
struct Channel {
    writers: HashSet<u64>,
    present: HashSet<u64>,
    messages: u64,
    teleport: u64,
    hours: HashSet<u64>,
}

/// The counts of one geohash.
#[derive(Debug, Serialize, PartialEq)]
pub struct Row {
    pub geohash: String,
    /// Its length: 2 region, 4 province, 5 city, 6 neighbourhood, 7 block, 8 building.
    pub level: usize,
    pub lat: f64,
    pub lon: f64,
    /// Distinct authors who wrote (ranking key: one bot cannot lead).
    pub writers: usize,
    /// Distinct authors present (presence events).
    pub present: usize,
    pub messages: u64,
    /// Messages of senders who were not there.
    pub teleport_messages: u64,
    /// Hours with at least one message.
    pub active_hours: usize,
}

/// The survey's report.
#[derive(Debug, Serialize)]
pub struct Report {
    pub since: u64,
    pub until: u64,
    pub relays: usize,
    pub geohashes: Vec<Row>,
}

#[derive(Default)]
pub struct Survey {
    channels: BTreeMap<String, Channel>,
    seen: HashSet<u64>,
}

impl Survey {
    /// Counts an event (once, whichever relay sent it).
    pub fn add(&mut self, e: &Event) {
        let Some(g) = e.geohash() else { return };
        if !self.seen.insert(digest(&e.id)) {
            return;
        }
        let c = self.channels.entry(g).or_default();
        let author = digest(&e.pubkey);
        match e.kind {
            MESSAGE => {
                c.writers.insert(author);
                c.messages += 1;
                if e.teleport() {
                    c.teleport += 1;
                }
                c.hours.insert(e.created_at / 3600);
            }
            PRESENCE => {
                c.present.insert(author);
            }
            _ => {}
        }
    }

    /// The geohashes, busiest first.
    pub fn report(&self, since: u64, until: u64, relays: usize) -> Report {
        let mut rows: Vec<Row> = self
            .channels
            .iter()
            .map(|(g, c)| {
                let (lat, lon) = relays::centre(g).unwrap_or_default();
                Row {
                    geohash: g.clone(),
                    level: g.len(),
                    lat: (lat * 100.0).round() / 100.0,
                    lon: (lon * 100.0).round() / 100.0,
                    writers: c.writers.len(),
                    present: c.present.len(),
                    messages: c.messages,
                    teleport_messages: c.teleport,
                    active_hours: c.hours.len(),
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            (b.writers, b.messages, b.present)
                .cmp(&(a.writers, a.messages, a.present))
                .then_with(|| a.geohash.cmp(&b.geohash))
        });
        Report {
            since,
            until,
            relays,
            geohashes: rows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, author: &str, kind: u32, g: &str, teleport: bool) -> Event {
        let mut tags = vec![vec!["g".to_string(), g.to_string()]];
        if teleport {
            tags.push(vec!["t".into(), "teleport".into()]);
        }
        Event {
            id: id.into(),
            pubkey: author.into(),
            created_at: 7200,
            kind,
            tags,
            content: "texte".into(),
        }
    }

    #[test]
    fn ranks_by_distinct_writers() {
        let mut s = Survey::default();
        for i in 0..5 {
            s.add(&ev(&format!("bot{i}"), "bot", MESSAGE, "u0", false));
        }
        s.add(&ev("a", "alice", MESSAGE, "u09", false));
        s.add(&ev("a", "alice", MESSAGE, "u09", false)); // the same, from another relay
        s.add(&ev("b", "bob", MESSAGE, "u09", true));
        s.add(&ev("p", "carol", PRESENCE, "u09", false));
        let r = s.report(0, 1, 3);
        assert_eq!(r.geohashes[0].geohash, "u09");
        assert_eq!(
            (
                r.geohashes[0].writers,
                r.geohashes[0].messages,
                r.geohashes[0].present
            ),
            (2, 2, 1)
        );
        assert_eq!(r.geohashes[0].teleport_messages, 1);
        assert_eq!(r.geohashes[1].messages, 5);
        let json = serde_json::to_string(&r).unwrap();
        assert!(!json.contains("texte") && !json.contains("alice"));
    }
}
