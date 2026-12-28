<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# The self-hosted runner of nodus-guard

T0 and the evaluation bench run on the lab machine, on a self-hosted runner of this
repository (label `nodus-guard`), as an unprivileged user, in a systemd user service (no
root). A runner of a personal account serves one repository only, so this runner is its
own, next to the runners of the other repositories. French version:
[`RUNNER.fr.md`](RUNNER.fr.md).

## Security of a public repository

A self-hosted runner executes the code that it checks. So:

1. Every workflow is started by hand (`workflow_dispatch`), never by a pull request, a
   push or a schedule. A test in `xtask` enforces it.
2. In GitHub, *Settings → Actions → General*, "Fork pull request workflows from outside
   collaborators": **Require approval for all outside collaborators**.
3. The runner's user holds no secret it does not need.

## One heavy job at a time

The lab machine also runs the runners of other repositories. A build, a container image or
a model trial uses every processor core and the build disk. So every heavy job takes the
lab lock first (`.github/actions/lab-lock`): a file locked with `flock`, shared by the
workflows of every repository on the machine. A job waits for the lock, holds it until its
end, and the runner frees it when the job ends, even after a failure. The wait counts in
the job's `timeout-minutes`. The read-only workflow `Bitchat sample` takes no lock.
The job fails if the lock cannot be taken. `flock` does not keep the order of the
requests.

The lock file is `~/.cache/lab-run.lock` by default, the file the other repositories use.
That default is one file for all the runners only when they all run as the same user. If
they run as different users, set `LAB_LOCK` to one path that every runner can read, with
the same value for every runner of the machine, in the runner's `.env` file (next to
`run.sh`), for example `LAB_LOCK=/srv/lab/lab-run.lock`. A test in `xtask` checks that
every heavy job takes the lock for its whole `timeout-minutes`.

## Setting it up

1. In GitHub: *nodus-guard → Settings → Actions → Runners → New self-hosted runner*,
   *Linux*, the architecture of the lab machine. Keep the page open: it shows the download
   command and the token.
2. On the lab machine, as the runner's user:

   ```sh
   mkdir -p ~/actions-runner-nodus-guard && cd ~/actions-runner-nodus-guard
   # the two download and extract lines of the GitHub page (curl …, tar xzf …)
   ./config.sh --url https://github.com/wvmscs/nodus-guard --token <TOKEN> \
     --name <NAME>-nodus-guard --labels nodus-guard --unattended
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

## Docker for the workflow Container

The workflow `Container` ([`CONTAINER.md`](CONTAINER.md)) uses the Docker (rootless) of
the runner's user and its buildx plugin. When the runner's service reaches no Docker
daemon, the workflow uses the user's socket `/run/user/<uid>/docker.sock`.

The workflow uses Docker's own builder (`default`). It builds for several architectures
because Docker uses the containerd image store (`docker info -f '{{.DriverStatus}}'`
shows `io.containerd.snapshotter.v1`); the workflow stops when it does not. To turn
it on: `{"features": {"containerd-snapshotter": true}}` in `~/.config/docker/daemon.json`,
then `systemctl --user restart docker` (images of the earlier store are then not shown). Docker keeps
a build cache between runs: the base images (Rust image 1.2 GB, measured)
and the layers (about 8 MB more per architecture and commit). At the end of each run, the workflow removes the cache older than 7
days, the images it built for its check, and its ghcr.io login.
`docker buildx prune --all` removes all the build cache.
