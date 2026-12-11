<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# The analysis node as user services (Linux)

French version: [`AGENT-SERVICE.fr.md`](AGENT-SERVICE.fr.md).

Two systemd user services in `deploy/agent/` keep the analysis node of B2 (transport T3)
running, with no administrator rights:

- `nodus-guard-b2.service` runs the B2 node of the analysis node: `b2 --data-dir
  <B2_DIR> run`. It is apart from the account's `nodusretis` service (the node written by
  `b2 service install`): the account can run both nodes.
- `nodus-guard-agent.service` runs `nodus-guard agent` on that node. It starts after the
  node, and stops and starts with it.
- Before each start of `nodus-guard-b2.service`, `deploy/agent/b2-update.sh` compares the
  b2 of `B2_SOURCE` with `~/.local/bin/b2`. When they differ, it runs
  `b2 service install` (NodusRetis `docs/SERVICE.md`): this copies the new b2 to
  `~/.local/bin/b2` and restarts `nodusretis` with the data folder it already uses. Then
  the node of the analysis node starts with the new b2.

## Before

- A clone of this repository in `~/nodus-guard`, and `nodus-guard` installed in
  `~/.cargo/bin` (`docs/TRY.md`).
- The B2 node of the analysis node exists (`b2 --data-dir <folder> init`, or the node of
  an earlier trial). Stop a node of that folder started by hand.
- systemd keeps user services running without a login:
  `loginctl enable-linger "$USER"` (once).

## Install

1. Copy the settings example:

   ```sh
   mkdir -p ~/.config/nodus-guard
   cp ~/nodus-guard/deploy/agent/agent.env ~/.config/nodus-guard/agent.env
   ```

2. Edit `~/.config/nodus-guard/agent.env`: `B2_SOURCE` (the b2 to install), `B2_DIR`
   (the data folder of the node, full path), `B2_RUN_ARGS` (the arguments of `b2 run`,
   often empty), `NODUS_GUARD_ARGS` (the options of `nodus-guard agent`).
3. Enable and start both services:

   ```sh
   systemctl --user enable ~/nodus-guard/deploy/agent/nodus-guard-b2.service
   systemctl --user enable --now ~/nodus-guard/deploy/agent/nodus-guard-agent.service
   ```

## Use

| To | Command |
| --- | --- |
| See the state | `systemctl --user status nodus-guard-b2 nodus-guard-agent` |
| Read the journal | `journalctl --user -u nodus-guard-b2 -u nodus-guard-agent -f` |
| Install a new b2 | put it at `B2_SOURCE`, then `systemctl --user restart nodus-guard-b2` |
| Install a new nodus-guard | `cd ~/nodus-guard && git pull && cargo install --locked --path crates/nodus-guard`, then `systemctl --user restart nodus-guard-agent` |
| Stop both | `systemctl --user stop nodus-guard-b2` |
| Remove | `systemctl --user disable --now nodus-guard-agent nodus-guard-b2` |

After a change of `agent.env`: `systemctl --user restart nodus-guard-b2`. After a
`git pull` that changes a service file: `systemctl --user daemon-reload`, then the
restart.

## How it behaves

- `nodus-guard agent` stops when `b2 mcp` stops. systemd starts it again after 30 s.
- The node follows the restart policy of `b2 service install`: started again after a
  crash or a panic wipe (status 75), never after another failure such as a wrong
  `B2_PIN`.
- A failed update does not stop the node: it starts with the b2 already installed, and
  the journal gives the reason (lines `b2-update:`).
- The update compares the two files byte by byte (`cmp`). It runs at each start of
  `nodus-guard-b2.service` only.
- With no `nodusretis` service yet, `b2 service install` writes one for b2's default data
  folder (and starts it when a node is there): that is how b2 installs itself.
