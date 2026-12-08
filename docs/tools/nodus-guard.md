<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard: tool sheet

The content screening program of B2: a node starts it once per content (`screen`,
transport T1) and reads its findings. `language`, `translate` and `correct` work the same
way, one version 2 request per process, with the text model. `serve` is the same service
running all the time (transport T2, HTTP). Criteria: [`criteria.toml`](criteria.toml).

## Inputs

- The content: one request on standard input, sent by the B2 node (message of
  `guard-wire`: version 1 for `screen`, version 2 for `language`, `translate`,
  `correct`; another version is refused with the reason `version`). The node decides which contents it sends, by its own setting
  (`{"kind": "command", …}`); nodus-guard listens to nothing else.
- The settings, on the command line, set by the operator in the node's setting:
  `--model-url` and `--model` (the text model, behind an OpenAI-compatible server),
  `--api-key-env`, `--model-timeout-s` (25), `--policy` (the written policy, default
  `policy/text.txt` built in), `--no-think`, `--remote` (allows a server outside this
  machine), `--vision-model` (a vision model on the same server, for images) and
  `--image-policy` (default `policy/image.txt` built in; without `--vision-model` it is
  ignored), `--language-prompt`, `--translate-prompt`, `--correct-prompt` (defaults
  `policy/language.txt`, `translate.txt`, `correct.txt` built in) and `--languages` (the
  languages listed in the capabilities, default `fr,en,de,es,it,pt,ar`).
- `serve`: the requests of HTTP clients (B2 nodes) on the listening point `--listen`
  (`unix:/path`, or address and port), with the key of `B2_AI_KEY` when it is set. On a
  point other machines can reach, the service does not start without a key, unless
  `--no-key`. At most `--max-parallel` requests at work (2): the body of a `POST` is read
  only when its place is free, else 503 at once. 64 connections, 30 s to send a request,
  heads up to 16 KiB, bodies up to 22.3 MiB (a file of 16 MiB in base64).
- The file of a content (image): with `screen`, the path given by the node (`file`,
  `mime`). With `serve`: the file itself in base64 (`source: data`), or its path only
  when the listening point is local (Unix socket, loopback); Blossom and B2 files are
  not read (their categories stay unchecked). When the node gives the file's SHA-256, a
  file that differs is not checked. It is read only when a vision model is set and its media type is `image/…`,
  at most 16 MiB, into memory; sound and video are not read.

## Data kept

Nothing (rule 5 of [`AGENTS.md`](../../AGENTS.md)): no file, no cache, no log of the text,
the file or the requesting node. An image is read into memory, sent with the request's text
(as its caption) to the model server (on another machine only with `--remote`), and
dropped when the process ends. The findings go to standard output, a failure's reason
(never the content) to standard error, and the process ends. `schema <dir>` writes the
JSON schemas only when asked. `serve` keeps in memory only counts and durations per
operation and status (for `/metrics`), until it stops; each request is dropped once
answered. With a Unix socket, the socket file stays at its path and is replaced at the
next start.

## Metrics

`serve`: `GET /metrics` (OpenMetrics, behind the key): `nodus_guard_requests_total` per
operation and HTTP status, `nodus_guard_request_seconds_total` per operation,
`nodus_guard_working` (requests at work). The journal (standard error) has one line per
request, refused ones included: operation (`other` when unknown), status, duration; and
for a 500, the reason of the model's failure. Never a content, a key or a client address.

Version 1 (T1) exposes no metrics: the node sees the exit status (0: findings, 2: not
analysed, the content stays hidden) and the duration. `language`, `translate` and
`correct` exit with 0 (answer on standard output), 2 (no answer: model failed or answered
badly, wrong version, text empty or longer than 8,000 characters; the reason on standard
error) or 1 (wrong settings, such as no `--model-url`/`--model`, or a request over
256 KiB). `nodus-guard capabilities` says
what is checked. Planned at milestone J4: OTLP export and more measures (durations per
cascade step, load, memory, cloud calls and cost; never a content), see
[`docs/ARCHITECTURE.md`](../ARCHITECTURE.md).

## Manual

- [`crates/nodus-guard/README.md`](../../crates/nodus-guard/README.md) and
  `nodus-guard --help`.
- Try it with a B2 node: [`docs/TRY.md`](../TRY.md) (§5 for `serve`); hiha:
  [`docs/HIHA.md`](../HIHA.md).
- `serve` runs until stopped (Ctrl-C, or `SIGTERM` from systemd). To check it works:
  `curl --unix-socket <path> -H "Authorization: Bearer $B2_AI_KEY" http://x/v2/capabilities`
  (or `curl http://<address>:<port>/v2/capabilities …`).
- Messages and their schemas: [`schema/`](../../schema).

## Data management

Not applicable: the program keeps no data, so there is nothing to keep, purge, deduplicate
or compact. Formats of what it exchanges: JSON messages of `guard-wire`, described by the
JSON schemas of `schema/` (checked by a test of `guard-wire`).

## Recommendations and estimates

- `serve`: prefer a Unix socket on the node's computer; on the network, a long random
  `B2_AI_KEY` (never `--no-key` outside a trial). Memory (computed): a few MB, plus about
  4 times each file at work (at most `--max-parallel` at once, so about 140 MiB for two
  files of 16 MiB), plus 16 KiB per open connection (64 at most); one thread per
  connection. Network: each request brings its body (a few KB for a text, up to
  22.3 MiB with a file in base64) and gets a few KB back. A setting changes at the next start;
  restarting takes about a second, the models stay loaded in Ollama.
- Keep `--model-timeout-s` under the node's `timeout_s`; a timeout means "not analysed".
- Run the model on the same machine; `--remote` sends the content away.
- Disk: the program itself, a few MB; nothing grows.
- Network: none without a model; with a local model, one HTTP call to the loopback per
  content, a few KB; with an image, one more call carrying the caption and the image in
  base64 (its size plus a third).
- Processor and memory: the program, some MB and some milliseconds per content (rules
  only); the model server carries the load: a model like Qwen 3.5 needs several GB of
  memory (GPU or main memory) and about one to some seconds per short text on hiha
  (estimated from the model trials, not a load test; load tests come at milestone J4).
  An image with Gemma 4 on hiha: about 4 to 6 s, 13 s for the first one (the model
  loads); text and image models together need both in GPU memory.
- Language, translation, correction: one call to the text model each; a translation
  without `from` makes two (the language first, as small models often give the target
  as the source), none when the text is already in the target language, texts of 8,000 characters at most.
  Network (computed): the prompt (about 1 KB) plus the text, and back an answer about as
  long as the text: up to about 25 KB each way for 8,000 Latin characters, about 50 KB
  in Arabic or Cyrillic (2 bytes a character). Memory (computed): the request is read
  whole, at most 256 KiB, so the program stays under a few MB. Time: the model writes
  the whole answer, so a translation or a correction takes about as long as writing the
  text (on hiha with Qwen 3.5: see the measures of the model trial, workflow `Model
  trial`); allow a longer `--model-timeout-s` for long texts.
- Images: use `--vision-model gemma4` (the best of six models tried on hiha). The text
  call and the image call run one after the other, each within `--model-timeout-s`: set
  the node's `timeout_s` to at least twice `--model-timeout-s` (60 s with the default).
- Memory with an image (computed): about 4 times the file's size at the peak (the file,
  its base64 copy, the request body), so up to about 70 MiB for a file of 16 MiB.
