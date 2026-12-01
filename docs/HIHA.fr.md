<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Le runner hiha de nodus-guard

Le T0 et le banc d'évaluation tournent sur hiha, sur un runner auto-hébergé de ce dépôt
(étiquettes `hiha`, `nodus-guard`), sous l'utilisateur `ouroboros`, en service systemd
utilisateur (pas de root). C'est un second runner, à côté de celui d'ouroboros-rs : un
runner de compte personnel ne sert qu'un dépôt. Version anglaise : [`HIHA.md`](HIHA.md).

## Sécurité d'un dépôt public

Un runner auto-hébergé exécute le code de la PR qu'il qualifie. Donc :

1. `Qualification` tourne seulement pour une PR dont la branche est dans ce dépôt, jamais
   pour une PR venant d'un fork.
2. Dans GitHub, *Settings → Actions → General*, rubrique « Fork pull request workflows
   from outside collaborators » : choisir **Require approval for all outside
   collaborators**.
3. L'utilisateur du runner ne détient aucun secret inutile.

## Installation

Les commandes sont celles de [`HIHA.md`](HIHA.md), étapes 1 à 4.
