<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# b2-update, nodus-guard-b2 and nodus-guard-agent services: tool sheet

The systemd user services of the analysis node of B2 (transport T3): `b2-update.service`
(the one place that installs a new b2 and restarts the services that use it),
`nodus-guard-b2.service` (the B2 node) and `nodus-guard-agent.service` (`nodus-guard
agent` on it). Files: `deploy/b2-update/`, `deploy/agent/`. Criteria:
[`criteria.toml`](criteria.toml).

## Inputs

- `%h/.config/b2-update/b2-update.env`, written by the operator from
  `deploy/b2-update/b2-update.env`: `B2_SOURCE` (the b2 to install; empty: no update),
  `B2_INSTALLED` (where `b2 service install` puts b2: `~/.local/bin/b2`, NodusRetis
  `docs/SERVICE.md`), `B2_UPDATE_SCRIPT` (the script), `B2_RESTART` (user services to
  restart after an update).
- `%h/.config/nodus-guard/agent.env`, from `deploy/agent/agent.env`: `B2` and
  `NODUS_GUARD` (the programs), `B2_DIR` (the data folder of the node), `B2_RUN_ARGS`
  (arguments of `b2 run`), `B2_PIN` (the PIN of the node, when it has one; a secret: the
  file stays readable by its user only), `NODUS_GUARD_ARGS` (the options of `nodus-guard agent`).
  systemd cuts the last two at each space and reads no quotes: a value is written without
  spaces.
- The service files name only the two settings files and `/bin/sh`, `/usr/bin/env`.
- `b2-update.sh` compares `B2_SOURCE` with `B2_INSTALLED` byte by byte (`cmp`), and
  again after `b2 service install`: when they still differ, it fails and restarts
  nothing. When
  they differ, it reads the line `Environment=B2_HOME=` of
  `$XDG_CONFIG_HOME/systemd/user/nodusretis.service` (default `~/.config`; format written
  by `b2 service install`, NodusRetis `crates/b2-cli/src/service.rs`) to give
  `b2 service install` the folder that service already uses. When that file exists
  without such a line, the script changes nothing. When `B2_INSTALLED` is a link, it
  changes nothing either: `b2 service install` would replace the link with a copy.
- `nodus-guard agent` then chooses its inputs as [`nodus-guard.md`](nodus-guard.md) says.

## Data kept

- The services and the script write nothing themselves. `nodus-guard agent` keeps nothing
  on disk ([`nodus-guard.md`](nodus-guard.md)). The node writes its data in `B2_DIR`, as
  any B2 node.
- When b2 differs and `B2_INSTALLED` is not a link, the script runs `b2 service install`. That command of NodusRetis (its
  `docs/SERVICE.md`) replaces `~/.local/bin/b2`, writes
  `~/.config/systemd/user/nodusretis.service` again, creates `nodusretis.env` or adds the
  defaults it lacks, installs the manual pages given with b2, creates the data folder of
  `nodusretis` if needed, adds one `PATH` line to `~/.profile` once, and restarts
  `nodusretis`.
- This happens only when `b2-update.service` runs (start of the account's services, or by
  hand) after a new b2 was put at `B2_SOURCE`.

## Metrics

- No metrics endpoint. The journal (`journalctl --user -u b2-update -u nodus-guard-b2 -u
  nodus-guard-agent`) holds the lines `b2-update:` (no update, up to date, link kept, installing,
  restarting a service, or the reason of a refusal: `B2_SOURCE` or the
  target of the link not a program, no
  `B2_HOME` line, `B2_INSTALLED` not the new b2 after the install, a service not
  restarted), the output of `b2 service install`, the lines
  of the B2 node, then those of `nodus-guard agent`.
- `systemctl --user status b2-update nodus-guard-b2 nodus-guard-agent` shows their state.

## Manual

- [`docs/AGENT-SERVICE.md`](../AGENT-SERVICE.md): before, install, use, stop, remove.
- The comments at the top of each file of `deploy/b2-update/` and `deploy/agent/`.

## Data management

- Nothing is purged by these services. What `b2 service install` writes stays until
  removed by hand or by `b2 service uninstall` (a `b2.old` left by a failed rename, the
  `~/.profile` line). The units stay until `systemctl --user disable`.
- The journal is kept as journald keeps it.
- The data of the B2 node (`B2_DIR`) is managed by b2 (NodusRetis): these services do
  not purge or limit it.
- Formats: systemd units, POSIX `sh` script, settings files of `KEY=value` lines.

## Recommendations and estimates

- Create the node in `B2_DIR` before the first start. Stop first a node of that folder
  started by hand.
- Install `b2-update.service` in the account of the services of `B2_RESTART`:
  `systemctl --user` reaches only its own account.
- Each run of `b2-update` that compares reads twice the size of b2 for `cmp` (computed: the size of
  `~/.local/bin/b2`, some tens of MiB). It runs at start and by hand only.
- When `B2_INSTALLED` is a link to a shared b2, restart the services by hand after a
  change of that b2, and do not run `b2 service install`.
- An update restarts `nodusretis` (5 s of `RestartSec`, then its start) and each service
  of `B2_RESTART`: their clients wait for that time.
- Memory, processor and network: those of `nodus-guard agent`
  ([`nodus-guard.md`](nodus-guard.md)) and of the B2 nodes.
