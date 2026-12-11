// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! `nodus-guard`: the content screening service of B2.
//!
//! - `nodus-guard screen`: transport T1, the program a B2 node starts once per content
//!   (version 1 today). It answers only when every category asked for was checked;
//!   otherwise it fails, so the node keeps the content hidden ("not analysed"). Never
//!   "nothing found" by default. Checked today, in a text: personal data without a model;
//!   with `--model-url` and `--model`, the ten categories by a text model.
//! - `nodus-guard language`, `translate`, `correct`: language, translation and
//!   correction of a text (version 2 messages, one per program, like T1), by the text
//!   model.
//! - `nodus-guard serve --listen <point>`: transport T2, a service over HTTP and JSON
//!   (version 2), with the models kept loaded ([`serve`]).
//! - `nodus-guard agent`: transport T3, the analysis node: requests and answers in private
//!   B2 messages, through `b2 mcp --allow-send` ([`agent`]).
//! - `nodus-guard capabilities`: what the service can do (version 2).
//! - `nodus-guard schema <dir>`: writes the JSON schema of every message.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use guard_engine::framing::Framing;
use guard_engine::llm::{request_fields, LlmConfig, PolicyLlm, DEFAULT_POLICY, IMAGE_POLICY};
use guard_engine::text::{Prompts, TextTools};
use guard_engine::{Cascade, Detector, PersonalRules};
use guard_wire::v2::{self, Capabilities, Function, Media, Model, ScreenRequest};
use guard_wire::{schemas, v1};

mod agent;
mod mcp;
mod serve;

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
    /// The image types given to the vision model, such as `image/jpeg,image/png`. A file of
    /// another type is not sent: its categories stay unchecked. Default: every image.
    #[arg(long, global = true, value_name = "TYPES", value_delimiter = ',')]
    image_types: Vec<String>,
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
    /// Asks a reasoning model to answer without thinking first (faster). The request
    /// then carries the fields of `--no-think-fields`.
    #[arg(long, global = true)]
    no_think: bool,
    /// Fields added to every request to the model server, as a JSON object. The default
    /// asks for a fixed answer and a JSON object. Remove a field the server refuses: the
    /// server's documentation says which fields it takes.
    #[arg(long, global = true, value_name = "JSON", default_value = guard_engine::llm::DEFAULT_REQUEST_FIELDS)]
    request_fields: String,
    /// Fields added with `--no-think`, as a JSON object. The default holds the switch of
    /// Ollama (`think`), of OpenAI (`reasoning_effort`) and of llama-server and vLLM
    /// (`chat_template_kwargs`). Keep only your server's switch when it refuses the
    /// others.
    #[arg(long, global = true, value_name = "JSON", default_value = guard_engine::llm::DEFAULT_NO_THINK_FIELDS)]
    no_think_fields: String,
    /// The texts around each content given to the model (default: the ones built in,
    /// `policy/framing.txt`). Changing the file needs no new build.
    #[arg(long, global = true, value_name = "FILE")]
    framing: Option<PathBuf>,
    /// Longest text taken by `language`, `translate` and `correct`, in characters. A
    /// longer text is refused. Set it from what the model handles well.
    #[arg(long, global = true, default_value_t = guard_engine::text::MAX_TEXT_CHARS)]
    max_text_chars: usize,
    /// Allows a server outside this machine: the content then leaves it.
    #[arg(long, global = true)]
    remote: bool,
    /// The prompt of `language` (default: the one built in, `policy/language.txt`).
    #[arg(long, global = true, value_name = "FILE")]
    language_prompt: Option<PathBuf>,
    /// The prompt of `translate` (default: `policy/translate.txt`).
    #[arg(long, global = true, value_name = "FILE")]
    translate_prompt: Option<PathBuf>,
    /// The prompt of `correct` (default: `policy/correct.txt`).
    #[arg(long, global = true, value_name = "FILE")]
    correct_prompt: Option<PathBuf>,
    /// The languages listed in the capabilities, as ISO 639-1 codes separated by commas
    /// (`fr,en`): list only those you tried with your model. None by default: the
    /// service does not know which languages a model reads well. The functions take
    /// other languages too, less surely.
    #[arg(long, global = true, value_delimiter = ',')]
    languages: Vec<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Transport T1: one request (version 1) on standard input, one answer on output.
    Screen,
    /// The language of a text: a request (version 2) on standard input, the answer on
    /// output.
    Language,
    /// A text translated into another language (version 2).
    Translate,
    /// A text with its mistakes corrected, and the passages the model is not sure of
    /// (version 2).
    Correct,
    /// Transport T2: serves the version 2 messages over HTTP until stopped.
    Serve {
        /// The listening point: `unix:/path`, or an address and port (`[::]:8090`,
        /// `localhost:8090`; IPv6 first).
        #[arg(long)]
        listen: String,
        /// Allows a listening point reachable from other machines without an access key
        /// (`B2_AI_KEY`). Without it, the service refuses to start.
        #[arg(long)]
        no_key: bool,
        /// Requests worked on at once; the others wait their turn in the queue.
        #[arg(long, default_value_t = 2)]
        max_parallel: usize,
        /// Requests that wait their turn, first come first served; beyond, 503 (busy).
        /// 0: 503 at once.
        #[arg(long, default_value_t = 8)]
        queue: usize,
        /// Longest wait of a request in the queue, in seconds; then 503 (busy), also when
        /// the turn is expected later. Keep it under the wait of the B2 nodes (their
        /// `timeout_s`) minus the duration of one request: a node that waits 30 s, with
        /// requests of about 8 s: 20.
        #[arg(long, default_value_t = 20)]
        queue_wait_s: u64,
    },
    /// Transport T3: the analysis node of B2, through `b2 mcp --allow-send`, until stopped.
    Agent {
        /// The fingerprint of a B2 node allowed to ask (repeat for each node).
        #[arg(long = "client", value_name = "FINGERPRINT")]
        clients: Vec<String>,
        /// Serves any B2 node that writes to this one (a shared service).
        #[arg(long, conflicts_with = "clients")]
        any_client: bool,
        /// The `b2` program.
        #[arg(long, default_value = "b2")]
        b2: String,
        /// The data folder of the B2 node (default: the one of `b2`).
        #[arg(long, value_name = "DIR")]
        b2_dir: Option<PathBuf>,
        /// Requests worked on at once; the others wait their turn in the queue.
        #[arg(long, default_value_t = 2)]
        max_parallel: usize,
        /// Requests that wait their turn, one per B2 node at most, first come first
        /// served; beyond, `busy`. 0: `busy` at once.
        #[arg(long, default_value_t = 8)]
        queue: usize,
        /// Longest wait of a request in the queue, in seconds; then `busy`, also when the
        /// turn is expected later. Keep it under the wait of the B2 nodes (their
        /// `timeout_s`) minus the duration of one request.
        #[arg(long, default_value_t = 20)]
        queue_wait_s: u64,
        /// Keeps the requests, answers and received files in the B2 node (trials only).
        #[arg(long)]
        keep_messages: bool,
    },
    /// Prints the capabilities (version 2) in JSON.
    Capabilities,
    /// Writes the JSON schema of every message into a directory.
    Schema {
        /// The directory (`v1/` and `v2/` are made in it).
        dir: PathBuf,
    },
}

/// A prompt or policy file of the operator, or the one built in.
fn read(file: &Option<PathBuf>, default: &str) -> Result<String> {
    match file {
        Some(f) => std::fs::read_to_string(f).with_context(|| f.display().to_string()),
        None => Ok(default.into()),
    }
}

/// The framing file of the operator, or the one built in.
fn framing(args: &ModelArgs) -> Result<Framing> {
    let text = read(&args.framing, guard_engine::framing::DEFAULT_FRAMING)?;
    Framing::parse(&text).map_err(|e| anyhow::anyhow!("--framing: {e}"))
}

/// The request fields of the settings.
fn fields(args: &ModelArgs) -> Result<(serde_json::Value, serde_json::Value)> {
    let every = request_fields(&args.request_fields)
        .map_err(|e| anyhow::anyhow!("--request-fields: {e}"))?;
    let no_think = request_fields(&args.no_think_fields)
        .map_err(|e| anyhow::anyhow!("--no-think-fields: {e}"))?;
    Ok((every, no_think))
}

/// How to reach the model server, when one is set; and whether it is on another machine.
fn server(args: &ModelArgs) -> Result<Option<(String, Option<String>, bool)>> {
    let Some(url) = &args.model_url else {
        return Ok(None);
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
    Ok(Some((url.clone(), api_key, remote)))
}

/// Language, translation and correction, with the text model.
fn text_tools(args: &ModelArgs) -> Result<TextTools> {
    let (Some((url, api_key, _)), Some(model)) = (server(args)?, &args.model) else {
        anyhow::bail!("these functions need a text model: --model-url and --model");
    };
    let (request_fields, no_think_fields) = fields(args)?;
    let llm = PolicyLlm::new(LlmConfig {
        url,
        model: model.clone(),
        api_key,
        timeout: Duration::from_secs(args.model_timeout_s),
        think: !args.no_think,
        request_fields,
        no_think_fields,
        framing: framing(args)?,
        policy: String::new(),
        media: Media::Text,
    });
    let d = Prompts::default();
    let prompts = Prompts {
        language: read(&args.language_prompt, &d.language)?,
        translate: read(&args.translate_prompt, &d.translate)?,
        correct: read(&args.correct_prompt, &d.correct)?,
    };
    Ok(TextTools::new(llm, prompts).with_max_text_chars(args.max_text_chars))
}

/// The cascade the settings ask for, and whether content leaves the machine.
fn cascade(args: &ModelArgs) -> Result<(Cascade, Vec<Model>, bool)> {
    let mut detectors: Vec<Box<dyn Detector>> = vec![Box::new(PersonalRules)];
    let (Some((url, api_key, remote)), Some(model)) = (server(args)?, &args.model) else {
        return Ok((Cascade::new(detectors), Vec::new(), false));
    };
    let (request_fields, no_think_fields) = fields(args)?;
    let framing = framing(args)?;
    let config = |model: &String, media: Media, policy: String| LlmConfig {
        url: url.clone(),
        model: model.clone(),
        api_key: api_key.clone(),
        timeout: Duration::from_secs(args.model_timeout_s),
        think: !args.no_think,
        request_fields: request_fields.clone(),
        no_think_fields: no_think_fields.clone(),
        framing: framing.clone(),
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
        detectors.push(Box::new(
            PolicyLlm::new(config(
                vision,
                Media::Image,
                read(&args.image_policy, IMAGE_POLICY)?,
            ))
            .only_types(args.image_types.clone()),
        ));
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
fn capabilities(
    cascade: &Cascade,
    models: Vec<Model>,
    remote: bool,
    languages: &[String],
) -> Capabilities {
    // The text model does language, translation and correction too.
    let text_model = models.iter().any(|m| m.media.contains(&Media::Text));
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
        languages: if text_model {
            languages.to_vec()
        } else {
            Vec::new()
        },
        functions: [
            (screens, Function::Screen),
            (text_model, Function::Language),
            (text_model, Function::Translate),
            (text_model, Function::Correct),
        ]
        .into_iter()
        .filter_map(|(on, f)| on.then_some(f))
        .collect(),
        remote,
        // Only T2 reads a request in parts: `serve` sets it.
        multipart: false,
    }
}

/// Transport T1. The content is read, never written anywhere (specification §6.1).
fn screen(cascade: &Cascade, input: &[u8]) -> Result<v1::Answer, String> {
    let request = v1::Request::parse(input)?;
    let answer = cascade.screen(&ScreenRequest::from_v1("t1", &request));
    // Version 1 cannot say "not checked": failing keeps the content hidden.
    answer.to_v1().map_err(|e| format!("not analysed: {e:?}"))
}

/// A version 2 request of language, translation or correction. The text is read, never
/// written anywhere.
fn text_function<R, A>(input: &[u8], f: impl FnOnce(&R) -> Result<A, String>) -> Result<A, String>
where
    R: serde::de::DeserializeOwned + Versioned,
{
    // Only the kind and the place of the error: serde_json's message may quote the text.
    let request: R = serde_json::from_slice(input).map_err(|e| {
        format!(
            "request: {:?} error at line {} column {}",
            e.classify(),
            e.line(),
            e.column()
        )
    })?;
    if request.version() != v2::VERSION {
        return Err("version".into());
    }
    f(&request)
}

/// The version field of a request.
trait Versioned {
    fn version(&self) -> u32;
}

impl Versioned for v2::LanguageRequest {
    fn version(&self) -> u32 {
        self.version
    }
}

impl Versioned for v2::TranslateRequest {
    fn version(&self) -> u32 {
        self.version
    }
}

impl Versioned for v2::CorrectRequest {
    fn version(&self) -> u32 {
        self.version
    }
}

/// Writes an answer, or the reason of a failure (exit code 2).
fn answer<A: serde::Serialize>(a: Result<A, String>) -> Result<ExitCode> {
    match a {
        Ok(a) => {
            let mut out = std::io::stdout().lock();
            serde_json::to_writer(&mut out, &a)?;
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

fn stdin() -> Result<Vec<u8>> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    Ok(input)
}

/// The largest request of language, translation or correction, in bytes: `max_chars`
/// characters even written as JSON escapes (`\uXXXX`, 6 bytes each), with 64 KiB for the
/// rest of the request; 256 KiB at least.
fn max_text_request(max_chars: usize) -> u64 {
    (max_chars as u64 * 6 + 64 * 1024).max(256 * 1024)
}

/// A request of language, translation or correction; a larger one is refused unread.
fn text_stdin(max_chars: usize) -> Result<Vec<u8>> {
    let max = max_text_request(max_chars);
    let mut input = Vec::new();
    std::io::stdin().take(max + 1).read_to_end(&mut input)?;
    if input.len() as u64 > max {
        anyhow::bail!("request: more than {max} bytes");
    }
    Ok(input)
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
            answer(screen(&cascade, &stdin()?))
        }
        Command::Language => {
            let t = text_tools(&cli.model)?;
            answer(text_function(&text_stdin(cli.model.max_text_chars)?, |r| {
                t.language(r)
            }))
        }
        Command::Translate => {
            let t = text_tools(&cli.model)?;
            answer(text_function(&text_stdin(cli.model.max_text_chars)?, |r| {
                t.translate(r)
            }))
        }
        Command::Correct => {
            let t = text_tools(&cli.model)?;
            answer(text_function(&text_stdin(cli.model.max_text_chars)?, |r| {
                t.correct(r)
            }))
        }
        Command::Serve {
            listen,
            no_key,
            max_parallel,
            queue,
            queue_wait_s,
        } => {
            let (cascade, models, remote) = cascade(&cli.model)?;
            let mut caps = capabilities(&cascade, models, remote, &cli.model.languages);
            // T2 reads a file sent as bytes (`multipart/form-data`).
            caps.multipart = true;
            let tools = match cli.model.model_url {
                Some(_) => Some(text_tools(&cli.model)?),
                None => None,
            };
            let key = std::env::var(serve::KEY_ENV).ok().filter(|k| !k.is_empty());
            let listener = serve::Listener::bind(&listen)?;
            let local = listener.local();
            if !local && key.is_none() && !no_key {
                anyhow::bail!(
                    "{} is reachable from other machines: set {} (or add --no-key)",
                    listener.describe(),
                    serve::KEY_ENV
                );
            }
            // A client of another machine gives no path of this one.
            let cascade = if local {
                cascade
            } else {
                cascade.without_paths()
            };
            eprintln!(
                "nodus-guard: T2 on {} ({}key)",
                listener.describe(),
                if key.is_some() { "" } else { "no " }
            );
            let service = serve::Service::new(cascade, caps, tools, key, max_parallel)
                .with_queue(queue, std::time::Duration::from_secs(queue_wait_s));
            listener.serve(std::sync::Arc::new(service))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Agent {
            clients,
            any_client,
            b2,
            b2_dir,
            max_parallel,
            queue,
            queue_wait_s,
            keep_messages,
        } => {
            let clients = if any_client {
                agent::Clients::Any
            } else if clients.is_empty() {
                anyhow::bail!(
                    "say which B2 nodes may ask: --client <fingerprint> (or --any-client)"
                );
            } else {
                agent::Clients::Listed(clients)
            };
            let (cascade, models, remote) = cascade(&cli.model)?;
            let caps = capabilities(&cascade, models, remote, &cli.model.languages);
            let tools = match cli.model.model_url {
                Some(_) => Some(text_tools(&cli.model)?),
                None => None,
            };
            // The clients are on other machines: no path of this one.
            let service =
                serve::Service::new(cascade.without_paths(), caps, tools, None, max_parallel)
                    .with_queue(queue, std::time::Duration::from_secs(queue_wait_s));
            let mut args = vec!["mcp".to_string(), "--allow-send".to_string()];
            if let Some(dir) = b2_dir {
                args.push("-d".into());
                args.push(dir.display().to_string());
            }
            let mcp = mcp::Mcp::start(&b2, &args).map_err(anyhow::Error::msg)?;
            eprintln!("nodus-guard: T3 analysis node started");
            let agent = agent::Agent::new(
                std::sync::Arc::new(mcp),
                std::sync::Arc::new(service),
                clients,
                keep_messages,
            );
            std::sync::Arc::new(agent)
                .run()
                .map_err(anyhow::Error::msg)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Capabilities => {
            let (cascade, model, remote) = cascade(&cli.model)?;
            let caps = capabilities(&cascade, model, remote, &cli.model.languages);
            println!("{}", serde_json::to_string_pretty(&caps)?);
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
        let c = capabilities(&Cascade::standard(), Vec::new(), false, &[]);
        assert_eq!(c.service, "nodus-guard");
        assert_eq!(c.categories, [Category::PersonalData]);
        assert_eq!(c.media, [Media::Text]);
        assert!(!c.remote);
        let none = capabilities(&Cascade::new(Vec::new()), Vec::new(), false, &[]);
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
            image_types: Vec::new(),
            remote,
            language_prompt: None,
            translate_prompt: None,
            correct_prompt: None,
            languages: vec!["fr".into()],
            request_fields: guard_engine::llm::DEFAULT_REQUEST_FIELDS.into(),
            no_think_fields: guard_engine::llm::DEFAULT_NO_THINK_FIELDS.into(),
            framing: None,
            max_text_chars: 8000,
        }
    }

    #[test]
    fn the_operator_sets_the_request_fields() {
        let mut a = args("http://127.0.0.1:11434/v1", false);
        a.request_fields = r#"{"temperature": 0.2}"#.into();
        let (every, _) = fields(&a).unwrap();
        assert_eq!(every, serde_json::json!({"temperature": 0.2}));
        a.request_fields = "[1]".into();
        assert!(fields(&a).is_err());
        a.request_fields = "{".into();
        assert!(fields(&a).is_err());
        a.request_fields = r#"{"model": "other"}"#.into();
        assert!(fields(&a).is_err(), "the model is the service's");
    }

    #[test]
    fn a_text_request_may_hold_the_longest_text_set() {
        assert_eq!(max_text_request(8000), 256 * 1024);
        assert!(max_text_request(100_000) >= 100_000 * 6);
    }

    #[test]
    fn no_language_is_announced_unless_the_operator_lists_it() {
        let cli = Cli::try_parse_from(["nodus-guard", "capabilities"]).unwrap();
        assert!(cli.model.languages.is_empty());
    }

    #[test]
    fn a_model_checks_the_ten_categories() {
        let (c, model, remote) = cascade(&args("http://127.0.0.1:11434/v1", false)).unwrap();
        let caps = capabilities(&c, model, remote, &["fr".into()]);
        assert_eq!(caps.categories, Category::ALL);
        assert_eq!(caps.languages, ["fr"]);
        assert_eq!(
            caps.functions,
            [
                Function::Screen,
                Function::Language,
                Function::Translate,
                Function::Correct
            ]
        );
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
        assert!(capabilities(&c, model, remote, &[]).remote);
        assert!(is_local("not a url").is_err());
    }

    #[test]
    fn text_functions_need_a_model_and_version_2() {
        let mut a = args("http://127.0.0.1:1/v1", false);
        assert!(text_tools(&a).is_ok());
        a.model_url = None;
        assert!(text_tools(&a).is_err());
        let t = text_tools(&args("http://127.0.0.1:1/v1", false)).unwrap();
        let v1 = br#"{"version":1,"id":"a","text":"bonjour"}"#;
        assert_eq!(text_function(v1, |r| t.language(r)).unwrap_err(), "version");
        let bad = br#"{"version":2,"id":"a","text":"secret","to":5}"#;
        let e = text_function(bad, |r| t.translate(r)).unwrap_err();
        assert!(e.starts_with("request:") && !e.contains("secret"), "{e}");
        // Same language: no call to the (absent) server.
        let same = br#"{"version":2,"id":"a","text":"salut","from":"fr","to":"fr"}"#;
        assert_eq!(
            text_function(same, |r| t.translate(r)).unwrap().text,
            "salut"
        );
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
