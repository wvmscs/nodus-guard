<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard: tool sheet

The content screening program of B2: a node starts it once per content (`screen`,
transport T1) and reads its findings. `language`, `translate` and `correct` work the same
way, one version 2 request per process, with the text model. `serve` is the same service
running all the time (transport T2, HTTP); `agent` is the same service behind a B2 node
(transport T3, private messages). Criteria: [`criteria.toml`](criteria.toml).

## Inputs

- The content: one request on standard input, sent by the B2 node (message of
  `guard-wire`: version 1 for `screen`, version 2 for `language`, `translate`,
  `correct`; another version is refused with the reason `version`). The node decides which contents it sends, by its own setting
  (`{"kind": "command", …}`); nodus-guard listens to nothing else.
- The settings, on the command line, set by the operator in the node's setting:
  `--model-url` and `--model` (the text model, behind an OpenAI-compatible server),
  `--api-key-env`, `--model-timeout-s` (25), `--policy` (the written policy, default
  `policy/text.txt` built in), `--no-think` with `--no-think-fields` (the fields that turn
  thinking off), `--request-fields` (fields added to every request), `--framing` (the
  texts around a content, default `policy/framing.txt` built in), `--max-text-chars`
  (8000), `--remote` (allows a server outside this
  machine), `--vision-model` (a vision model on the same server, for images) and
  `--image-policy` (default `policy/image.txt` built in; without `--vision-model` it is
  ignored), `--image-types` (the image types given to the vision model, separated by
  commas; default: every image; an image of another type is not sent and stays
  unchecked), `--language-prompt`, `--translate-prompt`, `--correct-prompt` (defaults
  `policy/language.txt`, `translate.txt`, `correct.txt` built in) and `--languages` (the
  languages listed in the capabilities; none by default).
- `serve`: the requests of HTTP clients (B2 nodes) on the listening point `--listen`
  (`unix:/path`, or address and port), with the key of `B2_AI_KEY` when it is set. On a
  point other machines can reach, the service does not start without a key, unless
  `--no-key`. At most `--max-parallel` requests at work (2); the others wait their turn,
  first come first served, in a queue of `--queue` places (8), `--queue-wait-s` at most
  (20); a full queue, a turn expected after that wait, or a longer wait: 503 `busy` with `retry_after_s` = (requests
  waiting + at work) / `--max-parallel` × the mean duration of a request answered 200 (moving
  mean, from the end of the reading of the body; 5 s before the first one), 1 s at least. The key is checked before the queue. The body of a `POST` is
  read only when its place is free; an answer given before the body is read (503, 401)
  is followed by 5 s at most of reading and dropping the rest of the body, so that the
  client gets it. T2 does not know the B2 node of a connection: no
  limit of places per node. 64 connections, 30 s to send a request, heads up to 16 KiB,
  bodies up to 22.3 MiB (a file of 16 MiB in base64). `POST /v2/screen` in
  `multipart/form-data` (B2 PR 278): the part `request` first, then the parts of files
  (8 parts at most). A body that does not follow the format, or whose first part is not
  `request`: 400 `request`.
- `agent`: the events of its B2 node, read through `b2 mcp --allow-send` (`--b2`, the
  program, default `b2`; `--b2-dir`, the node's data folder, default the one of `b2`;
  `b2_events`, 60 s waits, 100 events at a time): private messages starting with `b2-ai/2` from the
  nodes listed with `--client` (or any node with `--any-client`; the others are
  ignored), and the files those nodes send (kept as names for 10 minutes, waited for
  30 s by their request). It also reads the dialogue lines (`b2-dialog/1`, whole or in
  numbered parts, of any node): every `hello` gets `welcome`, also the `hello` of a node
  not listed; every dialogue line and the `welcome` are erased at once (unless
  `--keep-messages`). The app that accepted the invitation of the analysis node says
  `hello` again and again (B2: `HELLO_AGAIN`) until it gets `welcome`, and it ignores a
  refusal of an agent (B2 0.34: `b2_app_node::agent::keep`). Limit: `welcome` admits to the dialogue only. The admin of a node
  not listed can choose the analysis node in the screening settings; its requests are
  then ignored, the node waits until its `timeout_s` (120 s by default in B2 0.34: `b2_guard` `default_agent_timeout`) and the content
  stays hidden ("not analysed"). Requests up to 64 KiB (numbered parts and pieces alike; a longer one is dropped),
  parts and file names kept 10 minutes at most (checked at each event and at least once
  a minute); at most
  `--max-parallel` at work, the others in the queue of `--queue` places (one per B2
  node) for `--queue-wait-s` at most, and 16 read at once; beyond, `busy`.
- The file of a content (image): with `screen`, the path given by the node (`file`,
  `mime`). With `serve`: the file itself, as bytes in a part (`source: part`) or in
  base64 (`source: data`), or its path only
  when the listening point is local (Unix socket, loopback); Blossom and B2 files are
  not read (their categories stay unchecked). When the node gives the file's SHA-256, a
  file that differs is not checked; the size of a part must be the `size` announced. It is read only when a vision model is set and its media type is `image/…`,
  at most 16 MiB, into memory; sound and video are not read. An image of a type not in
  `--image-types` is read too, then dropped without a call to the model.

## Data kept

Nothing (rule 5 of [`AGENTS.md`](../../AGENTS.md)): no file, no cache, no log of the text,
the file or the requesting node. An image is read into memory, sent with the request's text
(as its caption) to the model server (on another machine only with `--remote`), and
dropped when the process ends. The findings go to standard output, a failure's reason
(never the content) to standard error, and the process ends. `schema <dir>` writes the
JSON schemas only when asked. `serve` keeps in memory only counts and durations per
operation and status (for `/metrics`) and the mean duration of a request (for
`retry_after_s`), until it stops, and a ticket per request in the queue while it waits; each request is dropped once
answered. With a Unix socket, the socket file stays at its path and is replaced at the
next start. `agent` keeps in memory the parts of unfinished requests and the names of
received files, 10 minutes at most, and the last event number, until it stops. A
request in the queue keeps its B2 node's fingerprint in memory while it waits
(`--queue-wait-s` at most), never in the journal. Once a
request is answered, it erases the request's and the answer's messages from the B2 node
(`b2_delete_messages`; `--keep-messages` keeps them, for trials); it erases too the
`b2-ai/2` messages of a node not listed, of an unknown type, and the parts dropped after
10 minutes. It erases every dialogue line (`b2-dialog/1`, of any node) and the
`welcome` it sends, and keeps the parts of an unfinished dialogue line in memory 10
minutes at most. It deletes each received file from the B2 node's files folder once read
(`b2_delete_files`, B2 0.33 or later).

## Metrics

`serve`: `GET /metrics` (OpenMetrics, behind the key): `nodus_guard_requests_total` per
operation and HTTP status, `nodus_guard_request_seconds_total` per operation,
`nodus_guard_working` (requests at work), `nodus_guard_waiting` (requests in the
queue). The durations (`nodus_guard_request_seconds_total`, journal) include the wait in
the queue. The journal (standard error) has one line per
request, refused ones included: operation (`other` when unknown), status, duration; and
for a 500, the reason of the model's failure. Never a content, a key or a client address.

`agent`: the journal has one line at the start, one per request (operation, status,
duration), and one for each of these cases, without content or fingerprint: a request
of a node not listed, a message of unknown type, an answer not sent, messages not
erased (with the cause given by `b2 mcp`), a `welcome` sent (`dialogue hello, welcome
sent`), a `welcome` not sent (`welcome not sent`, with the cause). A dialogue line that
is not a `hello` is erased without a journal line. The standard error of `b2 mcp` goes to the
same journal: it is the B2 node's own log, outside nodus-guard (see the NodusRetis
documentation). No `/metrics` yet.

Version 1 (T1) exposes no metrics: the node sees the exit status (0: findings, 2: not
analysed, the content stays hidden) and the duration. `language`, `translate` and
`correct` exit with 0 (answer on standard output), 2 (no answer: model failed or answered
badly, wrong version, text empty or longer than `--max-text-chars` (8,000 by default);
the reason on standard error) or 1 (wrong settings, such as no `--model-url`/`--model`, or
a request over 256 KiB, or over 6 bytes a character of `--max-text-chars` plus 64 KiB when
that is larger). `nodus-guard capabilities` says
what is checked; it does not list the types of `--image-types`. An image dropped by that
setting shows only as `unchecked` in the answer, with no journal line and no counter. Planned at milestone J4: OTLP export and more measures (durations per
cascade step, load, memory, cloud calls and cost; never a content), see
[`docs/ARCHITECTURE.md`](../ARCHITECTURE.md).

## Manual

- [`crates/nodus-guard/README.md`](../../crates/nodus-guard/README.md) and
  `nodus-guard --help`.
- Try it with a B2 node: [`docs/TRY.md`](../TRY.md) (§5 for `serve`, §6 for `agent`); self-hosted runner:
  [`docs/RUNNER.md`](../RUNNER.md).
- `agent` runs until stopped, or until `b2 mcp` stops (an error: let systemd restart
  it). User services on Linux, with its B2 node and the update of b2:
  [`docs/AGENT-SERVICE.md`](../AGENT-SERVICE.md) (`deploy/agent/`). To check it works: from a listed node, set the analysis node in the screening
  settings; the app shows its capabilities. When an app accepts the invitation of the
  analysis node, the journal says `dialogue hello, welcome sent`.
- `serve` runs until stopped (Ctrl-C, or `SIGTERM` from systemd). To check it works:
  `curl --unix-socket <path> -H "Authorization: Bearer $B2_AI_KEY" http://x/v2/capabilities`
  (or `curl http://<address>:<port>/v2/capabilities …`).
- Messages and their schemas: [`schema/`](../../schema).

## Data management

- `check`, `screen`, `language`, `translate`, `correct` and `serve` keep no data: there is
  nothing to keep, purge, deduplicate or compact.
- `agent` keeps, in memory only, the parts of a request not yet complete and the names of
  the files announced by a node. Both expire after 10 minutes, checked at every loop (at
  most every 60 s). Nothing goes to disk.
- `agent` erases from the B2 node the private messages of each request and of its answer
  (`b2_delete_messages`), also the messages of nodes that are not listed and of expired
  requests, and every dialogue line (`b2-dialog/1`) with the `welcome` it sends, for all
  nodes. `--keep-messages` turns this off, for a test only.
- `agent` deletes from the B2 node's files folder each file a listed node sent (up to
  1 MiB) as soon as it has read it (`b2_delete_files`). `--keep-messages` turns this off
  too. A file that no request names, or a file of a node not listed, is not deleted. A B2 node older than 0.33 has no `b2_delete_files`: the files stay, and
  the journal says "files not deleted".
- Formats of what the program exchanges: JSON messages of `guard-wire`, described by the
  JSON schemas of `schema/` (checked by a test of `guard-wire`); T3 lines follow
  `b2-ai/2` of B2.

## Recommendations and estimates

- `serve`: prefer a Unix socket on the node's computer; on the network, a long random
  `B2_AI_KEY` (never `--no-key` outside a trial). Memory (measured, see below): about
  5 MiB idle; with files of 16 MiB at work, about 40 MiB per file sent as bytes
  (`multipart`) and about 80 MiB per file in base64 (`data`); at most `--max-parallel`
  files at once, as the body of a request in the queue is not read yet; plus 16 KiB per
  open connection (64 at most); one thread per connection. Network: each request brings
  its body (a few KB for a text, up to 16 MiB with a file as bytes, 22.3 MiB in base64)
  and gets a few KB back. A setting changes at the next start;
  restarting takes about a second, the models stay loaded in Ollama.
- `agent`: run it on the machine of the models, with a B2 node of its own. List each
  client node (`--client`); `--any-client` lets any B2 node use the models. Memory
  (computed): a few MB, plus 64 KiB per unfinished request and about 4 times each file
  read: a request waiting in the queue holds its file too, so up to 16 files at once
  (a file received in a private B2 conversation is 1 MiB at most: NodusRetis
  `docs/mcp/interface.md` §8.5; so about 64 MiB at most, computed). Network: B2 messages of 255 bytes at most,
  about 1 per 200 bytes of request or answer, and the file through B2. Dialogue: one
  `welcome` (one B2 message of 31 bytes) and one `b2_delete_messages` call per `hello`,
  usually once per app that accepts the invitation, listed or not. An app whose
  `welcome` was not sent says `hello` again at each `HELLO_AGAIN` of B2 (60 s in B2
  0.34) until one is sent. Processor: one call of `b2_events` per minute when idle.
- Keep `--model-timeout-s` under the node's `timeout_s`; a timeout means "not analysed".
- Keep `--queue-wait-s` under the node's wait minus the duration of one request (for
  example 20 s with images of about 6 s and a node that waits 30 s); else a request
  served late is worked on for a node that has stopped waiting.
- Run the model on the same machine; `--remote` sends the content away.
- Disk: the program itself, a few MB; nothing grows.
- Network: none without a model; with a local model, one HTTP call to the loopback per
  content, a few KB; with an image of a type given to the vision model, one more call carrying the caption and the image in
  base64 (its size plus a third).
- Processor and memory: the program, some MB and some milliseconds per content (rules
  only); the model server carries the load: a model like Qwen 3.5 needs several GB of
  memory (GPU or main memory) and about one to some seconds per short text on the lab machine
  (estimated from the model trials, not a load test; load tests come at milestone J4).
  An image with Gemma 4 on the lab machine: about 4 to 6 s, 13 s for the first one (the model
  loads); text and image models together need both in GPU memory.
- Language, translation, correction: one call to the text model each; a translation
  without `from` makes two (the language first, as small models often give the target
  as the source), none when the text is already in the target language, texts of `--max-text-chars`
  characters at most (8,000 by default).
  Network (computed): the prompt (about 1 KB) plus the text, and back an answer about as
  long as the text: up to about 25 KB each way for 8,000 Latin characters, about 50 KB
  in Arabic or Cyrillic (2 bytes a character). Memory (computed): the request is read
  whole, at most 256 KiB, so the program stays under a few MB. Time: the model writes
  the whole answer, so a translation or a correction takes about as long as writing the
  text (on the lab machine with Qwen 3.5: see the measures of the model trial, workflow `Model
  trial`); allow a longer `--model-timeout-s` for long texts.
- Images: use `--vision-model gemma4` (the best of six models tried on the lab machine).
  Set `--image-types` to the types your vision model reads, and check it again when you
  change the model. The text
  call and the image call run one after the other, each within `--model-timeout-s`: set
  the node's `timeout_s` to at least twice `--model-timeout-s` (60 s with the default).
- Memory with an image, `serve` (measured 2026-12-11 in a Linux cloud session, release
  build, `--max-parallel 2`, peak resident memory `VmHWM` of `/proc/<pid>/status`,
  random files of 16 MiB of type `image/png`, a fake OpenAI-compatible server that reads
  the request and answers after 1 s, so the requests overlap; no real model):

  | Requests at once | Before (base64, main f6264f7) | Base64 (`data`) | Bytes (`multipart`) |
  | --- | --- | --- | --- |
  | 1 | 149 MiB | 85 MiB | 42 MiB |
  | 2 | 293 MiB | 165 MiB | 80 MiB |

  With bytes: the body (16 MiB), the decoded copy is not made, and the base64 of the
  model request (21.3 MiB). With base64: the body, the request read (21.3 MiB each), the
  decoded file for the SHA-256 (16 MiB) and the model request. Three files as bytes at
  once: the three were answered, the third after its turn in the queue, with the same
  peak (80 MiB).
