<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# cargo xtask: tool sheet

The qualification of the repository: `doctor`, `qualif test` (T0), `qualif build`
(release builds), `tools` (the tool sheets). Criteria: [`criteria.toml`](criteria.toml).

## Inputs

The repository it lives in, found from its own place (`xtask/`). `qualif build` takes the
targets from `--targets` (default `linux,windows`). `tools` reads
`docs/tools/criteria.toml` and `docs/tools/registry.toml`. The tests of T0 also read
`.github/workflows/*.yml`: each workflow must run on the self-hosted runner and start by
hand only, and each job of a heavy workflow must take the lab lock for its whole
`timeout-minutes` (`READ_ONLY_WORKFLOWS` lists the workflows without it). The workflow `Qualification` on the lab runner runs `qualif test` when it is
started by hand, once a pull request is complete. Its inputs: `ref` (the commit or branch
to qualify) and `build` (targets; when it is not empty, `qualif build` also runs).

## Data kept

`qualif build` writes the binaries into `dist/<target>/` and their sums into
`dist/SHA256SUMS`, at each run; lines of targets not built in that run stay. Cargo keeps
its build cache in `target/`. The other commands write nothing. When `build` is set, the
workflow `Qualification` uploads `dist/` as a GitHub artefact, kept 14 days.

## Metrics

Each step prints its name, its result (`ok` or `FAILED`) and its duration in seconds;
`qualif build` prints the size of each binary in MiB and the tools' versions. The exit
status is 0 when all is green. The logs of the workflow `Qualification` keep them on GitHub.

## Manual

Commands: [`AGENTS.md`](../../AGENTS.md) (Commands) and `cargo xtask --help`. Tools to
install: `cargo xtask doctor`. Tool sheets: [`README.md`](README.md).

## Data management

GitHub deletes the `dist/` artefact of the workflow after 14 days.
`dist/` and `target/` are not in Git and are never purged by xtask: delete `dist/` before
a release build to start clean, and run `cargo clean` when `target/` is too large. Formats:
binaries of each target, `SHA256SUMS` in the format of `sha256sum`.

## Recommendations and estimates

Run `qualif test` before asking for a merge; on the lab runner it is the gate. Estimates
(seen in cloud sessions, 2026-11): `target/` grows to several GB for a full T0 (about 5 to 10 GB
with clippy and tests); a release build of one target takes some minutes and several GB of
memory with thin LTO; the network is used only to download crates the first time.
