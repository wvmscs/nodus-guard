// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sample: the messages of the chosen geohashes, one JSON line each, in
//! `<dir>/<geohash>/<yyyy-mm-dd>.jsonl`.
//!
//! At capture, the author's key becomes a pseudonym (a keyed hash, per geohash; the key
//! stays in `<dir>/.salt`), the nickname is dropped and personal data is masked. Files
//! older than the retention are deleted.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::nostr::{Event, MESSAGE};
use crate::survey::digest;

/// The notice of the collection, written into the sample's directory.
pub const NOTICE: &str = include_str!("../../../docs/COLLECTION-NOTICE.fr.md");

/// Longest text kept, in characters.
const MAX_CHARS: usize = 4000;

/// One message of the sample.
#[derive(Debug, Serialize, PartialEq)]
pub struct Line {
    /// When it was written (seconds since 1970).
    pub time: u64,
    pub geohash: String,
    /// Pseudonym of the author in this geohash.
    pub author: String,
    /// The sender was not there.
    pub teleport: bool,
    /// The text, personal data masked.
    pub text: String,
}

pub struct Recorder {
    dir: PathBuf,
    salt: Vec<u8>,
    geohashes: Vec<String>,
    seen: HashSet<u64>,
}

impl Recorder {
    /// Opens the sample's directory: the key of the pseudonyms (made once), the notice.
    pub fn open(dir: &Path, geohashes: &[String]) -> Result<Recorder> {
        fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
        let salt_file = dir.join(".salt");
        let salt = match fs::read(&salt_file) {
            Ok(s) if s.len() >= 32 => s,
            _ => {
                let mut s = vec![0u8; 32];
                getrandom::fill(&mut s).map_err(|e| anyhow::anyhow!("random: {e}"))?;
                fs::write(&salt_file, &s).context("key of the pseudonyms")?;
                s
            }
        };
        fs::write(dir.join("NOTICE.fr.md"), NOTICE).context("notice")?;
        Ok(Recorder {
            dir: dir.to_path_buf(),
            salt,
            geohashes: geohashes.iter().map(|g| g.to_ascii_lowercase()).collect(),
            seen: HashSet::new(),
        })
    }

    fn pseudonym(&self, geohash: &str, pubkey: &str) -> String {
        let mut h = Sha256::new();
        h.update(&self.salt);
        h.update(geohash.as_bytes());
        h.update([0]);
        h.update(pubkey.as_bytes());
        h.finalize()[..6]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The line of an event, when it belongs to the sample.
    pub fn line(&mut self, e: &Event) -> Option<Line> {
        if e.kind != MESSAGE || e.content.trim().is_empty() {
            return None;
        }
        let g = e.geohash()?;
        if !self.geohashes.contains(&g) || !self.seen.insert(digest(&e.id)) {
            return None;
        }
        let text: String = e.content.chars().take(MAX_CHARS).collect();
        Some(Line {
            time: e.created_at,
            author: self.pseudonym(&g, &e.pubkey),
            teleport: e.teleport(),
            text: guard_engine::personal::redact(&text, &guard_engine::personal::find(&text)),
            geohash: g,
        })
    }

    /// Appends an event to the sample. True when it was written.
    pub fn record(&mut self, e: &Event) -> Result<bool> {
        let Some(line) = self.line(e) else {
            return Ok(false);
        };
        let dir = self.dir.join(&line.geohash);
        fs::create_dir_all(&dir)?;
        let file = dir.join(format!("{}.jsonl", date(line.time)));
        let mut f = OpenOptions::new().create(true).append(true).open(&file)?;
        writeln!(f, "{}", serde_json::to_string(&line)?)?;
        Ok(true)
    }

    /// Deletes the days older than `days` (by their file name). Returns how many.
    pub fn prune(&self, now: u64, days: u64) -> Result<usize> {
        let limit = date(now.saturating_sub(days * 86_400));
        let mut n = 0;
        for g in fs::read_dir(&self.dir)? {
            let g = g?.path();
            if !g.is_dir() {
                continue;
            }
            for f in fs::read_dir(&g)? {
                let f = f?.path();
                let name = f.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
                if f.extension().is_some_and(|x| x == "jsonl") && name < limit.as_str() {
                    fs::remove_file(&f)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }
}

/// The day (UTC, `yyyy-mm-dd`) of a time in seconds since 1970.
pub fn date(secs: u64) -> String {
    // Howard Hinnant's civil_from_days.
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, author: &str, g: &str, text: &str) -> Event {
        Event {
            id: id.into(),
            pubkey: author.into(),
            created_at: 1_764_720_000, // 2025-12-03
            kind: MESSAGE,
            tags: vec![vec!["g".into(), g.into()], vec!["n".into(), "Léa".into()]],
            content: text.into(),
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("nodus-guard-capture-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_764_720_000), "2025-12-03");
        assert_eq!(date(951_782_400), "2000-02-29");
    }

    #[test]
    fn records_pseudonymised_and_masked() {
        let d = dir("rec");
        let mut r = Recorder::open(&d, &["u09tv".into()]).unwrap();
        assert!(r
            .record(&ev("1", "key-a", "u09tv", "appelle le 06 12 34 56 78"))
            .unwrap());
        assert!(!r.record(&ev("1", "key-a", "u09tv", "x")).unwrap(), "once");
        assert!(
            !r.record(&ev("2", "key-a", "u0", "ailleurs")).unwrap(),
            "other geohash"
        );
        assert!(
            !r.record(&ev("3", "key-a", "u09tv", "  ")).unwrap(),
            "empty"
        );
        let text = fs::read_to_string(d.join("u09tv/2025-12-03.jsonl")).unwrap();
        assert!(!text.contains("06 12") && !text.contains("key-a") && !text.contains("Léa"));
        let line: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(line["author"].as_str().unwrap().len(), 12);
        assert!(fs::read_to_string(d.join("NOTICE.fr.md"))
            .unwrap()
            .contains("recherche"));

        // The same key of pseudonyms after a restart.
        let first = line["author"].clone();
        let mut again = Recorder::open(&d, &["u09tv".into()]).unwrap();
        let l = again.line(&ev("9", "key-a", "u09tv", "re")).unwrap();
        assert_eq!(serde_json::json!(l.author), first);
        // Another geohash: another pseudonym.
        let mut both = Recorder::open(&d, &["u09tv".into(), "u0".into()]).unwrap();
        assert_ne!(
            serde_json::json!(both.line(&ev("8", "key-a", "u0", "x")).unwrap().author),
            first
        );
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn deletes_old_days() {
        let d = dir("prune");
        let r = Recorder::open(&d, &["u0".into()]).unwrap();
        fs::create_dir_all(d.join("u0")).unwrap();
        fs::write(d.join("u0/2024-01-01.jsonl"), "").unwrap();
        fs::write(d.join("u0/2025-12-03.jsonl"), "").unwrap();
        assert_eq!(r.prune(1_764_720_000, 365).unwrap(), 1);
        assert!(d.join("u0/2025-12-03.jsonl").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
