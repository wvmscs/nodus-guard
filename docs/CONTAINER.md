<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard in a container

This page tells how to run nodus-guard as a container (podman or docker), next to a B2
node, and how to publish the image. French version: [`CONTAINER.fr.md`](CONTAINER.fr.md).
Tool sheet: [`tools/container.md`](tools/container.md).

## What the image holds

- The program `nodus-guard`, for Linux amd64 and arm64. It runs as an unprivileged user
  (`nonroot`).
- The written policies and prompts in `/usr/share/nodus-guard/policy/`. They are also
  built into the program. Use these files as a start when you want your own policy.
- No model, no key, no volume. The image keeps nothing: no content, no cache.

The image runs the service on transport T2 (`serve`) and the one-shot commands
(`screen`, `capabilities`…). The analysis node (T3, `agent`) needs `b2` on the same
machine; it is not in the image.

## 1. Get the image

```sh
podman pull ghcr.io/wvmscs/nodus-guard:<tag>
```

With docker (BuildKit, the default since docker 23), write `docker` in place of `podman`
in every command of this page.

Or build it from the repository root. On 4 cores, with the crates already downloaded, a
build for one architecture took 41 s; the first build also downloads the Rust image
(1.2 GB on disk):

```sh
podman build -f deploy/container/Containerfile -t nodus-guard .
```

## 2. Choose the model server

nodus-guard needs an OpenAI-compatible model server. Choose one:

- **A server on the same machine** (Ollama, llama-server, LM Studio). On Linux, run the
  container with `--network host`: the address `http://127.0.0.1:11434/v1` then works,
  and the content does not leave the machine.
- **A provider on the Internet**, with your own access key. Give the key to the
  container in an environment variable, name that variable with `--api-key-env`, and add
  `--remote`. The content then leaves the machine, and the capabilities say
  `"remote": true`. The provider's documentation gives its address and the names of its
  models.

Without a model, the service checks personal data only (rules, no AI). Every other
category stays `unchecked`, and the node keeps the content hidden.

## 3. Make the access key of the service

The node and the service share a key in the variable `B2_AI_KEY`. Without a key, the
service refuses to listen on the network.

```sh
mkdir -p ~/.config/nodus-guard
umask 077
printf 'B2_AI_KEY=%s\n' "$(head -c 32 /dev/urandom | base64 | tr -d '/+=')" \
  > ~/.config/nodus-guard/container.env
```

To use a provider on the Internet, add its key on a new line of the same file, for
example `PROVIDER_KEY=<your key>`. Do not put a key on the command line: other users of
the machine can read it there.

## 4. Start the service

The examples listen on port 8090. Choose another port if you want.

Model server on the same Linux machine:

```sh
podman run -d --name nodus-guard --restart=always --network host \
  --env-file ~/.config/nodus-guard/container.env \
  ghcr.io/wvmscs/nodus-guard:<tag> \
  serve --listen [::]:8090 \
  --model-url http://127.0.0.1:11434/v1 --model <text model> --no-think \
  --vision-model <vision model>
```

Provider on the Internet:

```sh
podman run -d --name nodus-guard --restart=always -p 8090:8090 \
  --env-file ~/.config/nodus-guard/container.env \
  ghcr.io/wvmscs/nodus-guard:<tag> \
  serve --listen 0.0.0.0:8090 --remote \
  --model-url <provider address, ending in /v1> --api-key-env PROVIDER_KEY \
  --model <text model> --vision-model <vision model>
```

Where the service listens is your choice:

- `-p 8090:8090` opens the port to the network of the machine. To keep it on the
  machine only, write `-p 127.0.0.1:8090:8090` (or `-p [::1]:8090:8090`).
- In the container, `--listen 0.0.0.0:8090` takes IPv4. Write `[::]:8090` when the
  container network has IPv6 (with `--network host` on a machine with IPv6, for
  example). On a container network without IPv6, `[::]:8090` fails with « Address family
  not supported ».

The container's log is kept by podman or docker on the machine. It holds dates,
durations and states, never a content. Without a limit, it can grow: add
`--log-opt max-size=10m` (docker), or `--log-driver journald` (podman: the limits of
journald apply).

The other settings (`--policy`, `--request-fields`, `--max-parallel`…) are in
[`TRY.md`](TRY.md) and in `nodus-guard --help`. To use your own policy file, mount it
read-only and name it: `-v ~/my-policy.txt:/policy.txt:ro,Z` then `--policy /policy.txt`.

## 5. Check

```sh
podman logs nodus-guard
. ~/.config/nodus-guard/container.env
curl -s -H "Authorization: Bearer $B2_AI_KEY" http://[::1]:8090/v2/capabilities
```

Use the address you gave in `-p` (here `[::1]`, the machine itself). The log says
`T2 on … (key)`. The capabilities list the categories and the models.
Without the key, the service answers 401. Counts and durations are at `/metrics`
(OpenMetrics, same key).

## 6. Connect the B2 node

1. Put the same `B2_AI_KEY=…` line in the environment of the B2 node (for example in
   `nodusretis.env`, see NodusRetis `docs/SERVICE.md`). Restart the node.
2. In the node's settings, choose the AI service over HTTP:

   ```json
   {"kind": "http", "address": "[::1]:8090", "timeout_s": 60}
   ```

   Give the address and port of the machine of the container when the node runs on
   another machine.

## 7. Start at boot, update, stop

- `--restart=always` restarts the container after a failure. With docker, it also starts
  it at boot. With rootless podman, have systemd start it: write
  `~/.config/containers/systemd/nodus-guard.container` (Quadlet, podman 4.4 or later):

  ```ini
  [Container]
  Image=ghcr.io/wvmscs/nodus-guard:<tag>
  EnvironmentFile=%h/.config/nodus-guard/container.env
  Network=host
  Exec=serve --listen [::]:8090 --model-url http://127.0.0.1:11434/v1 --model <text model> --no-think

  [Install]
  WantedBy=default.target
  ```

  then `systemctl --user daemon-reload && systemctl --user start nodus-guard` and
  `loginctl enable-linger $USER` (start without a login). Do not use `--restart` and
  Quadlet together.
- Update: `podman pull` the new tag, `podman rm -f nodus-guard`, then the same
  `podman run` with the new tag. With Quadlet: change `Image=`, then
  `systemctl --user restart nodus-guard`.
- Stop: `podman stop nodus-guard`. Remove: `podman rm -f nodus-guard`.

## 8. Publish the image (maintainer)

The workflow `Container` builds the image on the lab runner, checks that it starts, and
publishes it to `ghcr.io/wvmscs/nodus-guard` when asked. It is started by hand only.

1. On the runner's machine, install podman once (`podman --version` must answer, for
   the runner's user).
2. In GitHub: *Actions → Container → Run workflow*. Give `ref` (the commit or tag), `tag`
   (such as `0.1.0`), the architectures, and tick `publish` (and `latest` if you want).
3. First publication only: in GitHub, *Packages → nodus-guard → Package settings*,
   choose *Change visibility → Public*. The image is private until you do it.

Without `publish`, the workflow builds and checks only. It starts only the image of the
runner's own architecture: the image of the other architecture is built, not started.
After the run, no image of nodus-guard and no access token stay on the runner; the base
images stay for the next build ([`RUNNER.md`](RUNNER.md)).
