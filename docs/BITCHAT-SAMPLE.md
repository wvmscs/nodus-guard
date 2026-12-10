<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Text sample from public bitchat `geo:` channels (decision D11)

Real chat text for the bench, mostly to measure false positives (safe messages hidden by
mistake). Public messages, given freely by their authors. How to run
it: [`CAPTURE.md`](CAPTURE.md); the notice: [`COLLECTION-NOTICE.md`](COLLECTION-NOTICE.md).

## What bitchat publishes

Checked against the bitchat source on 2026-12-03 (`bitchat/Nostr/NostrProtocol.swift`,
`NostrWireTypes.swift`, `GeoRelayDirectory.swift`).

| Nostr kind | Content | Tags |
| --- | --- | --- |
| 20000 (ephemeral) | A channel message | `g` geohash (2 to 8 characters), `n` nickname (optional), `t`=`teleport` when the sender is not there |
| 20001 (ephemeral) | Presence, every few minutes, empty content | `g` only |

- Each geohash has its own derived key: one author counts once per geohash.
- A channel's relays: the 5 relays closest to the geohash's centre, from the list
  `relays/online_relays_gps.csv` of bitchat's repository (about 340 relays), ties broken
  by host. Default relays (other uses): `relay.damus.io`, `nos.lol`, `relay.primal.net`,
  `offchain.pub`.
- Levels: region (2), province, city (5), neighbourhood (6), block (7), building (8).

## How to find the busiest geohashes

1. Listen to every relay of the list for 48 h, kinds 20000 and 20001, no geohash filter.
2. For each geohash: distinct authors present (20001), distinct authors writing (20000),
   messages, hours with activity. Rank by distinct writing authors, so that one bot cannot
   lead.
3. Keep 3 to 5 geohashes: French first, then other languages; region and city levels.
   Messages marked `teleport` count apart.

## Rules of the collection

1. Text only: no image, no link followed, no file fetched.
2. At capture: keys and nicknames replaced by pseudonyms; personal data masked
   (`guard-engine::personal`).
3. Stored on the lab machine only, not encrypted, 12 months at most; never in Git nor
   in a cloud session; never published as it is.
4. Labels: first by a reference model, then a sample reviewed by a person, with four
   options per category (absent, recognised, present, extreme).
5. A message that looks illegal is deleted at review.
6. A notice states the purpose (research on content screening), the source, the
   pseudonymisation and the retention.
7. **No Tor: an exception to the Tor rule of B2.** The capture tool connects to the
   Nostr relays directly. Reason: it only reads public messages. It sends no message,
   holds no key and has no identity, so Tor would protect no user. It runs on the lab
   machine only, never in a B2 application. This is the only place that states the
   exception.
