<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# The analysis node as a user service (Linux)

French version: [`AGENT-SERVICE.fr.md`](AGENT-SERVICE.fr.md).

`deploy/agent/nodus-guard-agent.service` keeps the analysis node of B2 (transport T3)
running, with no administrator rights:

- the B2 node is the user service `nodusretis`, written by `b2 service install`
  (NodusRetis `docs/SERVICE.md`);
- `nodus-guard agent` runs in `nodus-guard-agent.service`, after the B2 node;
- before each start of `nodus-guard-agent.service`, `deploy/agent/b2-update.sh` runs
  `b2 service install` with the b2 of `B2_SOURCE` when it differs from `~/.local/bin/b2`.
  `b2 service install` copies the new b2 and restarts the B2 node.

One user account has one `nodusretis` service. Use an account whose `nodusretis` service
runs the node of the analysis node, or has no `nodusretis` service yet. When that service
already runs another node (another data folder), `b2-update.sh` changes nothing and says
so in the journal.

## Before

- A clone of this repository in `~/nodus-guard`, and `nodus-guard` installed in
  `~/.cargo/bin` (`docs/TRY.md`).
- The B2 node of the analysis node exists (`b2 -d <folder> init`, or the node of an
  earlier trial).
- systemd keeps user services running without a login:
  `loginctl enable-linger "$USER"` (once).

## Install

1. Copy the settings example:

   ```sh
   mkdir -p ~/.config/nodus-guard
   cp ~/nodus-guard/deploy/agent/agent.env ~/.config/nodus-guard/agent.env
   ```

2. Edit `~/.config/nodus-guard/agent.env`: `B2_SOURCE` (the b2 to install),
   `B2_DIR` (the data folder of the B2 node, full path), `NODUS_GUARD_ARGS` (the
   options of `nodus-guard agent`).
3. Enable and start the service:

   ```sh
   systemctl --user enable --now ~/nodus-guard/deploy/agent/nodus-guard-agent.service
   ```

## Use

| To | Command |
| --- | --- |
| See the state | `systemctl --user status nodus-guard-agent nodusretis` |
| Read the journal | `journalctl --user -u nodus-guard-agent -u nodusretis -f` |
| Install a new b2 | put it at `B2_SOURCE`, then `systemctl --user restart nodus-guard-agent` |
| Install a new nodus-guard | `cd ~/nodus-guard && git pull && cargo install --locked --path crates/nodus-guard`, then `systemctl --user restart nodus-guard-agent` |
| Stop | `systemctl --user stop nodus-guard-agent` (the B2 node keeps running) |
| Remove | `systemctl --user disable --now nodus-guard-agent` |

After a change of `agent.env`: `systemctl --user restart nodus-guard-agent`. After a
`git pull` that changes the service file: `systemctl --user daemon-reload`, then the
restart.

## How it behaves

- `nodus-guard agent` stops when `b2 mcp` stops (for example when the B2 node restarts).
  systemd starts it again after 30 s.
- A failed update does not stop the service: it starts with the b2 already installed, and
  the journal gives the reason (lines `b2-update:`).
- The update compares the two files byte by byte (`cmp`). It runs at each start of
  `nodus-guard-agent.service` only, not while it runs.
