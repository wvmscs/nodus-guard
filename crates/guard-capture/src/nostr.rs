// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! The part of Nostr the capture needs: a subscription, and the events of bitchat's
//! location channels (kind 20000: a message; kind 20001: a presence, empty).
//!
//! Signatures are not checked: the sample counts and reads messages, it trusts none.

use serde::Deserialize;
use serde_json::{json, Value};

/// A message of a location channel.
pub const MESSAGE: u32 = 20000;
/// A presence in a location channel (empty content).
pub const PRESENCE: u32 = 20001;

/// An event, as a relay sends it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Event {
    pub id: String,
    pub pubkey: String,
    pub created_at: u64,
    pub kind: u32,
    #[serde(default)]
    pub tags: Vec<Vec<String>>,
    #[serde(default)]
    pub content: String,
}

impl Event {
    /// The first value of a tag.
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|t| t.first().map(String::as_str) == Some(name))
            .and_then(|t| t.get(1))
            .map(String::as_str)
    }

    /// The geohash of the channel, in lower case.
    pub fn geohash(&self) -> Option<String> {
        self.tag("g")
            .filter(|g| crate::relays::is_geohash(g))
            .map(str::to_ascii_lowercase)
    }

    /// True when the sender was not in the place ("teleport").
    pub fn teleport(&self) -> bool {
        self.tags.iter().any(|t| {
            t.first().map(String::as_str) == Some("t")
                && t.get(1).map(String::as_str) == Some("teleport")
        })
    }
}

/// The subscription: kinds 20000 and 20001 from now on, of some geohashes or of all.
pub fn request(id: &str, kinds: &[u32], geohashes: &[String], since: u64) -> String {
    let mut filter = json!({"kinds": kinds, "since": since});
    if !geohashes.is_empty() {
        filter["#g"] = json!(geohashes);
    }
    json!(["REQ", id, filter]).to_string()
}

/// An event of a relay message `["EVENT", <sub>, <event>]`; anything else: none.
pub fn event(message: &str) -> Option<Event> {
    let v: Value = serde_json::from_str(message).ok()?;
    let a = v.as_array()?;
    if a.first()?.as_str()? != "EVENT" {
        return None;
    }
    serde_json::from_value(a.get(2)?.clone()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_bitchat_message() {
        let m = r#"["EVENT","s",{"id":"ab","pubkey":"cd","created_at":1764700000,"kind":20000,
            "tags":[["g","U09tv"],["n","léa"],["t","teleport"]],"content":"salut","sig":"x"}]"#;
        let e = event(m).unwrap();
        assert_eq!(e.kind, MESSAGE);
        assert_eq!(e.geohash().as_deref(), Some("u09tv"));
        assert_eq!(e.tag("n"), Some("léa"));
        assert!(e.teleport());
        assert_eq!(e.content, "salut");
        assert!(event(r#"["EOSE","s"]"#).is_none());
        assert!(event("not json").is_none());
        let bad = r#"["EVENT","s",{"id":"ab","pubkey":"cd","created_at":1,"kind":20000,"tags":[["g","ua!"]]}]"#;
        assert_eq!(event(bad).unwrap().geohash(), None);
    }

    #[test]
    fn subscribes() {
        assert_eq!(
            request("s", &[MESSAGE, PRESENCE], &[], 5),
            r#"["REQ","s",{"kinds":[20000,20001],"since":5}]"#
        );
        let r: Value = serde_json::from_str(&request("s", &[MESSAGE], &["u09".into()], 5)).unwrap();
        assert_eq!(r[2]["#g"][0], "u09");
    }
}
