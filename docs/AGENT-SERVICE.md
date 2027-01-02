<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# The analysis node as user services (Linux)

French version: [`AGENT-SERVICE.fr.md`](AGENT-SERVICE.fr.md).

Three systemd user services keep the analysis node of B2 (transport T3) running with the
current b2, with no administrator rights:

- `b2-update.service` (`deploy/b2-update/`) is the one place that updates b2 for the user
  account. It compares the b2 of `B2_SOURCE` with `~/.local/bin/b2`. When they differ, it
  runs `b2 service install` (NodusRetis `docs/SERVICE.md`): the new b2 is copied to
  `~/.local/bin/b2` (`B2_INSTALLED`; the script checks it after the install), and the account's `nodusretis` service restarts with it, on the data
  folder it already uses. Then it restarts each service listed in `B2_RESTART` that runs,
  so that each one runs the new b2. It runs when the account's services start, and by
  hand after a new b2 build.
- `nodus-guard-b2.service` (`deploy/agent/`) runs the B2 node of the analysis node:
  `~/.local/bin/b2 --data-dir <B2_DIR> run`. It is apart from `nodusretis`: the account
  can run both nodes.
- `nodus-guard-agent.service` (`deploy/agent/`) runs `nodus-guard agent` on that node. It
  starts after the node, and stops and starts with it.

`systemctl --user` restarts the services of its own user account only. Install
`b2-update.service` in the account that runs the services of `B2_RESTART`, or one in each
account.

## Before

- A clone of this repository in `~/nodus-guard`, and `nodus-guard` installed in
  `~/.cargo/bin` (`docs/TRY.md`).
- The B2 node of the analysis node exists (`b2 --data-dir <folder> init`, or the node of
  an earlier trial). Stop a node of that folder started by hand.
- systemd keeps user services running without a login:
  `loginctl enable-linger "$USER"` (once).

## Install

1. Copy the settings examples:

   ```sh
   mkdir -p ~/.config/b2-update ~/.config/nodus-guard
   cp ~/nodus-guard/deploy/b2-update/b2-update.env ~/.config/b2-update/b2-update.env
   cp ~/nodus-guard/deploy/agent/agent.env ~/.config/nodus-guard/agent.env
   chmod 600 ~/.config/nodus-guard/agent.env
   ```

2. Edit `~/.config/b2-update/b2-update.env`: `B2_SOURCE` (the b2 to install),
   `B2_INSTALLED` (where `b2 service install` puts b2), `B2_UPDATE_SCRIPT` (the script
   in the clone), `B2_RESTART` (the services to restart after an update, separated by
   spaces).
3. Edit `~/.config/nodus-guard/agent.env`: `B2` and `NODUS_GUARD` (the programs),
   `B2_DIR` (the data folder of the node), `B2_RUN_ARGS` (the arguments of `b2 run`,
   often empty), `B2_PIN` (the PIN of the node, when it has one: else `b2 run` stops with
   "No such device or address", as it cannot ask for it), `NODUS_GUARD_ARGS` (the options of `nodus-guard agent`: `--client` for
   each node allowed to ask, `--languages`…). Full paths only. systemd cuts
   `B2_RUN_ARGS` and `NODUS_GUARD_ARGS` at each space and does not read quotes: write a
   value without spaces, such as `--request-fields={"temperature":0}`.
4. Enable the services, then start them (in this order: `b2-update` then restarts a
   service it knows):

   ```sh
   systemctl --user enable ~/nodus-guard/deploy/agent/nodus-guard-b2.service
   systemctl --user enable ~/nodus-guard/deploy/agent/nodus-guard-agent.service
   systemctl --user enable ~/nodus-guard/deploy/b2-update/b2-update.service
   systemctl --user start b2-update nodus-guard-agent
   ```

## Use

| To | Command |
| --- | --- |
| Install a new b2 | put it at `B2_SOURCE`, then `systemctl --user start b2-update` |
| Use a new b2 when `B2_INSTALLED` is a link | `systemctl --user try-restart nodusretis nodus-guard-b2` and the other services of `B2_RESTART` |
| See the state | `systemctl --user status b2-update nodus-guard-b2 nodus-guard-agent` |
| Read the journal | `journalctl --user -u b2-update -u nodus-guard-b2 -u nodus-guard-agent -f` |
| Install a new nodus-guard | `cd ~/nodus-guard && git pull && cargo install --locked --path crates/nodus-guard`, then `systemctl --user restart nodus-guard-agent` |
| Stop the analysis node | `systemctl --user stop nodus-guard-b2` |
| Remove | `systemctl --user disable --now nodus-guard-agent nodus-guard-b2 b2-update` |

After a change of `agent.env`: `systemctl --user restart nodus-guard-b2`. After a
`git pull` that changes a service file: `systemctl --user daemon-reload`, then the
restart.

## How it behaves

- `b2-update` restarts only the services of `B2_RESTART` that run (`try-restart`), without
  waiting for them. When the install fails, or `B2_INSTALLED` is not the new b2 after it,
  it restarts nothing and the journal gives the reason (lines `b2-update:`).
- The update compares the two files byte by byte (`cmp`).
- When `B2_INSTALLED` is a link, for example to a b2 that several accounts share,
  `b2-update` keeps it: it installs nothing and restarts nothing. Do not run
  `b2 service install` by hand then: it puts a copy in place of the link. After a change
  of the shared b2, restart the services that use it. A link that leads to no program is
  an error.
- With no `nodusretis` service yet, `b2 service install` writes one for b2's default data
  folder (and starts it when a node is there): that is how b2 installs itself.
- `nodus-guard agent` stops when `b2 mcp` stops. systemd starts it again after 30 s.
- The node of the analysis node follows the restart policy of `b2 service install`:
  started again after a crash or a panic wipe (status 75), never after another failure
  such as a wrong `B2_PIN`.
