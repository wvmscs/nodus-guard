<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# The hiha runner of nodus-guard

T0 and the evaluation bench run on hiha, on a self-hosted runner of this repository
(labels `hiha`, `nodus-guard`), as the user `ouroboros`, in a systemd user service (no
root). It is a second runner next to the one of ouroboros-rs: a runner of a personal
account serves one repository only. French version: [`HIHA.fr.md`](HIHA.fr.md).

## Security of a public repository

A self-hosted runner executes the code of the PR it qualifies. So:

1. `Qualification` runs only for PRs whose branch is in this repository, never for a
   fork's PR (`if:` of each job).
2. In GitHub, *Settings → Actions → General*, "Fork pull request workflows from outside
   collaborators": **Require approval for all outside collaborators**.
3. The runner's user holds no secret it does not need.

## Setting it up

1. In GitHub: *nodus-guard → Settings → Actions → Runners → New self-hosted runner*,
   *Linux*, the architecture of hiha. Keep the page open: it shows the download command
   and the token.
2. On hiha, as `ouroboros`:

   ```sh
   mkdir -p ~/actions-runner-nodus-guard && cd ~/actions-runner-nodus-guard
   # the two download and extract lines of the GitHub page (curl …, tar xzf …)
   ./config.sh --url https://github.com/wvmscs/nodus-guard --token <TOKEN> \
     --name hiha-nodus-guard --labels hiha,nodus-guard --unattended
   ```

3. The user service:

   ```sh
   mkdir -p ~/.config/systemd/user
   cat > ~/.config/systemd/user/actions-runner-nodus-guard.service <<'UNIT'
   [Unit]
   Description=GitHub Actions runner (nodus-guard)
   After=network-online.target

   [Service]
   WorkingDirectory=%h/actions-runner-nodus-guard
   Environment=PATH=%h/.local/bin:%h/.cargo/bin:/usr/local/bin:/usr/bin:/bin
   ExecStart=%h/actions-runner-nodus-guard/run.sh
   Restart=always
   RestartSec=10

   [Install]
   WantedBy=default.target
   UNIT
   systemctl --user daemon-reload
   systemctl --user enable --now actions-runner-nodus-guard
   ```

4. Check: the runner shows *Idle* in *Settings → Actions → Runners*.
