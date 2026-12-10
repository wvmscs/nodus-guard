<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Le runner auto-hébergé de nodus-guard

Le T0 et le banc d'évaluation tournent sur la machine du labo, sur un runner auto-hébergé
de ce dépôt (étiquette `nodus-guard`), sous un utilisateur sans privilège, en service
systemd utilisateur (pas de root). Un runner de compte personnel ne sert qu'un dépôt : ce
runner est donc le sien, à côté des runners des autres dépôts. Version anglaise :
[`RUNNER.md`](RUNNER.md).

## Sécurité d'un dépôt public

Un runner auto-hébergé exécute le code qu'il contrôle. Donc :

1. Tout workflow est lancé à la main (`workflow_dispatch`), jamais par une PR, un push ou
   une heure fixe. Un essai de `xtask` le vérifie.
2. Dans GitHub, *Settings → Actions → General*, rubrique « Fork pull request workflows
   from outside collaborators » : choisir **Require approval for all outside
   collaborators**.
3. L'utilisateur du runner ne détient aucun secret inutile.

## Installation

Les commandes sont celles de [`RUNNER.md`](RUNNER.md), étapes 1 à 4.
