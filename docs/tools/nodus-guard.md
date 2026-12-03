<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard: tool sheet

The content screening program of B2: a node starts it once per content (`screen`,
transport T1) and reads its findings. Criteria: [`criteria.toml`](criteria.toml).

## Inputs

- The content: one request on standard input, sent by the B2 node (message of
  `guard-wire`, version 1). The node decides which contents it sends, by its own setting
  (`{"kind": "command", …}`); nodus-guard listens to nothing else.
- The settings, on the command line, set by the operator in the node's setting:
  `--model-url` and `--model` (the text model, behind an OpenAI-compatible server),
  `--api-key-env`, `--model-timeout-s` (25), `--policy` (the written policy, default
  `policy/text.txt` built in), `--no-think`, `--remote` (allows a server outside this
  machine).

## Data kept

Nothing (rule 5 of [`AGENTS.md`](../../AGENTS.md)): no file, no cache, no log of the text,
the file or the requesting node. The findings go to standard output, a failure's reason
(never the content) to standard error, and the process ends. `schema <dir>` writes the
JSON schemas only when asked.

## Metrics

Version 1 (T1) exposes no metrics: the node sees the exit status (0: findings, 2: not
analysed, the content stays hidden) and the duration. `nodus-guard capabilities` says
what is checked. Planned at milestone J4: `GET /metrics` in OpenMetrics format and OTLP
export (counts, durations per cascade step, load, memory, cloud calls and cost; never a
content), see [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md).

## Manual

- [`crates/nodus-guard/README.md`](../../crates/nodus-guard/README.md) and
  `nodus-guard --help`.
- Try it with a B2 node: [`docs/TRY.md`](../TRY.md); hiha: [`docs/HIHA.md`](../HIHA.md).
- Messages and their schemas: [`schema/`](../../schema).

## Data management

Not applicable: the program keeps no data, so there is nothing to keep, purge, deduplicate
or compact. Formats of what it exchanges: JSON messages of `guard-wire`, described by the
JSON schemas of `schema/` (checked by a test of `guard-wire`).

## Recommendations and estimates

- Keep `--model-timeout-s` under the node's `timeout_s`; a timeout means "not analysed".
- Run the model on the same machine; `--remote` sends the content away.
- Disk: the program itself, a few MB; nothing grows.
- Network: none without a model; with a local model, one HTTP call to the loopback per
  content, a few KB.
- Processor and memory: the program, some MB and some milliseconds per content (rules
  only); the model server carries the load: a model like Qwen 3.5 needs several GB of
  memory (GPU or main memory) and about one to some seconds per short text on hiha
  (estimated from the model trials, not a load test; load tests come at milestone J4).
