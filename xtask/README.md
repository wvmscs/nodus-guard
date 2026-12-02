<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# xtask

Qualification of nodus-guard: `cargo xtask doctor`, `cargo xtask qualif test` (T0: reuse,
fmt, clippy, tests), `cargo xtask qualif build --targets linux,windows` (release builds of
`nodus-guard` into `dist/`, cross-compiled with `cargo zigbuild` on hiha; macOS on the
owner's Mac only). A test checks that every workflow runs on the hiha runner.
