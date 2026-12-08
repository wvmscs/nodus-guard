// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! `nodus-guard`: the content screening service of B2.
//!
//! - `nodus-guard screen`: transport T1, the program a B2 node starts once per content
//!   (version 1 today). It answers only when every category asked for was checked;
//!   otherwise it fails, so the node keeps the content hidden ("not analysed"). Never
//!   "nothing found" by default. Checked today, in a text: personal data without a model;
//!   with `--model-url` and `--model`, the ten categories by a text model.
//! - `nodus-guard capabilities`: what the service can do (version 2).
//! - `nodus-guard schema <dir>`: writes the JSON schema of every message.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use guard_engine::llm::{LlmConfig, PolicyLlm, DEFAULT_POLICY, IMAGE_POLICY};
use guard_engine::{Cascade, Detector, PersonalRules};
use guard_wire::v2::{self, Capabilities, Function, Media, Model, ScreenRequest};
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
    #[command(flatten)]
    model: ModelArgs,
}

/// The text model, behind an OpenAI-compatible server (Ollama, llama-server…).
#[derive(clap::Args)]
struct ModelArgs {
    /// Base URL of the server's API, such as `http://127.0.0.1:11434/v1` (Ollama).
    #[arg(long, global = true, requires = "model")]
    model_url: Option<String>,
    /// The model's name on that server, such as `qwen2.5:7b`.
    #[arg(long, global = true, requires = "model_url")]
    model: Option<String>,
    /// A vision model on the same server, for images (such as `gemma4`). Without it,
    /// images are not checked and the node keeps them hidden.
    #[arg(long, global = true, requires = "model_url")]
    vision_model: Option<String>,
    /// The written policy for images (default: the one built in, `policy/image.txt`).
    #[arg(long, global = true, value_name = "FILE")]
    image_policy: Option<PathBuf>,
    /// Name of the environment variable that holds the server's access key, if any.
    #[arg(long, global = true, value_name = "VARIABLE")]
    api_key_env: Option<String>,
    /// Longest wait for the model, in seconds (keep it under the node's `timeout_s`).
    #[arg(long, global = true, default_value_t = 25)]
    model_timeout_s: u64,
    /// The written policy given to the model (default: the one built in, `policy/text.txt`
    /// of the repository). Changing the file needs no new build.
    #[arg(long, global = true, value_name = "FILE")]
    policy: Option<PathBuf>,
    /// Asks a reasoning model to answer without thinking first (faster).
    #[arg(long, global = true)]
    no_think: bool,
    /// Allows a server outside this machine: the content then leaves it.
    #[arg(long, global = true)]
    remote: bool,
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

/// The cascade the settings ask for, and whether content leaves the machine.
fn cascade(args: &ModelArgs) -> Result<(Cascade, Vec<Model>, bool)> {
    let mut detectors: Vec<Box<dyn Detector>> = vec![Box::new(PersonalRules)];
    let (Some(url), Some(model)) = (&args.model_url, &args.model) else {
        return Ok((Cascade::new(detectors), Vec::new(), false));
    };
    let remote = !is_local(url)?;
    if remote && !args.remote {
        anyhow::bail!(
            "the model server is not on this machine: add --remote to send it the content"
        );
    }
    let api_key = match &args.api_key_env {
        Some(var) => Some(std::env::var(var).with_context(|| format!("variable {var}"))?),
        None => None,
    };
    let read = |file: &Option<PathBuf>, default: &str| -> Result<String> {
        match file {
            Some(f) => std::fs::read_to_string(f).with_context(|| f.display().to_string()),
            None => Ok(default.into()),
        }
    };
    let config = |model: &String, media: Media, policy: String| LlmConfig {
        url: url.clone(),
        model: model.clone(),
        api_key: api_key.clone(),
        timeout: Duration::from_secs(args.model_timeout_s),
        think: !args.no_think,
        policy,
        media,
    };
    let mut models = vec![described(model, Media::Text)];
    detectors.push(Box::new(PolicyLlm::new(config(
        model,
        Media::Text,
        read(&args.policy, DEFAULT_POLICY)?,
    ))));
    if let Some(vision) = &args.vision_model {
        models.push(described(vision, Media::Image));
        detectors.push(Box::new(PolicyLlm::new(config(
            vision,
            Media::Image,
            read(&args.image_policy, IMAGE_POLICY)?,
        ))));
    }
    Ok((Cascade::new(detectors), models, remote))
}

fn described(name: &str, media: Media) -> Model {
    Model {
        name: name.into(),
        version: String::new(),
        media: vec![media],
    }
}

/// True when the URL names this machine.
fn is_local(url: &str) -> Result<bool> {
    let uri: guard_engine::Uri = url.parse().with_context(|| format!("URL {url}"))?;
    let host = uri.host().context("URL without a host")?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    Ok(host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()))
}

/// What this build can do. A category is listed when it is checked on a text; the
/// answer of each request still says what was not checked (a file, for now).
fn capabilities(cascade: &Cascade, models: Vec<Model>, remote: bool) -> Capabilities {
    let categories = cascade.categories(Media::Text);
    let screens = !categories.is_empty();
    let mut media = Vec::new();
    if screens {
        media.push(Media::Text);
        if !cascade.categories(Media::Image).is_empty() {
            media.push(Media::Image);
        }
    }
    Capabilities {
        version: v2::VERSION,
        service: SERVICE.into(),
        service_version: env!("CARGO_PKG_VERSION").into(),
        models,
        categories,
        max_bytes: if media.contains(&Media::Image) {
            guard_engine::MAX_FILE_BYTES
        } else {
            0
        },
        media,
        languages: Vec::new(),
        functions: if screens {
            vec![Function::Screen]
        } else {
            Vec::new()
        },
        remote,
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
    let cli = Cli::parse();
    match cli.command {
        Command::Screen => {
            let (cascade, _, _) = cascade(&cli.model)?;
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input)?;
            match screen(&cascade, &input) {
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
            let (cascade, model, remote) = cascade(&cli.model)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&capabilities(&cascade, model, remote))?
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
        let c = capabilities(&Cascade::standard(), Vec::new(), false);
        assert_eq!(c.service, "nodus-guard");
        assert_eq!(c.categories, [Category::PersonalData]);
        assert_eq!(c.media, [Media::Text]);
        assert!(!c.remote);
        let none = capabilities(&Cascade::new(Vec::new()), Vec::new(), false);
        assert!(none.categories.is_empty() && none.functions.is_empty());
    }

    fn args(url: &str, remote: bool) -> ModelArgs {
        ModelArgs {
            model_url: Some(url.into()),
            model: Some("m".into()),
            api_key_env: None,
            model_timeout_s: 1,
            no_think: false,
            policy: None,
            vision_model: Some("v".into()),
            image_policy: None,
            remote,
        }
    }

    #[test]
    fn a_model_checks_the_ten_categories() {
        let (c, model, remote) = cascade(&args("http://127.0.0.1:11434/v1", false)).unwrap();
        let caps = capabilities(&c, model, remote);
        assert_eq!(caps.categories, Category::ALL);
        assert_eq!(caps.models[0].name, "m");
        assert_eq!(caps.models[1].name, "v");
        assert_eq!(caps.media, [Media::Text, Media::Image]);
        assert_eq!(caps.max_bytes, guard_engine::MAX_FILE_BYTES);
        assert!(!caps.remote);
    }

    #[test]
    fn a_distant_server_needs_remote() {
        for local in [
            "http://localhost:8080/v1",
            "http://[::1]:1/v1",
            "http://127.0.0.2/",
        ] {
            assert!(is_local(local).unwrap(), "{local}");
        }
        let far = "https://api.example.org/v1";
        assert!(cascade(&args(far, false)).is_err());
        let (c, model, remote) = cascade(&args(far, true)).unwrap();
        assert!(capabilities(&c, model, remote).remote);
        assert!(is_local("not a url").is_err());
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
