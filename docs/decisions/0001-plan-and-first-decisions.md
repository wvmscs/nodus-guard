<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# 0001: Work plan and the owner's first decisions

- Date: 2026-12-01
- Status: `approved` (owner, 2026-12-01, 21:44 Paris: "GO")
- French version: [`0001-plan-and-first-decisions.fr.md`](0001-plan-and-first-decisions.fr.md)

## Context

B2 (NodusRetis) needs a content screening service for the protection of minors (package of
2026-11-30). The phone does not compute: it sends the content to this service. The service
lives in its own repository, next to ouroboros-rs, to share its crates and its agent.

## Decision

1. Rust. A cascade of models; the bench chooses the models before the service grows.
2. Transports in order: T1, T2, T3 (T3 waits for NodusRetis).
3. Owner's answers:

| N° | Question | Answer |
| --- | --- | --- |
| D1 | Repository and self-hosted runner | Repository added; second runner on the lab machine ([`RUNNER.md`](../RUNNER.md)) |
| D2 | Service name in the capabilities | `nodus-guard` |
| D3 | Reuse ouroboros-rs and `b2-guard` through Git at a fixed revision | Yes. nodus-guard is public from the start |
| D4 | Sensitive adult images from public research sets, on the lab machine only | Yes, with the legal notices that establish a research collection |
| D5 | Spending cap of paid providers per campaign | Yes (5 $ monthly, 20 $ central study), adjustable |
| D6 | Signing certificates | Apple: already in place. Windows: later, on request |
| D7 | macOS builds on the owner's Mac, with agreement each time | Yes |
| D8 | ffmpeg in the "full" pack | Yes |
| D9 | Reference machines | The lab machine; a Windows PC and the owner's Mac when allowed |
| D10 | Reports | `#ouroboros-dev`, prefix `[guard]` |
| D11 | Text of public bitchat geohash channels for the test set | Public messages given freely by their authors; stored on the lab machine, not encrypted; how to pick the busiest geohashes: to be proposed |

Other choices of the owner on 2026-12-01: macOS on Apple Silicon only (five targets); a
cloud provider under contract is allowed when the machine is too weak ("light + cloud"
pack); questions with four options (absent and the three grades); open metrics.

## Consequences

- A public repository on a self-hosted runner: no workflow for a fork's PR, and approval
  required for outside collaborators.
- A public repository that depends on private ones (ouroboros-rs, nodus-retis) cannot be
  built by a third party until those crates are published. To settle before the first
  release.
