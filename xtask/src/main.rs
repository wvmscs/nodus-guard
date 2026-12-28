// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask`: qualification of nodus-guard.
//!
//! - `doctor`: missing tools and how to install them.
//! - `qualif test`: T0, the checks that the workflow `Qualification` runs on the lab runner.
//! - `qualif build`: release builds of `nodus-guard` for the five targets, cross-compiled on
//!   the lab runner with `cargo zigbuild` (Linux and Windows), into `dist/`; macOS only on a Mac.
//! - `tools`: every durable tool has a complete tool sheet (`docs/tools/`); T0 checks it.
//!
//! The project uses no GitHub-hosted runner: every workflow runs on the self-hosted
//! runner, and a test enforces it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use sha2::{Digest, Sha256};

mod tools;

#[derive(Parser)]
#[command(name = "cargo xtask")]
struct Cli {
    #[command(subcommand)]
    command: Top,
}

#[derive(Subcommand)]
enum Top {
    /// Lists missing tools and how to install them.
    Doctor,
    /// Qualification.
    Qualif {
        #[command(subcommand)]
        command: Qualif,
    },
    /// Checks that every durable tool has a complete sheet (criteria: docs/tools/criteria.toml).
    Tools,
}

#[derive(Subcommand)]
enum Qualif {
    /// T0: licences, format, clippy, tests (the CI checks).
    Test,
    /// Release builds of `nodus-guard` into `dist/<target>/`, with `dist/SHA256SUMS`.
    Build {
        /// `linux`, `windows`, `macos`, `all`, or target triples, comma-separated.
        #[arg(long, value_delimiter = ',', default_value = "linux,windows")]
        targets: Vec<String>,
    },
}

/// How a target is built from Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Builder {
    /// `cargo zigbuild`: zig as the C compiler and linker (Linux, Windows).
    Zig,
    /// `cargo build` on a Mac: macOS binaries are built and signed on the owner's Mac.
    Mac,
}

/// The five targets of the project (macOS: Apple Silicon only, decision of 2026-12-01).
const TARGETS: &[(&str, Builder)] = &[
    ("x86_64-unknown-linux-gnu", Builder::Zig),
    ("aarch64-unknown-linux-gnu", Builder::Zig),
    ("x86_64-pc-windows-gnu", Builder::Zig),
    ("aarch64-pc-windows-gnullvm", Builder::Zig),
    ("aarch64-apple-darwin", Builder::Mac),
];

/// Oldest glibc the Linux builds run on (Debian 11, Ubuntu 20.04, Raspberry Pi OS 11).
const GLIBC: &str = "2.31";

/// One T0 step: a program and its arguments, run at the repository root.
pub struct Step {
    pub name: &'static str,
    pub prog: &'static str,
    pub args: &'static [&'static str],
}

/// T0: licences, format, lints, tests.
pub const T0: &[Step] = &[
    Step {
        name: "reuse",
        prog: "reuse",
        args: &["lint"],
    },
    Step {
        name: "fmt",
        prog: "cargo",
        args: &["fmt", "--all", "--", "--check"],
    },
    Step {
        name: "clippy",
        prog: "cargo",
        args: &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    },
    Step {
        name: "test",
        prog: "cargo",
        args: &["test", "--workspace"],
    },
];

/// Tools T0 needs, with how to install each.
const TOOLS: &[(&str, &[&str], &str)] = &[
    ("cargo", &["--version"], "https://rustup.rs"),
    ("rustfmt", &["--version"], "rustup component add rustfmt"),
    (
        "cargo-clippy",
        &["--version"],
        "rustup component add clippy",
    ),
    (
        "reuse",
        &["--version"],
        "pipx install reuse (Debian: sudo apt install reuse)",
    ),
];

/// Tools `qualif build` needs.
const BUILD_TOOLS: &[(&str, &[&str], &str)] = &[
    ("rustup", &["--version"], "https://rustup.rs"),
    (
        "zig",
        &["version"],
        "pipx install ziglang, then ln -s ~/.local/share/pipx/venvs/ziglang/lib/python3*/site-packages/ziglang/zig ~/.local/bin/zig (or a tarball from https://ziglang.org/download)",
    ),
    (
        "cargo-zigbuild",
        &["--version"],
        "cargo install --locked cargo-zigbuild",
    ),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the repository")
        .to_owned()
}

/// Checks each tool; returns how many are missing.
fn check_tools(tools: &[(&str, &[&str], &str)]) -> usize {
    let mut missing = 0;
    for (prog, args, how) in tools {
        let runs = |prog: &str, args: &[&str]| {
            Command::new(prog)
                .args(args)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        // cargo-zigbuild also finds zig installed as the Python package `ziglang`.
        let ok =
            runs(prog, args) || (*prog == "zig" && runs("python3", &["-m", "ziglang", "version"]));
        if ok {
            println!("ok       {prog}");
        } else {
            missing += 1;
            println!("missing  {prog}: {how}");
        }
    }
    missing
}

fn doctor() -> Result<()> {
    println!("T0 (qualif test):");
    let missing = check_tools(TOOLS);
    println!("Builds (qualif build):");
    let build_missing = check_tools(BUILD_TOOLS);
    if build_missing > 0 {
        println!("({build_missing} tool(s) missing for builds only)");
    }
    if missing > 0 {
        bail!("{missing} tool(s) missing");
    }
    Ok(())
}

/// The targets named by `linux`, `windows`, `macos`, `all` or triples.
fn select(names: &[String]) -> Result<Vec<(&'static str, Builder)>> {
    let mut out: Vec<(&'static str, Builder)> = Vec::new();
    for name in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        let matched: Vec<_> = TARGETS
            .iter()
            .filter(|(t, _)| match name {
                // On a Mac, all five; elsewhere, what can be built there.
                "all" => cfg!(target_os = "macos") || !t.contains("apple"),
                "linux" => t.contains("linux"),
                "windows" => t.contains("windows"),
                "macos" => t.contains("apple"),
                triple => *t == triple,
            })
            .collect();
        if matched.is_empty() {
            let known: Vec<&str> = TARGETS.iter().map(|(t, _)| *t).collect();
            bail!(
                "unknown target `{name}` (linux, windows, macos, all, or {})",
                known.join(", ")
            );
        }
        for t in matched {
            if !out.contains(t) {
                out.push(*t);
            }
        }
    }
    if out.is_empty() {
        bail!("no target given");
    }
    Ok(out)
}

/// The cargo command that builds `nodus-guard` for `target`.
fn build_args(target: &str, builder: Builder) -> Vec<String> {
    let (sub, target) = match builder {
        // zigbuild reads the glibc version from the target name.
        Builder::Zig if target.contains("linux-gnu") => ("zigbuild", format!("{target}.{GLIBC}")),
        Builder::Zig => ("zigbuild", target.to_owned()),
        Builder::Mac => ("build", target.to_owned()),
    };
    let mut args = vec![sub.to_owned()];
    args.extend(
        ["--release", "--locked", "-p", "nodus-guard", "--target"]
            .map(String::from)
            .into_iter()
            .chain([target]),
    );
    args
}

fn sha256(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn qualif_build(names: &[String]) -> Result<()> {
    let targets = select(names)?;
    if !cfg!(target_os = "macos") && targets.iter().any(|(_, b)| *b == Builder::Mac) {
        bail!("macOS binaries are built on the owner's Mac only, where they are signed");
    }
    // The tools' versions, for whoever reads the log of a failed build.
    for (prog, args) in [
        ("rustc", &["--version"][..]),
        ("zig", &["version"][..]),
        ("cargo-zigbuild", &["--version"][..]),
    ] {
        let version = Command::new(prog)
            .args(args)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_else(|| "not found".into());
        println!("{prog}: {version}");
    }
    let root = root();
    let dist = root.join("dist");
    let mut sums = Vec::new();
    let mut failed = Vec::new();
    for (target, builder) in targets {
        let start = Instant::now();
        let args = build_args(target, builder);
        println!("== {target} : cargo {}", args.join(" "));
        let added = Command::new("rustup")
            .args(["target", "add", target])
            .status()
            .is_ok_and(|s| s.success());
        let mut cargo = Command::new("cargo");
        cargo.args(&args).current_dir(&root);
        if target == "aarch64-pc-windows-gnullvm" {
            // Since Rust 1.100 its std leaves the unwinder to the linker, and zig only
            // links libunwind when asked.
            cargo.env(
                "CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_RUSTFLAGS",
                "-C link-arg=-lunwind",
            );
        }
        let built = added && cargo.status().is_ok_and(|s| s.success());
        let exe = if target.contains("windows") {
            "nodus-guard.exe"
        } else {
            "nodus-guard"
        };
        let from = root.join("target").join(target).join("release").join(exe);
        let to = dist.join(target).join(exe);
        let copied = built
            && std::fs::create_dir_all(to.parent().expect("a file in a directory")).is_ok()
            && std::fs::copy(&from, &to).is_ok();
        let secs = start.elapsed().as_secs_f32();
        if copied {
            let size = std::fs::metadata(&to)?.len() as f64 / 1_048_576.0;
            println!("== {target} : ok, {size:.1} MiB ({secs:.0} s)");
            sums.push(format!("{}  {target}/{exe}", sha256(&to)?));
        } else {
            println!("== {target} : FAILED ({secs:.0} s)");
            failed.push(target);
        }
    }
    if !sums.is_empty() {
        // Lines of targets built earlier stay; those built now are replaced.
        let file = dist.join("SHA256SUMS");
        let earlier = std::fs::read_to_string(&file).unwrap_or_default();
        let mut by_path = std::collections::BTreeMap::new();
        for line in earlier.lines().map(String::from).chain(sums) {
            if let Some((_, path)) = line.split_once("  ") {
                by_path.insert(path.to_owned(), line.clone());
            }
        }
        let lines: Vec<String> = by_path.into_values().collect();
        std::fs::write(&file, lines.join("\n") + "\n")
            .with_context(|| format!("{}", file.display()))?;
        println!("{}", file.display());
    }
    if !failed.is_empty() {
        bail!("builds failed: {}", failed.join(", "));
    }
    println!("builds done");
    Ok(())
}

fn qualif_test() -> Result<()> {
    let root = root();
    let mut failed = Vec::new();
    for step in T0 {
        let start = Instant::now();
        println!("== {} : {} {}", step.name, step.prog, step.args.join(" "));
        let ok = Command::new(step.prog)
            .args(step.args)
            .current_dir(&root)
            .status()
            .is_ok_and(|s| s.success());
        let secs = start.elapsed().as_secs_f32();
        println!(
            "== {} : {} ({secs:.1} s)",
            step.name,
            if ok { "ok" } else { "FAILED" }
        );
        if !ok {
            failed.push(step.name);
        }
    }
    if !failed.is_empty() {
        bail!("T0 failed: {}", failed.join(", "));
    }
    println!("T0 green");
    Ok(())
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Top::Doctor => doctor(),
        Top::Tools => tools::run(&root()),
        Top::Qualif {
            command: Qualif::Test,
        } => qualif_test(),
        Top::Qualif {
            command: Qualif::Build { targets },
        } => qualif_build(&targets),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_selected_by_family_or_triple() {
        let names = |s: &str| s.split(',').map(String::from).collect::<Vec<_>>();
        let all = select(&names("all")).unwrap().len();
        assert_eq!(all, if cfg!(target_os = "macos") { 5 } else { 4 });
        let lw = select(&names("linux,windows,x86_64-unknown-linux-gnu")).unwrap();
        assert_eq!(lw.len(), 4);
        assert!(lw.iter().all(|(t, _)| !t.contains("apple")));
        assert_eq!(
            select(&names("aarch64-apple-darwin")).unwrap(),
            [("aarch64-apple-darwin", Builder::Mac)]
        );
        assert!(select(&names("solaris")).is_err());
        assert!(select(&names("")).is_err());
    }

    #[test]
    fn build_commands() {
        assert_eq!(
            build_args("aarch64-unknown-linux-gnu", Builder::Zig).join(" "),
            "zigbuild --release --locked -p nodus-guard --target aarch64-unknown-linux-gnu.2.31"
        );
        assert_eq!(
            build_args("aarch64-pc-windows-gnullvm", Builder::Zig).join(" "),
            "zigbuild --release --locked -p nodus-guard --target aarch64-pc-windows-gnullvm"
        );
        assert!(build_args("aarch64-apple-darwin", Builder::Mac)
            .join(" ")
            .starts_with("build "));
    }

    /// Every workflow runs on the self-hosted runner of this repository, never on a
    /// GitHub-hosted one, and `Qualification` runs exactly T0. The runner is chosen by its
    /// label, never by the name of a machine: the repository is public.
    #[test]
    fn workflows_use_the_self_hosted_runner_only() {
        let dir = root().join(".github/workflows");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text
                .lines()
                .filter(|l| l.trim_start().starts_with("runs-on:"))
            {
                assert!(
                    line.trim() == "runs-on: [self-hosted, nodus-guard]",
                    "{}: `{}` is not the self-hosted runner of nodus-guard",
                    path.display(),
                    line.trim()
                );
            }
        }
        let qualif = std::fs::read_to_string(dir.join("qualif.yml")).unwrap();
        assert!(qualif.contains("\n          cargo xtask qualif test\n"));
    }

    /// Workflows that only read on the lab machine: they take no lab lock.
    const READ_ONLY_WORKFLOWS: [&str; 1] = ["bitchat-sample.yml"];

    /// Every job of a heavy workflow takes the lab lock (`.github/actions/lab-lock`), and
    /// holds it for the job's own time limit: `minutes` equals `timeout-minutes`.
    #[test]
    fn heavy_jobs_take_the_lab_lock() {
        let dir = root().join(".github/workflows");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            let jobs = lines.iter().filter(|l| l.starts_with("runs-on:")).count();
            let locks = lines
                .iter()
                .filter(|l| **l == "- uses: ./.github/actions/lab-lock")
                .count();
            if READ_ONLY_WORKFLOWS.contains(&name.as_str()) {
                assert_eq!(locks, 0, "{name}: a read-only workflow takes no lab lock");
                continue;
            }
            assert_eq!(locks, jobs, "{name}: every job must take the lab lock");
            let mut timeout = None;
            for l in &lines {
                if let Some(v) = l.strip_prefix("timeout-minutes:") {
                    timeout = Some(v.trim().to_string());
                }
                if let Some(v) = l.strip_prefix("minutes:") {
                    assert_eq!(
                        Some(v.trim().trim_matches('"').to_string()),
                        timeout,
                        "{name}: the lab lock's minutes must equal the job's timeout-minutes"
                    );
                }
            }
        }
    }

    /// Every workflow is started by hand only (`workflow_dispatch`), never by a pull
    /// request, a push or a schedule: the repository is public and the self-hosted runner
    /// executes the code it checks.
    #[test]
    fn workflows_start_by_hand_only() {
        let dir = root().join(".github/workflows");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let triggers: Vec<&str> = text
                .lines()
                .skip_while(|l| *l != "on:")
                .skip(1)
                .take_while(|l| l.is_empty() || l.starts_with(' '))
                .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
                .map(str::trim)
                .collect();
            assert_eq!(
                triggers,
                ["workflow_dispatch:"],
                "{}: started by something other than a manual run",
                path.display()
            );
        }
    }
}
