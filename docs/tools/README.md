<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Tool sheets

French version: [`README.fr.md`](README.fr.md).

Every durable tool of the repository has a sheet here: how it chooses its inputs, what it
keeps, its metrics, its manual, how its data is managed, and estimates of its load.

- [`criteria.toml`](criteria.toml): what a durable tool is, and what a sheet must say.
  Read at run time: change the criteria there.
- [`registry.toml`](registry.toml): which sheet covers which tool, and the throwaway tools
  with their end date.
- `cargo xtask tools`: checks the sheets. A test of `xtask` runs the same check in T0.
- The Claude Code agent `tool-quality` (`.claude/agents/tool-quality.md`) reviews what
  the check cannot: whether a sheet is true, and whether a new file is a durable tool.

## Durable tool or throwaway script

- **Durable**: a binary of the workspace (`crates/*/src/main.rs`, `crates/*/src/bin/`),
  `xtask`, a script under `scripts/`, the `probe/` program. It needs a sheet.
- **Throwaway**: a file under a `scratch/` directory, never checked; or a tool listed as
  `[[throwaway]]` in `registry.toml`, with a reason and an end date. After that date T0
  fails until the tool is deleted or gets a sheet.

## Add a sheet

1. Copy [`TEMPLATE.md`](TEMPLATE.md) to `docs/tools/<tool>.md`.
2. Fill in the six sections. A section that does not apply says `Not applicable:` and why.
3. Add the tool to `registry.toml`.
4. Run `cargo xtask tools`.

## Sheets

| Tool | Sheet |
| --- | --- |
| `nodus-guard` (the service) | [`nodus-guard.md`](nodus-guard.md) |
| `b2-update.service`, `nodus-guard-b2.service`, `nodus-guard-agent.service` (analysis node, Linux) | [`agent-service.md`](agent-service.md) |
| `cargo xtask` | [`xtask.md`](xtask.md) |
