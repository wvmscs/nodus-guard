<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard (program)

The content screening service of B2.

## Features

- `nodus-guard screen`: transport T1 (version 1). Milestone 0: no detector yet, so it
  reads the request and fails (status 2, the reason on stderr, never the content); the
  node keeps the content hidden. With no category asked for, it answers `{"findings":[]}`.
- `nodus-guard capabilities`: the capabilities (version 2), empty until detectors exist.
- `nodus-guard schema <dir>`: writes the JSON schemas.

## Used by

B2 nodes (setting `{"kind": "command", "program": "…/nodus-guard", "args": ["screen"]}`).
