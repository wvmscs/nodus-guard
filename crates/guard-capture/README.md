<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# guard-capture (`nodus-guard-capture`)

Text sample of public bitchat location channels, for the bench (decision D11). Runs on
the lab machine only. How to run it: [`docs/CAPTURE.md`](../../docs/CAPTURE.md).

## Features

- `relays`: bitchat's relay list (`relays/online_relays_gps.csv` of its repository, or a
  file), geohash centres, and the 5 relays closest to a geohash, ties broken by host, as
  bitchat picks them for a channel.
- `nostr`: subscription to kinds 20000 (message) and 20001 (presence), tags `g`, `n`,
  `t=teleport`. Signatures are not checked.
- `listen`: one thread per relay; reconnects (5 s to 5 min); pings a silent relay.
- `survey`: per geohash, distinct writing authors, present authors, messages, teleport
  messages, active hours. Ranked by writing authors. Writes counts only; keys are hashed
  in memory.
- `capture`: messages of the chosen geohashes, once each, into
  `<dir>/<geohash>/<yyyy-mm-dd>.jsonl` (time, geohash, author pseudonym, teleport, text).
  Pseudonym: a keyed hash per geohash (key in `<dir>/.salt`). Nickname dropped; personal
  data masked (`guard-engine::personal`). Days older than `--keep-days` (365) deleted.
  The notice (`docs/COLLECTION-NOTICE.fr.md`) is written next to the sample.

## Used by

The owner, on the lab machine (`deploy/lab/*.service`). The workflow `Bitchat sample` prints the
state (counts only).
