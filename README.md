<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard

Content screening service for [B2 (NodusRetis)](https://github.com/wvmscs/nodus-retis):
protection of minors. A B2 node sends a content (text, image, sound, video); nodus-guard
states what it finds, by category and grade. The node alone decides, with the grid of the
user's profile. French version: [`README.fr.md`](README.fr.md).

**State: milestone 1 (in progress).** The text of a message is checked for the ten
categories by a text model on your machine (Ollama, llama-server…); personal data also by
rules, without a model. Images are checked by a vision model (`--vision-model`). Sound and
video are not checked yet: `nodus-guard screen` fails on purpose,
so a node keeps them hidden. To try it: [`docs/TRY.md`](docs/TRY.md). To run it in a
container (podman, docker): [`docs/CONTAINER.md`](docs/CONTAINER.md).

## What it will do

- Ten categories (nudity, explicit sexual content, violence, hate, harassment and
  solicitation of a minor, self-harm, drugs, weapons, gambling, personal data), each with
  a grade: `recognised` (art, school, medicine, information), `ordinary`, `explicit`.
- Three transports with the same JSON messages: T1 (a program the node starts), T2 (HTTP
  on a listening point), T3 (the B2 network, end-to-end encrypted).
- A cascade of models: fast filters first, a guard model with a written policy for the
  doubtful cases; a cloud provider under contract when the machine is too weak, chosen by
  the operator.
- An evaluation bench, run again periodically, to choose the models.
- Installers for people who are not computer specialists: Linux, Windows, macOS (Apple
  Silicon).

Nothing of the content is kept: no disk, no cache, no log of the content.

## Commands

```sh
cargo xtask doctor                       # missing tools
cargo xtask qualif test                  # T0 (the CI checks, on the lab runner)
cargo run -p nodus-guard -- capabilities # what the service can do (JSON, version 2)
cargo run -p nodus-guard -- schema schema/
```

## Layout

| Path | Content |
| --- | --- |
| [`crates/guard-wire`](crates/guard-wire) | Messages B2 ↔ nodus-guard, versions 1 and 2 |
| [`crates/guard-engine`](crates/guard-engine) | The screening cascade |
| [`crates/nodus-guard`](crates/nodus-guard) | The service (`nodus-guard` program) |
| [`crates/guard-capture`](crates/guard-capture) | Text sample of bitchat, on the lab machine (`nodus-guard-capture`) |
| [`schema/`](schema) | JSON schema of every message (checked by a test) |
| [`xtask`](xtask) | Qualification (T0) and release builds |
| [`docs/`](docs) | Architecture, plan, decisions, self-hosted runner |

Licence: GPL-3.0-or-later.
