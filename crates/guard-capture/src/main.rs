// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! `nodus-guard-capture`: a text sample of public bitchat location channels, for the
//! bench (decision D11, `docs/BITCHAT-SAMPLE.md`). Runs on the lab machine only.
//!
//! - `survey`: listens to every relay of bitchat's list and counts, per geohash, the
//!   authors and messages. Writes counts only.
//! - `capture`: listens to the relays of the chosen geohashes and keeps their messages,
//!   pseudonymised, personal data masked, 12 months at most.

mod capture;
mod listen;
mod nostr;
mod relays;
mod survey;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use crate::listen::{now, Subscription};

#[derive(Parser)]
#[command(
    name = "nodus-guard-capture",
    version,
    about = "Text sample of public bitchat location channels"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// bitchat's relay list (CSV); default: the one of bitchat's repository.
    #[arg(long, global = true, value_name = "FILE")]
    relays: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Counts, per geohash, the authors and messages. Writes no text.
    Survey {
        /// The report (JSON), rewritten every 10 minutes.
        #[arg(long)]
        out: PathBuf,
        /// How long to listen (fractions allowed: 0.1 is 6 minutes).
        #[arg(long, default_value_t = 48.0)]
        hours: f64,
    },
    /// Keeps the messages of some geohashes.
    Capture {
        /// The sample's directory.
        #[arg(long)]
        dir: PathBuf,
        /// A geohash to keep (repeat the option for several).
        #[arg(long = "geohash", required = true)]
        geohashes: Vec<String>,
        /// How long to listen; 0: until stopped.
        #[arg(long, default_value_t = 0.0)]
        hours: f64,
        /// Days kept; older days are deleted.
        #[arg(long, default_value_t = 365)]
        keep_days: u64,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let list = relays::load(cli.relays.as_deref())?;
    match cli.command {
        Command::Survey { out, hours } => survey(&list, &out, hours),
        Command::Capture {
            dir,
            geohashes,
            hours,
            keep_days,
        } => capture(&list, &dir, &geohashes, hours, keep_days),
    }
}

/// Every host of the list, and bitchat's default relays.
fn all_hosts(list: &[relays::Relay]) -> Vec<String> {
    let mut hosts: Vec<String> = list.iter().map(|r| r.url()).collect();
    for h in relays::DEFAULT {
        let url = format!("wss://{h}");
        if !hosts.contains(&url) {
            hosts.push(url);
        }
    }
    hosts
}

fn deadline(hours: f64) -> Option<Instant> {
    (hours > 0.0).then(|| Instant::now() + Duration::from_secs_f64(hours * 3600.0))
}

fn survey(list: &[relays::Relay], out: &Path, hours: f64) -> Result<()> {
    let hosts = all_hosts(list);
    let (tx, rx) = mpsc::channel();
    let sub = Subscription {
        kinds: vec![nostr::MESSAGE, nostr::PRESENCE],
        geohashes: Vec::new(),
    };
    for url in &hosts {
        listen::spawn(url.clone(), sub.clone(), tx.clone());
    }
    drop(tx);
    eprintln!(
        "survey: {} relays, {hours} h, report in {}",
        hosts.len(),
        out.display()
    );
    let since = now();
    let end = deadline(hours);
    let mut s = survey::Survey::default();
    let mut written = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok((_, e)) => s.add(&e),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => bail!("every relay stopped"),
        }
        let done = end.is_some_and(|d| Instant::now() >= d);
        if done || written.elapsed() >= Duration::from_secs(600) {
            write_atomic(
                out,
                &serde_json::to_string_pretty(&s.report(since, now(), hosts.len()))?,
            )?;
            written = Instant::now();
        }
        if done {
            return Ok(());
        }
    }
}

fn capture(
    list: &[relays::Relay],
    dir: &Path,
    geohashes: &[String],
    hours: f64,
    keep_days: u64,
) -> Result<()> {
    let mut hosts: Vec<String> = Vec::new();
    for g in geohashes {
        if !relays::is_geohash(g) {
            bail!("not a geohash: {g}");
        }
        for r in relays::of_geohash(list, &g.to_ascii_lowercase()) {
            if !hosts.contains(&r.url()) {
                hosts.push(r.url());
            }
        }
    }
    for h in relays::DEFAULT {
        let url = format!("wss://{h}");
        if !hosts.contains(&url) {
            hosts.push(url);
        }
    }
    let mut rec = capture::Recorder::open(dir, geohashes)?;
    let (tx, rx) = mpsc::channel();
    let sub = Subscription {
        kinds: vec![nostr::MESSAGE],
        geohashes: geohashes.iter().map(|g| g.to_ascii_lowercase()).collect(),
    };
    for url in &hosts {
        listen::spawn(url.clone(), sub.clone(), tx.clone());
    }
    drop(tx);
    eprintln!(
        "capture: {} geohashes, {} relays, into {}",
        geohashes.len(),
        hosts.len(),
        dir.display()
    );
    let end = deadline(hours);
    let mut pruned: Option<Instant> = None;
    let mut kept = 0u64;
    let mut counted = Instant::now();
    loop {
        if pruned.is_none_or(|p| p.elapsed() >= Duration::from_secs(3600)) {
            let n = rec.prune(now(), keep_days)?;
            if n > 0 {
                eprintln!("capture: {n} old days deleted");
            }
            pruned = Some(Instant::now());
        }
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok((_, e)) => {
                if rec.record(&e).context("sample")? {
                    kept += 1;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => bail!("every relay stopped"),
        }
        if counted.elapsed() >= Duration::from_secs(3600) {
            eprintln!("capture: {kept} messages kept in the last hour");
            kept = 0;
            counted = Instant::now();
        }
        if end.is_some_and(|d| Instant::now() >= d) {
            return Ok(());
        }
    }
}

/// Writes a file whole or not at all.
fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).with_context(|| tmp.display().to_string())?;
    std::fs::rename(&tmp, path).with_context(|| path.display().to_string())?;
    Ok(())
}
