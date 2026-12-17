<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard container image: tool sheet

The container images of nodus-guard (`deploy/container/Containerfile`, the build ignore
list `.dockerignore`): `guard` (nodus-guard alone, the default) and, on option, `b2`
(nodus-guard, the b2 of a NodusRetis release and their start script
`deploy/container/b2-agent-start.sh`, for the analysis node T3). The workflow `Container`
builds, checks and publishes them (`.github/workflows/container.yml`). Criteria:
[`criteria.toml`](criteria.toml).

## Inputs

- The build reads the working tree of the repository, less what `.dockerignore` names
  (`target`, `dist`, `.git`, `.github`, `.claude`, `scratch`, every `*.env` file: local
  settings may hold secrets; test sets are never in the tree). It builds the package
  `nodus-guard` with `Cargo.lock` (`--locked`), for the architecture asked
  (`--platform`, `TARGETARCH`: `amd64` or `arm64`; another one stops the build).
- Two images, with a default the operator can change with `--build-arg`: `RUST_IMAGE`
  (default `docker.io/library/rust:1.92-slim-bookworm`: Rust of the workspace's
  `rust-version`, Debian apt for the cross C compiler) and `RUNTIME_IMAGE` (default
  `gcr.io/distroless/cc-debian12:nonroot`: the glibc and libgcc the program needs). The
  program runs as user 65532, without a name. `VERSION` and `REVISION` fill the OCI
  labels. Docker needs BuildKit (docker 23 or later); podman uses buildah.
- Target `b2`: the release `B2_RELEASE` (default `latest`) of `B2_RELEASE_REPO`
  (default `wvmscs/nodusretis-org`), files `NodusRetis-linux.sh` and `SHA256SUMS.asc`,
  downloaded when the build does not take it from its cache (a local build with
  `latest` may keep an older b2: give a tag or `--no-cache`). Checked as NodusRetis
  `VERIFY.md` says: the signature of
  `SHA256SUMS.asc` by `B2_SIGNER_FINGERPRINT` (default
  `9934918FAC077C3D02BFFF1D405354B48708C96F`; key copied in
  `deploy/container/nodusretis-signer.pub.asc`), the SHA-256 of the installer, the
  signature of `b2-<arch>` by the same fingerprint. The payload format (line
  `__B2_PAYLOAD__`, then a tar.xz) is
  read as the demo of nodusretis-org reads it (`demo/Dockerfile`): when it changes, the
  build stops. `B2_IMAGE` (default `docker.io/library/debian:trixie-slim`) gives curl,
  gpg and xz to the check, and bash to the start script.
- At start, `b2-agent-start` reads `B2_HOME` (default `/data/b2`), `B2_NICKNAME` (first
  start only, default `nodus-guard`), `B2_RUN_ARGS` and `B2_START_WAIT_S` (default 300 s,
  a whole number, otherwise it stops) from the environment; `B2_PIN` goes to b2 with the
  rest of the environment. It gives its arguments to `nodus-guard agent`.
  It makes the identity when `$B2_HOME/config.toml` (the file `b2 init` writes) is
  missing.
- The build stage runs on the build machine (`$BUILDPLATFORM`) and cross-compiles for
  another architecture with Debian's cross compiler: no emulation.
- The workflow reads its inputs (`ref`, `tag`, `platforms`, `publish`, `latest`). It
  refuses a tag outside `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`, platforms other than
  `linux/amd64` and `linux/arm64`, a `b2_release` outside the same pattern as the tag,
  and a runner without a reachable Docker daemon or buildx (it tries the user's rootless
  socket `/run/user/<uid>/docker.sock` when `docker info` reaches no daemon; it warns
  when the daemon is not rootless), and a Docker without the containerd image store. With `b2`
  ticked and `b2_release` = `latest`, it reads once
  which tag `latest` names (redirection of `github.com/<repo>/releases/latest`) and
  builds every architecture with that tag; the run's summary names it. It builds with
  Docker's own builder (containerd image store), and takes a newer base
  image when the registry has one (`--pull`). It publishes to
  `ghcr.io/<owner>/<repository>` with the run's `GITHUB_TOKEN` (`packages: write`).
- When the container runs, `nodus-guard` chooses its inputs as
  [`nodus-guard.md`](nodus-guard.md) says; the settings come from its command line and
  its environment (`--env-file`).

## Data kept

- The image `guard` holds the program, the policy files and the licence. The image `b2`
  holds them too, with `b2`, `b2-agent-start` and `/usr/share/nodus-guard/b2-version`
  (the output of `b2 --version` of the build machine's architecture, or only the name
  of the release when that binary is missing). A running container
  has no volume and no state; `nodus-guard` keeps no content
  ([`nodus-guard.md`](nodus-guard.md)).
- Image `b2`: the volume `/data` of the operator holds the identity and the data of the
  B2 node, made at the first start (folder mode 0700) and kept as b2 keeps them.
  nodus-guard erases each request, its answer and its file once it has answered
  (not with `--keep-messages`). It does not erase a message from a node it does not
  serve, a message without the T3 prefix, or a file that no request names: b2 keeps
  them. The start script writes nothing else.
- Docker (or podman) keeps the container's log on the host: the lines of `nodus-guard`
  (dates, durations, states, never a content), written as they come.
- On the runner, Docker keeps a build cache between runs: the
  base images (about 1.3 GB) and the layers (the build layer keeps only the program,
  about 8 MB per architecture and commit; the crates are downloaded again for each new
  commit). At the end of each
  run, also after a failure, the workflow removes the cache older than 7 days, the
  images it built for its check (`nodus-guard-check:guard`, `:b2`, every architecture
  asked, about 50 MB and 240 MB each), the buildx builder `nodus-guard` of an earlier
  version of the workflow (its image `moby/buildkit` stays) and its ghcr.io
  login. That login is in `~/.docker/config.json` of the runner's user from the Publish
  step to the Clean up step; if the runner is killed in between, it stays until the
  token ends with the job.
- The published image is built again from the build cache in the Publish step: it
  is the checked image while the base images did not change between the two steps
  (a newer base image between them would give another image).
- A published image stays on ghcr.io under its tag until a maintainer deletes it there.
  The tag `latest` moves only when a run asks for it.

## Metrics

- The container has the metrics of `nodus-guard serve`: `GET /metrics` (OpenMetrics,
  counts and durations, same key) and its log (`docker logs nodus-guard`), see
  [`nodus-guard.md`](nodus-guard.md).
- The workflow shows each step in the run's log: the Docker and buildx versions, the build, the
  output of `--version` and `capabilities` of the image of the runner's architecture,
  and the published name in the run's summary. Only the image of the runner's own
  architecture is started; the run says which other architecture was built but not
  started (no emulation). For the image `b2`: `b2 --version`, `--help` of the start
  script, and the version of b2 written at build. When the image `b2` runs, its log also
  holds the lines of `b2 run`, its status at start (the node's own fingerprint), one
  line `nodus-guard: T3 <type> <status> <ms> ms` per request answered, and on a failed
  start `b2-agent-start: the node does not answer after <n> s` (the container then
  stops).

## Manual

- [`docs/CONTAINER.md`](../CONTAINER.md) (French: `CONTAINER.fr.md`): get or build the
  image, choose the model server, make the key, start, check, connect the B2 node, start
  at boot, update, stop, publish; section 9: the analysis node with b2 (start, invite the
  apps, update).
- `<image>-b2 --help`: the settings of the start script and the options of
  `nodus-guard agent`.
- The comments at the top of `deploy/container/Containerfile` and of the workflow.

## Data management

- The container's log grows without limit with the default `json-file` driver of
  docker (`k8s-file` of podman). Set `--log-opt max-size=10m` (docker), or
  `--log-driver journald` (podman); with journald, journald's retention applies. It
  holds no content.
- Image `b2`: the data of `/data` are managed by b2 (NodusRetis `docs/OPERATING.md`);
  nothing in the image purges them. What nodus-guard does not erase (see above) grows
  without a limit set here. Removing the volume removes the node and its fingerprint.
- On the runner, the build cache keeps what the last 7 days of runs used, and grows
  with each new base image within that time. `docker buildx prune --all` removes all
  the build cache ([`RUNNER.md`](../RUNNER.md)).
- Published images: one per tag, never deduplicated across tags by the workflow (the
  registry shares identical layers). Delete old tags in *Packages → nodus-guard →
  versions*.
- Formats: OCI image and image index (one entry per architecture), Containerfile syntax
  of docker (BuildKit) and podman.

## Recommendations and estimates

- Pin a tag (`:0.1.0`), not `latest`, on a family server: an update then happens only
  when the operator chooses it.
- Prefer a model server on the same machine with `--network host`: the content does not
  leave the machine. With a provider on the Internet, use a key of your own with a
  spending limit set at the provider.
- Size (measured in a cloud session, amd64): the image `guard` is 48 MB on disk, 12 MB
  of content; the image `b2` 240 MB on disk, 66 MB of content (b2 0.33 is 78 MB). Each
  build of `b2` downloads the installer (39 MB, measured) and uses the Debian image
  (119 MB on disk, measured) with curl, gpg and xz (not measured). The service uses about
  2.3 MiB of memory when idle, without a model; the
  model server needs its own memory.
- Build (measured, amd64, 4 cores, crates already downloaded): 41 s. Each build also
  downloads the crates (152 MB unpacked, measured; compressed size not measured), and
  the first one the Rust image (1.2 GB on disk, measured). The cross build for the other
  architecture (Debian cross compiler, then the same compilation) is not measured and
  not yet tried: the first run of the workflow on the runner is its trial. Keep about
  3 GB free on the build machine.
- Network of the service: one request to the model server per content checked, as
  without a container. The image `b2` adds the traffic of a B2 node through Tor
  (NodusRetis `docs/OPERATING.md`); not measured here (no Internet in the cloud session).
- Image `b2`, measured in the cloud session without Internet (Tor not connected): 9 MiB
  of memory when idle, `/data/b2` 220 KB after the first start. With Tor and relays,
  memory and processor are those of a B2 node (NodusRetis `docs/OPERATING.md`: Tor
  dominates the processor while it starts); not measured here. The arm64 image `b2` is
  not tried yet.
- Image `b2`: keep the volume `/data` on every update. The image takes the b2 of the
  release at build time: rebuild it (or pull a newer tag) to get a newer b2.
