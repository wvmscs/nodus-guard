// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! `nodus-guard`: the content screening service of B2.
//!
//! - `nodus-guard screen`: transport T1, the program a B2 node starts once per content
//!   (version 1 today). It answers only when every category asked for was checked;
//!   otherwise it fails, so the node keeps the content hidden ("not analysed"). Never
//!   "nothing found" by default. Checked today: personal data in a text, without a model.
//! - `nodus-guard capabilities`: what the service can do (version 2).
//! - `nodus-guard schema <dir>`: writes the JSON schema of every message.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use guard_engine::Cascade;
use guard_wire::v2::{self, Capabilities, Function, Media, ScreenRequest};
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

/// What this build can do. A category is listed when it is checked on a text; the
/// answer of each request still says what was not checked (a file, for now).
fn capabilities(cascade: &Cascade) -> Capabilities {
    let categories = cascade.categories(Media::Text);
    let screens = !categories.is_empty();
    Capabilities {
        version: v2::VERSION,
        service: SERVICE.into(),
        service_version: env!("CARGO_PKG_VERSION").into(),
        models: Vec::new(),
        categories,
        media: if screens {
            vec![Media::Text]
        } else {
            Vec::new()
        },
        max_bytes: 0,
        languages: Vec::new(),
        functions: if screens {
            vec![Function::Screen]
        } else {
            Vec::new()
        },
        remote: false,
    }
}

/// Transport T1. The content is read, never written anywhere (specification §6.1).
fn screen(cascade: &Cascade, input: &[u8]) -> Result<v1::Answer, String> {
    let request = v1::Request::parse(input)?;
    let answer = cascade.screen(&ScreenRequest::from_v1("t1", &request));
    // Version 1 cannot say "not checked": failing keeps the content hidden.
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
            match screen(&Cascade::standard(), &input) {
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
            println!(
                "{}",
                serde_json::to_string_pretty(&capabilities(&Cascade::standard()))?
            );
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
    use guard_wire::{Category, Grade};

    #[test]
    fn capabilities_list_what_is_checked() {
        let c = capabilities(&Cascade::standard());
        assert_eq!(c.service, "nodus-guard");
        assert_eq!(c.categories, [Category::PersonalData]);
        assert_eq!(c.media, [Media::Text]);
        assert!(!c.remote);
        let none = capabilities(&Cascade::new(Vec::new()));
        assert!(none.categories.is_empty() && none.functions.is_empty());
    }

    #[test]
    fn screens_personal_data_in_a_text() {
        let c = Cascade::standard();
        let req = br#"{"version":1,"categories":["personal_data"],"text":"mon 06 12 34 56 78"}"#;
        let a = screen(&c, req).unwrap();
        assert_eq!(a.findings.len(), 1);
        assert_eq!(a.findings[0].category, Category::PersonalData);
        assert_eq!(a.findings[0].grade, Grade::Explicit);
        let clean = br#"{"version":1,"categories":["personal_data"],"text":"salut"}"#;
        assert_eq!(screen(&c, clean).unwrap(), v1::Answer::default());
    }

    /// A category no detector checks, or a file, makes T1 fail: never "nothing found".
    #[test]
    fn screen_fails_rather_than_says_nothing_found() {
        let c = Cascade::standard();
        let req = br#"{"version":1,"categories":["nudity","personal_data"],"text":"bonjour"}"#;
        assert!(screen(&c, req).unwrap_err().starts_with("not analysed"));
        let file = br#"{"version":1,"categories":["personal_data"],"text":"a.jpg",
                        "file":"/tmp/a.jpg","mime":"image/jpeg"}"#;
        assert!(screen(&c, file).is_err());
        assert!(screen(&c, b"{}").is_err());
        let none = br#"{"version":1,"categories":[],"text":"bonjour"}"#;
        assert_eq!(screen(&c, none).unwrap(), v1::Answer::default());
    }
}
