<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Architecture and plan

The full work plan (in French) is the owner's document
[nodus-guard : plan de travail](https://claude.ai/artifact/RWAoaRWuWW4Dt51UuKQTYY). This
page keeps what the code follows. Decisions: [`decisions/`](decisions).

## Role

A B2 node decrypts a message, then asks nodus-guard what the content holds. nodus-guard
answers with findings (category, grade, score) or says what it could not check. The node
applies the grid of the profile (moderated, minor under 13, minor 13 to 17) and decides.
nodus-guard never knows the user, the profile, the age or the correspondent.

## Analysis: a cascade (to be confirmed by the bench)

1. **Fast filters**: rules without AI (personal data, betting links), a small image
   classifier (ONNX), a small multilingual text classifier. They answer when they are sure.
2. **Guard model** with a written policy (first candidate: Shieldstral 1.0): only the
   doubtful cases and the grades that need judgement (`recognised` against `ordinary`).
3. **Cloud provider under contract**, chosen by the operator when the machine is too weak
   for the guard; the capabilities then say `"remote": true`.

Sound: speech to text (Whisper), then the text chain. Video: one key frame every 2 to 5 s
and the sound track (ffmpeg, "full" pack only).

## Crates

| Crate | Role |
| --- | --- |
| `guard-wire` | Messages versions 1 and 2, JSON schemas |
| `guard-engine` | The cascade: detectors, findings, what was checked; personal data without a model |
| `nodus-guard` | The program: `screen` (T1), later `serve` (T2) and the B2 node (T3) |
| `xtask` | T0, release builds |

To come: model detectors in `guard-engine`, `guard-eval` (bench: recipes, test sets,
measures, the central study file), the setup page and installers. Reused from
ouroboros-rs through Git at a fixed revision: `ouro-llm` (providers), `ouro-contracts`,
`ouro-core` (`Spend::check`), `ouro-channels` and `ouro-mcp` (B2 network, T3).

## Milestones

| | Milestone | Done when |
| --- | --- | --- |
| J0 | Foundations: workspace, rules, T0 on the lab runner, messages and schemas; engines cross-compiled | T0 green on the lab runner; llama.cpp and ONNX Runtime built for Linux and Windows |
| J1 | Minimal service on T1 | A B2 node (PR 193) hides and shows by our findings |
| J2 | Bench v0, text | First compared report; text chain chosen |
| J3 | Image | Image chain chosen |
| J4 | Service on T2, open metrics | Load tests of §6.3; "nothing kept" test |
| J5 | Sound and video | 20 s and 60 s per minute measured |
| J6 | Installers | One install by a non-specialist on each system |
| J7 | T3 and central study | Analysis node on the B2 network; signed measures file |

## Open metrics (J4)

`GET /metrics` in OpenMetrics format on the T2 listening point (same access key), and OTLP
export when the operator sets it. Counts, durations per cascade step, share sent to the
guard, load, memory, cloud calls and cost. Never a content, a request id or the identity
of the requesting node.
