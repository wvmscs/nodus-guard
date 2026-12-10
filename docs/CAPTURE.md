<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# bitchat sample on the lab machine: how to run it

French version: [`CAPTURE.fr.md`](CAPTURE.fr.md). Rules of the collection:
[`BITCHAT-SAMPLE.md`](BITCHAT-SAMPLE.md). Notice: [`COLLECTION-NOTICE.md`](COLLECTION-NOTICE.md).

Two steps:

1. **Survey** (48 h): the program listens to every relay of bitchat and counts, for each
   geohash, the authors and the messages. It writes no text.
2. **Capture** (continuous): the program keeps the messages of the chosen geohashes, with
   pseudonyms and personal data masked. Days older than 12 months are deleted.

Everything is in `~/nodus-guard-data/` on the lab machine.

## Step 1: start the survey

1. Connect to the lab machine as the runner's user: `ssh <user>@<machine>`.
2. Update the repository: `cd nodus-guard`, `git checkout main`, `git pull`.
3. Install the program: `cargo install --path crates/guard-capture --locked`.
4. Install the services:

   ```sh
   mkdir -p ~/.config/systemd/user
   cp deploy/lab/nodus-guard-*.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   ```

5. Start the survey: `systemctl --user start nodus-guard-survey`.
6. Check: `systemctl --user status nodus-guard-survey`. Expected: `active (running)`.

The survey stops by itself after 48 h. The ranking is in
`~/nodus-guard-data/bitchat-survey.json`; the workflow `Bitchat sample` prints it (counts
only).

## Step 2: start the capture

1. Write the chosen geohashes:

   ```sh
   echo 'GEOHASHES=--geohash u09tv --geohash u0' > ~/nodus-guard-data/geohashes
   ```

2. Start the capture, also after each restart of the machine:
   `systemctl --user enable --now nodus-guard-capture`.
3. Check: `systemctl --user status nodus-guard-capture`. Expected: `active (running)`.

The messages are in `~/nodus-guard-data/bitchat/<geohash>/<date>.jsonl`.

## Stop

`systemctl --user disable --now nodus-guard-capture`.
