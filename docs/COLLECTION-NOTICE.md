<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Research collection "bitchat-geohash": notice

French version (the one written next to the collection): `COLLECTION-NOTICE.fr.md`.

## Nature and purpose

This collection serves **research only**: measuring how right content screening models
for the protection of minors are (nodus-guard, https://github.com/wvmscs/nodus-guard),
mostly how many ordinary messages they hide by mistake. It serves no decision about a
person, no profiling, no advertising.

## Controller

William VITAL (France), author of nodus-guard. Contact: an issue on the repository above,
or a message to its author.

## Source

Public messages of bitchat's location channels ("geohash"), broadcast by their authors to
everyone on public Nostr relays. Only the text is read. No image is taken, no link is
followed, no account is contacted.

## What is kept

- The date and geohash of the message.
- A pseudonym of the author, computed with a secret key, different in each geohash. The
  author's public key is not kept.
- The text, with personal data masked at capture (telephone, e-mail, position, link to a
  map).

The author's nickname is not kept.

## Framework

- Text and data mining for research (French Intellectual Property Code, articles
  L. 122-5-3 and R. 122-28 ff.; Directive (EU) 2019/790, articles 3 and 4).
- Processing for scientific research, pseudonymised at capture and minimised
  (Regulation (EU) 2016/679, article 89).

## Retention and access

- On one machine of the project (hiha) only. Never in a Git repository, never in an online
  service, never published as it is.
- 12 months at most: older days are deleted automatically.
- A message that looks illegal is deleted at review.
- Only figures (error rates, durations) are published.

## Withdrawal

An author may ask for their messages to be withdrawn, giving the geohash and the date. The
matching messages are deleted.
