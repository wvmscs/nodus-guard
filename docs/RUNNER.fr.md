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

## Outils du workflow Container

Le workflow `Container` ([`CONTAINER.fr.md`](CONTAINER.fr.md)) a besoin de podman 4 ou
plus pour l'utilisateur du runner (sans root ; le workflow vérifie la version).
Installez-le une fois depuis les paquets du système (`apt install podman` sous Debian 12
ou Ubuntu 24.04 ; Ubuntu 22.04 a podman 3). L'utilisateur du runner a besoin de plages
dans `/etc/subuid` et `/etc/subgid` (`podman info` les montre sous `idMappings`). Puis
vérifiez sous cet utilisateur : `podman --version` et `podman info`. La construction de
l'image télécharge son propre Rust et son compilateur croisé.

Les images de base restent dans le stockage podman de cet utilisateur pour la
construction suivante : environ 1,3 Go (image Rust 1,2 Go, mesuré). Supprimez-les avec
`podman image prune -a` quand aucune construction ne tourne. À la fin de chaque
lancement, le workflow supprime toutes les images sans nom de l'utilisateur du runner
(`podman image prune -f`) : aucun autre workflow n'utilise podman aujourd'hui.
