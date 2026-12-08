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
  Checked today, in a text: personal data (rules); with `--model-url` and `--model`, the
  ten categories by a text model behind an OpenAI-compatible server. A server outside
  this machine needs `--remote`. With `--vision-model`, images too (sound and video:
not yet). How to try it: [`docs/TRY.md`](../../docs/TRY.md).
- `nodus-guard capabilities`: the capabilities (version 2): the categories checked on a
  text, the model, `remote`. Same options as `screen`.
- `nodus-guard schema <dir>`: writes the JSON schemas.

## Used by

B2 nodes (setting `{"kind": "command", "program": "…/nodus-guard", "args": ["screen", "--model-url", "…", "--model", "…"]}`).
