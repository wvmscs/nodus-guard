<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard-capture: tool sheet

Text sample of public bitchat `geo:` channels for the bench (decision D11), on the lab machine
only. Criteria: [`criteria.toml`](criteria.toml).

## Inputs

- Relays: bitchat's relay list (`relays/online_relays_gps.csv` of its repository, or the
  file of `--relays`), plus bitchat's default relays.
- `survey`: every relay of the list and the defaults, kinds 20000 (message) and 20001
  (presence), no geohash filter.
- `capture`: for each geohash of `--geohash` (on the lab machine: the file
  `~/nodus-guard-data/geohashes`, written by the owner after the survey), the 5 relays
  closest to the geohash's centre, ties broken by host, as bitchat picks them; plus the
  defaults. Kind 20000 only, filtered by tag `g`. Each relay starts 60 s in the past.
- Signatures of events are not checked.

## Data kept

- `survey`: `~/nodus-guard-data/bitchat-survey.json`, counts per geohash (writing
  authors, present authors, messages, teleport messages, active hours), rewritten every
  10 minutes; no text, keys hashed in memory only.
- `capture`: `~/nodus-guard-data/bitchat/<geohash>/<yyyy-mm-dd>.jsonl`, one line per new
  message as it arrives (time, geohash, author pseudonym, teleport, masked text); the key
  of the pseudonyms in `<dir>/.salt` (written once); the collection notice next to the
  sample.
- Nicknames are dropped; personal data is masked before writing.

## Metrics

No metrics endpoint. The service log (`journalctl --user -u nodus-guard-capture`) gives
the relays listening, each disconnection with its retry delay, `N messages kept in the last
hour` every hour, and `N old days deleted`. The workflow `Bitchat sample` prints the state
(counts only). `systemctl --user status nodus-guard-capture` says whether it runs.

## Manual

- How to run it on the lab machine: [`docs/CAPTURE.md`](../CAPTURE.md).
- Rules of the collection: [`docs/BITCHAT-SAMPLE.md`](../BITCHAT-SAMPLE.md); notice:
  [`docs/COLLECTION-NOTICE.md`](../COLLECTION-NOTICE.md).
- Program: [`crates/guard-capture/README.md`](../../crates/guard-capture/README.md),
  `nodus-guard-capture --help`; services: `deploy/lab/*.service`.

## Data management

- Retention: `--keep-days` (365); day files older than that are deleted at start, then
  every hour. The survey report has no retention: it stays until deleted by hand.
- Deduplication: a message (event id) is written once while the process runs. The set of
  ids seen is in memory only and is never emptied: after a restart, messages of the last
  60 s may be written twice. No compaction.
- Formats: JSON Lines in UTF-8, one file per geohash and per UTC day; the survey in JSON.
- Stored on the lab machine only, not encrypted; never in Git nor in a
  cloud session.

## Recommendations and estimates

- Run the survey once (48 h), then choose 3 to 5 geohashes; do not capture without a
  geohash list.
- Disk (computed): about 200 bytes per message line; at 1,000 messages a day, 0.2 MB a day,
  about 75 MB a year at most with 365 days kept. The survey's real counts give the rate.
- Network: direct, without Tor (exception: [`BITCHAT-SAMPLE.md`](../BITCHAT-SAMPLE.md),
  rule 7). One WebSocket per relay (about 5 to 25 for the capture, the whole list for the
  survey), text events only, some KB/s at most; reconnection every 5 s to 5 min when a
  relay drops.
- Processor: almost idle (one thread per relay). Memory: a few MB, plus about 50 bytes per
  message seen since start (the deduplication set): about 50 MB after 1 million messages.
  Restart the service from time to time on a busy channel, or bound the set.
