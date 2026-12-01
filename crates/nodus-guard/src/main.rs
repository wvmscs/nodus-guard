// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! `nodus-guard`: the content screening service of B2.
//!
//! - `nodus-guard screen`: transport T1, the program a B2 node starts once per content
//!   (version 1 today). No screening is coded yet: it reads the request, then fails, so
//!   the node keeps the content hidden ("not analysed"). Never "nothing found" by default.
//! - `nodus-guard capabilities`: what the service can do (version 2).
//! - `nodus-guard schema <dir>`: writes the JSON schema of every message.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use guard_wire::v2::{self, Capabilities};
use guard_wire::{schemas, v1};

/// Name of the service in its capabilities (decision D2, 2026-12-01).
const SERVICE: &str = "nodus-guard";

#[derive(Parser)]
#[command(
    name = "nodus-guard",
    version,
    about = "Content screening service for B2"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Transport T1: one request (version 1) on standard input, one answer on output.
    Screen,
    /// Prints the capabilities (version 2) in JSON.
    Capabilities,
    /// Writes the JSON schema of every message into a directory.
    Schema {
        /// The directory (`v1/` and `v2/` are made in it).
        dir: PathBuf,
    },
}

/// What this build can do: nothing checked yet, so a node keeps every content hidden.
fn capabilities() -> Capabilities {
    Capabilities {
        version: v2::VERSION,
        service: SERVICE.into(),
        service_version: env!("CARGO_PKG_VERSION").into(),
        models: Vec::new(),
        categories: Vec::new(),
        media: Vec::new(),
        max_bytes: 0,
        languages: Vec::new(),
        functions: Vec::new(),
        remote: false,
    }
}

/// Transport T1. The content is read, never written anywhere (specification §6.1).
fn screen(input: &[u8]) -> Result<v1::Answer, String> {
    let request = v1::Request::parse(input)?;
    // No detector yet: every category asked for is unchecked, and version 1 cannot say
    // so; failing keeps the content hidden.
    let answer = v2::ScreenAnswer {
        version: v2::VERSION,
        id: String::new(),
        status: v2::Status::Analysed,
        findings: Vec::new(),
        unchecked: request.categories.clone(),
        lang: None,
        model: None,
        duration_ms: None,
        reason: None,
        retry_after_s: None,
    };
    answer.to_v1().map_err(|e| format!("not analysed: {e:?}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("nodus-guard: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    match Cli::parse().command {
        Command::Screen => {
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input)?;
            match screen(&input) {
                Ok(answer) => {
                    let mut out = std::io::stdout().lock();
                    serde_json::to_writer(&mut out, &answer)?;
                    out.write_all(b"\n")?;
                    Ok(ExitCode::SUCCESS)
                }
                // The reason, never the content.
                Err(reason) => {
                    eprintln!("nodus-guard: {reason}");
                    Ok(ExitCode::from(2))
                }
            }
        }
        Command::Capabilities => {
            println!("{}", serde_json::to_string_pretty(&capabilities())?);
            Ok(ExitCode::SUCCESS)
        }
        Command::Schema { dir } => {
            for (name, schema) in schemas() {
                let path = dir.join(name);
                std::fs::create_dir_all(path.parent().expect("a file in a directory"))?;
                std::fs::write(&path, serde_json::to_string_pretty(&schema)? + "\n")
                    .with_context(|| path.display().to_string())?;
                println!("{}", path.display());
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_claimed_before_a_detector_exists() {
        let c = capabilities();
        assert_eq!(c.service, "nodus-guard");
        assert!(c.categories.is_empty() && c.functions.is_empty() && !c.remote);
    }

    /// Until screening is coded, every content stays hidden: T1 fails, never answers
    /// "nothing found".
    #[test]
    fn screen_fails_rather_than_says_nothing_found() {
        let req = br#"{"version":1,"categories":["nudity"],"text":"bonjour"}"#;
        assert!(screen(req).unwrap_err().starts_with("not analysed"));
        assert!(screen(b"{}").is_err());
        // No category asked for: nothing to check, an empty answer is true.
        let none = br#"{"version":1,"categories":[],"text":"bonjour"}"#;
        assert_eq!(screen(none).unwrap(), v1::Answer::default());
    }
}
