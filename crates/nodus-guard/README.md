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
- `nodus-guard language`, `translate`, `correct`: language, translation and correction
  of a text (§5.7 of the specification), with the text model. One version 2 request on
  standard input, the answer on output; a failure: status 2, the reason on stderr. The
  prompts are the files `policy/language.txt`, `translate.txt`, `correct.txt` (built in;
  `--language-prompt`, `--translate-prompt`, `--correct-prompt` give others).
- `nodus-guard serve --listen <point>`: transport T2 (version 2, B2 PR 263): HTTP/1 and
  JSON on a Unix socket or an address and port. `GET /v2/capabilities`, `POST
  /v2/screen`, `/v2/language`, `/v2/translate`, `/v2/correct`, `GET /metrics`
  (OpenMetrics). Access key in `B2_AI_KEY` (`Authorization: Bearer`), required on a
  network address unless `--no-key`. `POST /v2/screen` also takes `multipart/form-data`
  (B2 PR 278): the part `request` (JSON) first, then the bytes of the file in the part
  its source `{"part": …}` names; the capabilities say `"multipart": true`. Above
  `--max-parallel` requests at work, a request waits its turn (`--queue` places, first
  come first served, `--queue-wait-s` at most). Errors: 400 `version`, 401 `key`, 413
  `too_large`, 503 `busy` with `retry_after_s` (queue full, or wait too long; computed
  from the queue and the mean duration of a request), 404 `unsupported`. A file by path
  only from this machine (socket, loopback).
- `nodus-guard agent --client <fingerprint>…`: transport T3 (B2 PR 263), the analysis
  node. It drives a B2 node through `b2 mcp --allow-send` (`--b2`, `--b2-dir`), reads
  the private messages `b2-ai/2 {…}` of the listed nodes (`--client`, or
  `--any-client`), puts numbered parts back together, queues the requests as `serve`
  does (one place per B2 node), takes the file a request names
  (`b2_file`), answers through the same service as T2, in parts of at most 255 bytes,
  then erases the request, the answer and the received file from the node (unless
  `--keep-messages`; the file needs B2 0.33 or later). It answers `welcome` to every
  `hello` (`b2-dialog/1`), also of a node not listed, so that the app that accepted its
  invitation stops saying `hello` again and again, and erases every dialogue line
  (unless `--keep-messages`). `welcome` admits to the dialogue only: the requests of a
  node not listed stay ignored.
- `nodus-guard capabilities`: the capabilities (version 2): the categories checked on a
  text, the models, the functions, the languages tried (`--languages`), `remote`. Same
  options as `screen`.
- `nodus-guard schema <dir>`: writes the JSON schemas.

## Used by

B2 nodes (setting `{"kind": "command", "program": "…/nodus-guard", "args": ["screen", "--model-url", "…", "--model", "…"]}`).
