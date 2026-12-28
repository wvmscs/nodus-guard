<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# xtask

Qualification of nodus-guard: `cargo xtask doctor`, `cargo xtask qualif test` (T0: reuse,
fmt, clippy, tests), `cargo xtask qualif build --targets linux,windows` (release builds of
`nodus-guard` into `dist/`, cross-compiled with `cargo zigbuild` on the lab runner; macOS on the
owner's Mac only). Tests check that every workflow runs on the self-hosted runner and is started by hand only, and that every heavy job takes the lab lock for its whole time limit.

`cargo xtask tools` checks that every durable tool has a complete tool sheet: it reads
`docs/tools/criteria.toml` (what a durable tool is, the six sections, how much each must
say) and `docs/tools/registry.toml` (which sheet covers which tool; throwaway tools with an
end date). A test runs the same check in T0. See
[`docs/tools/README.md`](../docs/tools/README.md).
