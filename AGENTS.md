<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Guidelines for agents (and contributors)

This file says how to work in this repository. It applies to every AI agent (Claude Code,
Codex, Copilot…) as well as to humans. `CLAUDE.md` points to it.
French version: [`AGENTS.fr.md`](AGENTS.fr.md).

## The project

nodus-guard: the content screening service of B2 (NodusRetis) for the protection of
minors. It reads a content and states findings (category, grade, score); it never decides.
Specification: the B2 package of 2026-11-30 (`cahier-des-charges-ia.md` v1,
`etude-classification.md` v3, `conception.md` v4; nodus-retis PR 193, crate `b2-guard`).
Sibling of [`wvmscs/ouroboros-rs`](https://github.com/wvmscs/ouroboros-rs), whose crates it
reuses. **Public repository.**

- Architecture and plan: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
- Decisions: [`docs/decisions/`](docs/decisions).
- Each crate has its own `README.md` (features, who uses it).

## Commands

```sh
cargo xtask doctor            # missing tools and how to install them
cargo xtask qualif test       # T0: exactly the CI checks
cargo xtask qualif build      # release builds into dist/ (linux,windows by default; lab runner)
cargo xtask tools             # every durable tool has a complete sheet (docs/tools/)
cargo test -p <crate>         # during development
```

T0 runs `reuse lint`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
-- -D warnings` and `cargo test --workspace`. The `Qualification` workflow runs it on the lab runner.

## Rules

1. **SPDX header on every new file**, in the file's comment syntax:
   <!-- REUSE-IgnoreStart -->
   `SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)` then
   `SPDX-License-Identifier: GPL-3.0-or-later`.
   <!-- REUSE-IgnoreEnd -->
   A file that cannot hold a comment goes into `REUSE.toml`. `reuse lint` must pass.
2. **No warnings**: `cargo fmt` and `clippy -D warnings` clean.
3. **Rust 1.92 minimum** (workspace `rust-version`).
4. **Five targets**: Linux and Windows (amd64, arm64), macOS (Apple Silicon only). No
   hard-coded path or shell; `rustls` rather than OpenSSL.
5. **The service keeps nothing of a content**: no disk, no cache, no log of the text, the
   file or the requesting node. Logs and metrics hold date, duration, media, categories,
   status only.
6. **Never "nothing found" by default.** A category that was not checked is `unchecked`
   (version 2) or makes the program fail (version 1), so the node keeps the content hidden.
7. **No call to an outside service** without an explicit setting of the operator; the
   capabilities then say `"remote": true`.
8. **Secrets only through the environment** (access key of T2, provider keys): never in
   code, settings files, tests, logs or commit messages.
9. **Test sets**: never illegal content, anywhere. Sensitive test sets stay on the lab machine, never
   in Git nor in a cloud session.
10. **Spending limits** of paid providers are checked before every paid call.
11. **Keep the crates' `README.md` and the JSON schemas up to date** (a test checks the
    schemas: `NODUS_GUARD_WRITE_SCHEMA=1 cargo test -p guard-wire`).
12. **Repository language: English (UK)**. A document in another language sits next to its
    English version (`name.fr.md`).
13. Real-world tests (models, providers, b2) are `#[ignore]`, enabled by an environment
    variable.
14. **Every durable tool has a tool sheet** in [`docs/tools/`](docs/tools/README.md): how it
    chooses its inputs, the data it keeps and how often, its metrics, its manual, how its
    data is managed (retention, purges, deduplication, formats), and recommendations with
    estimates (disk, network, processor, memory). A throwaway script goes under a
    `scratch/` directory, or into `docs/tools/registry.toml` with an end date. The
    criteria are in `docs/tools/criteria.toml`; `cargo xtask tools` checks them, and T0
    with it. When a tool is added or changed, Claude Code runs its agent `tool-quality`.
15. **No hard-coded assumption about what the project does not control** (what a model reads
    or accepts, provider behaviour, file types, limits and formats of other programs): it is
    a setting with a stated default, or the code reads it at run time, or the code states
    its source and a check fails when it changes; Claude Code runs its agent `code-quality`
    before each push of code.

## Development and qualification

- In the cloud session, an agent runs `cargo fmt`, `cargo clippy -D warnings`, `reuse lint`
  and `cargo test -p` for the crates it changed. **Nothing is compiled on the owner's Mac**
  without the owner's agreement each time.
- **Every workflow is started by hand** (`workflow_dispatch`), never by a pull request:
  the repository is public and a self-hosted runner executes the code it checks. One T0
  (workflow `Qualification`, self-hosted runner) per PR, when the PR is complete; one run
  at a time. **No GitHub-hosted runner**: a test in `xtask` enforces it.
- A PR stays a draft while the agent works on it. Merges into `main` are the owner's,
  after a green T0 on the PR's last commit.
- No binary or release without an explicit request of the owner.

## Git and PRs

- One branch per topic, PR to `main`. A follow-up or a fix goes into the open PR of the
  topic, never into a new PR.
- Commits, PR titles and descriptions in simple English (ASD-STE100 style).
- Commit messages in English: short title, body that says why.
- Do not rewrite the history of a shared branch.
