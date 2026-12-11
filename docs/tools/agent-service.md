<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard-agent.service: tool sheet

The systemd user service that keeps the analysis node of B2 (transport T3) running:
`nodus-guard agent` after the B2 node (`nodusretis`), with the update of b2 before each
start. Files: `deploy/agent/`. Criteria: [`criteria.toml`](criteria.toml).

## Inputs

- The settings file `%h/.config/nodus-guard/agent.env`, written by the operator from the
  example `deploy/agent/agent.env`: `B2_SOURCE` (the b2 to install; empty: no update),
  `B2_DIR` (the data folder of the B2 node), `NODUS_GUARD_ARGS` (the options of
  `nodus-guard agent`).
- Paths of the service file, which the operator may change in a copy of the file:
  `%h/.cargo/bin/nodus-guard` (where `cargo install` puts it),
  `%h/nodus-guard/deploy/agent/b2-update.sh` (the clone of this repository) and
  `%h/.local/bin/b2` (where `b2 service install` puts b2).
- `b2-update.sh` compares `B2_SOURCE` with `~/.local/bin/b2` byte by byte (`cmp`). It reads
  the line `Environment=B2_HOME=` of `$XDG_CONFIG_HOME/systemd/user/nodusretis.service`
  (default `~/.config`; format written by `b2 service install`, NodusRetis
  `crates/b2-cli/src/service.rs`). When that file has no such line, or names another
  folder than `B2_DIR`, the script changes nothing.
- `nodus-guard agent` then chooses its inputs as [`nodus-guard.md`](nodus-guard.md) says.

## Data kept

- The service and the script write nothing themselves. `nodus-guard agent` keeps nothing
  on disk ([`nodus-guard.md`](nodus-guard.md)).
- When b2 differs, the script runs `b2 --data-dir $B2_DIR service install`. That command
  of NodusRetis (its `docs/SERVICE.md`) replaces `~/.local/bin/b2`, writes
  `~/.config/systemd/user/nodusretis.service` again, creates `nodusretis.env` or adds the
  defaults it lacks, installs the manual pages given with b2, creates `B2_DIR` (mode 0700)
  if needed, adds one `PATH` line to `~/.profile` once, and restarts `nodusretis`.
- This happens only at a start of the service after a new b2 was put at `B2_SOURCE`.

## Metrics

- No metrics endpoint. The journal (`journalctl --user -u nodus-guard-agent`) holds the
  lines `b2-update:` (no update, up to date, installing, or the reason of a refusal:
  `B2_DIR` empty, `B2_SOURCE` not a program, another node), the output of
  `b2 service install`, then the lines of `nodus-guard agent`.
- `systemctl --user status nodus-guard-agent nodusretis` shows that both run.

## Manual

- [`docs/AGENT-SERVICE.md`](../AGENT-SERVICE.md): before, install, use, stop, remove.
- The comments at the top of each file of `deploy/agent/`.

## Data management

- Nothing is purged by the service. What `b2 service install` writes stays until removed
  by hand or by `b2 service uninstall` (a `b2.old` left by a failed rename, the
  `~/.profile` line). The units stay until `systemctl --user disable`.
- The journal is kept as journald keeps it.
- The data of the B2 node (`B2_DIR`) is managed by NodusRetis: this service does not purge
  or limit it.
- Formats: systemd unit, POSIX `sh` script, settings file of `KEY=value` lines.

## Recommendations and estimates

- Create the node in `B2_DIR` before the first start. Without a node, `b2 service install`
  writes the unit of `nodusretis` but does not start it, and `nodus-guard agent` fails and
  is started again every 30 s.
- Each start reads twice the size of b2 for `cmp` (computed: the size of
  `~/.local/bin/b2`, some tens of MiB). When `b2 mcp` fails again and again, the service
  starts every 30 s: at most 120 starts per hour.
- An update stops the B2 node for the time of its restart (5 s of `RestartSec` of
  `nodusretis`, then its start).
- Memory, processor and network: those of `nodus-guard agent`
  ([`nodus-guard.md`](nodus-guard.md)) and of the B2 node.
