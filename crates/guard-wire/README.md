<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# guard-wire

Messages between a B2 node and nodus-guard, with their JSON schemas (`schema/`).

## Features

- `Category` (the ten keys of `b2-guard`; an unknown key is refused), `Grade`
  (`recognised`, `ordinary`, `explicit`).
- `v1`: what B2 sends today (PR 193): `Request` (`parse` refuses another version),
  `Answer`, `Finding`.
- `v2`: the unified interface: `Capabilities` (with `remote`), `ScreenRequest` (`validate`:
  version, at most 10 context messages; `from_v1`), `MediaRef` and `Source` (`path`,
  `data`, `blossom`), `ScreenAnswer` with `Status` (`analysed`, `failed`, `busy`), scored
  `Finding`s and `unchecked`; `to_v1` refuses an answer with unchecked categories or not
  analysed (`NotChecked`), so that version 1 never reads "nothing found" by mistake.
  Language, translation, correction (`Doubt`), `ErrorBody`.
- `schemas()`: every schema by file name. A test checks `schema/`; to write it again:
  `NODUS_GUARD_WRITE_SCHEMA=1 cargo test -p guard-wire`.

## Used by

`nodus-guard`.
