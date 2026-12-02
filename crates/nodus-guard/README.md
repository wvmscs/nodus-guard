<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard (program)

The content screening service of B2.

## Features

- `nodus-guard screen`: transport T1 (version 1), through the cascade of `guard-engine`.
  It answers only when every category asked for was checked; otherwise it fails (status
  2, the reason on stderr, never the content), and the node keeps the content hidden.
  Checked today: personal data in a text.
- `nodus-guard capabilities`: the capabilities (version 2): the categories checked on a
  text.
- `nodus-guard schema <dir>`: writes the JSON schemas.

## Used by

B2 nodes (setting `{"kind": "command", "program": "…/nodus-guard", "args": ["screen"]}`).
