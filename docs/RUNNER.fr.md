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

## Un seul travail lourd à la fois

La machine du labo fait aussi tourner les runners d'autres dépôts. Une compilation, une
image de conteneur ou un essai de modèle prend tous les cœurs et le disque des compilations.
Chaque travail lourd prend donc d'abord le verrou du labo (`.github/actions/lab-lock`) : un
fichier verrouillé par `flock`, commun aux workflows de tous les dépôts de la machine. Un
travail attend le verrou, le garde jusqu'à sa fin, et le runner le libère à la fin du
travail, même après un échec. L'attente compte dans le `timeout-minutes` du travail. Le
workflow en lecture seule `Bitchat sample` ne prend pas de verrou. Le travail échoue si le
verrou ne peut pas être pris. `flock` ne garde pas l'ordre des demandes.

Le fichier de verrou est par défaut `~/.cache/lab-run.lock`, celui des autres dépôts. Ce
défaut désigne un seul fichier pour tous les runners seulement s'ils tournent tous sous le
même utilisateur. Sinon, régler `LAB_LOCK` sur un chemin lisible par chaque runner, avec la
même valeur pour tous les runners de la machine, dans le fichier `.env` du runner (à côté
de `run.sh`), par exemple `LAB_LOCK=/srv/lab/lab-run.lock`. Un test de `xtask` vérifie que
chaque travail lourd prend le verrou pour tout son `timeout-minutes`.

## Installation

Les commandes sont celles de [`RUNNER.md`](RUNNER.md), étapes 1 à 4.

## Docker du workflow Container

Le workflow `Container` ([`CONTAINER.fr.md`](CONTAINER.fr.md)) utilise le Docker (sans
root) de l'utilisateur du runner et son greffon buildx. Quand le service du runner ne
joint aucun démon Docker, le workflow prend le socket de l'utilisateur
`/run/user/<uid>/docker.sock`.

Le workflow utilise le constructeur propre à Docker (`default`). Il construit pour
plusieurs architectures parce que Docker utilise le stockage d'images containerd
(`docker info -f '{{.DriverStatus}}'` affiche `io.containerd.snapshotter.v1`) ; le
workflow s'arrête sinon. Pour l'activer : `{"features": {"containerd-snapshotter": true}}`
dans `~/.config/docker/daemon.json`, puis `systemctl --user restart docker` (les images de
l'ancien stockage ne sont alors plus visibles). Docker garde un cache de construction entre les
lancements : les images de base (image Rust 1,2 Go, mesuré) et les couches (environ 8 Mo de plus par architecture et par
commit). À la fin de
chaque lancement, le workflow supprime le cache de plus de 7 jours, les images qu'il a
construites pour sa vérification, et sa connexion à ghcr.io. `docker buildx prune --all`
supprime tout le cache de construction.
