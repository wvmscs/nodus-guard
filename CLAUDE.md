<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# CLAUDE.md

The rules common to all agents are in `AGENTS.md`, imported here:

@AGENTS.md

## Specific to Claude Code

- Answer the owner in French.
- Compile freely in the development environment (cloud session, lab runner) for the
  given task, without abuse. **Never compile on the owner's Mac** without the owner's
  agreement each time. **No GitHub-hosted runner**: everything runs on the lab runner.
- Before a push, in the cloud session: `cargo fmt --all -- --check`, `cargo clippy
  --workspace --all-targets -- -D warnings` and `cargo test -p <crate>` for each changed
  crate (and `reuse lint` when a file is added). The full T0 runs on the lab runner
  (workflow `Qualification`, started by hand, once the PR is complete). Before a merge into
  `main`: a green T0 on the lab runner.
- **Cloud session**: the lab machine is not reachable directly; use the workflow
  `Qualification` and read its logs.
- PR titles and descriptions in simple English (STE style), for a human.
- A durable tool added or changed (binary, `xtask` command, script, systemd service):
  before a push, run the agent `tool-quality` (`.claude/agents/tool-quality.md`) and correct
  its sheet in `docs/tools/`. A throwaway script goes into a `scratch/` directory.
- Before a push that changes code, run the agent `code-quality`
  (`.claude/agents/code-quality.md`) and correct what it finds, or report a finding you
  cannot correct to the coordinator.
- Report to the coordinator of the project. Only the coordinator writes to the owner, asks
  the questions and posts to Slack (channel `#ouroboros-dev`, prefix `[guard]`). When the
  owner writes in a thread, the thread answers briefly.
