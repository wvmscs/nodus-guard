<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard container image: tool sheet

The container image of nodus-guard (`deploy/container/Containerfile`, the build ignore
list `.dockerignore`) and the workflow `Container` that builds, checks and publishes it
(`.github/workflows/container.yml`). Criteria: [`criteria.toml`](criteria.toml).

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
- The build stage runs on the build machine (`$BUILDPLATFORM`) and cross-compiles for
  another architecture with Debian's cross compiler: no emulation.
- The workflow reads its inputs (`ref`, `tag`, `platforms`, `publish`, `latest`). It
  refuses a tag outside `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`, platforms other than
  `linux/amd64` and `linux/arm64`, and a podman older than 4. It takes a newer base
  image when the registry has one (`--pull=newer`). It publishes to
  `ghcr.io/<owner>/<repository>` with the run's `GITHUB_TOKEN` (`packages: write`).
- When the container runs, `nodus-guard` chooses its inputs as
  [`nodus-guard.md`](nodus-guard.md) says; the settings come from its command line and
  its environment (`--env-file`).

## Data kept

- The image holds the program, the policy files and the licence. A running container
  has no volume and no state; `nodus-guard` keeps no content
  ([`nodus-guard.md`](nodus-guard.md)).
- Podman or docker keeps the container's log on the host: the lines of `nodus-guard`
  (dates, durations, states, never a content), written as they come.
- The build leaves the base images in the storage of podman or docker on the build
  machine (about 1.3 GB). The build stages and the images of nodus-guard have no name
  after the run: the workflow removes its manifest, prunes the images without a name,
  logs out of ghcr.io and deletes its login file, also after a failure. There is no
  cache of the crates: each build downloads them again.
- A published image stays on ghcr.io under its tag until a maintainer deletes it there.
  The tag `latest` moves only when a run asks for it.

## Metrics

- The container has the metrics of `nodus-guard serve`: `GET /metrics` (OpenMetrics,
  counts and durations, same key) and its log (`podman logs nodus-guard`), see
  [`nodus-guard.md`](nodus-guard.md).
- The workflow shows each step in the run's log: the podman version, the build, the
  output of `--version` and `capabilities` of the image of the runner's architecture,
  and the published name in the run's summary. Only the image of the runner's own
  architecture is started; the run says which other architecture was built but not
  started (no emulation).

## Manual

- [`docs/CONTAINER.md`](../CONTAINER.md) (French: `CONTAINER.fr.md`): get or build the
  image, choose the model server, make the key, start, check, connect the B2 node, start
  at boot, update, stop, publish.
- The comments at the top of `deploy/container/Containerfile` and of the workflow.

## Data management

- The container's log grows without limit with the default `k8s-file` (podman) or
  `json-file` (docker) driver. Set `--log-opt max-size=10m` (docker) or
  `--log-driver journald` (podman), or `log_size_max` in `containers.conf`; with
  journald, journald's retention applies. It holds no content.
- On the runner, the base images stay and a new copy comes with each new base image
  (`--pull=newer`): `podman image prune -a` by hand removes them
  ([`RUNNER.md`](../RUNNER.md)).
- Published images: one per tag, never deduplicated across tags by the workflow (the
  registry shares identical layers). Delete old tags in *Packages → nodus-guard →
  versions*.
- Formats: OCI image and image index (one entry per architecture), Containerfile syntax
  of podman and docker.

## Recommendations and estimates

- Pin a tag (`:0.1.0`), not `latest`, on a family server: an update then happens only
  when the operator chooses it.
- Prefer a model server on the same machine with `--network host`: the content does not
  leave the machine. With a provider on the Internet, use a key of your own with a
  spending limit set at the provider.
- Size (measured in a cloud session, amd64): the image is 48 MB on disk, 12 MB of
  content. The service uses about 2.3 MiB of memory when idle, without a model; the
  model server needs its own memory.
- Build (measured, amd64, 4 cores, crates already downloaded): 41 s. Each build also
  downloads the crates (152 MB unpacked, measured; compressed size not measured), and
  the first one the Rust image (1.2 GB on disk, measured). The cross build for the other
  architecture (Debian cross compiler, then the same compilation) is not measured and
  not yet tried: the first run of the workflow on the runner is its trial. Keep about
  3 GB free on the build machine.
- Network of the service: one request to the model server per content checked, as
  without a container.
