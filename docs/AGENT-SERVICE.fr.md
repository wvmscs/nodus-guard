<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Le nœud d'analyse en services utilisateur (Linux)

Version anglaise (référence) : [`AGENT-SERVICE.md`](AGENT-SERVICE.md).

Trois services utilisateur systemd font tourner le nœud d'analyse de B2 (transport T3)
avec le b2 à jour, sans droits d'administrateur :

- `b2-update.service` (`deploy/b2-update/`) est le seul endroit qui met b2 à jour pour le
  compte. Il compare le b2 de `B2_SOURCE` à `~/.local/bin/b2`. S'ils diffèrent, il lance
  `b2 service install` (NodusRetis `docs/SERVICE.md`) : le nouveau b2 est copié dans
  `~/.local/bin/b2` (`B2_INSTALLED` ; le script le vérifie après l'installation), et le service `nodusretis` du compte redémarre avec lui, sur le
  dossier qu'il utilise déjà. Ensuite il redémarre chaque service de `B2_RESTART` qui
  tourne, pour que chacun utilise le nouveau b2. Il tourne au démarrage des services du
  compte, et à la main après une nouvelle compilation de b2.
- `nodus-guard-b2.service` (`deploy/agent/`) lance le nœud B2 du nœud d'analyse :
  `~/.local/bin/b2 --data-dir <B2_DIR> run`. Il est à part de `nodusretis` : le compte
  peut faire tourner les deux nœuds.
- `nodus-guard-agent.service` (`deploy/agent/`) lance `nodus-guard agent` sur ce nœud. Il
  démarre après le nœud, et s'arrête et redémarre avec lui.

`systemctl --user` ne redémarre que les services de son propre compte. Installez
`b2-update.service` dans le compte qui fait tourner les services de `B2_RESTART`, ou un
dans chaque compte.

## Avant

- Un clone de ce dépôt dans `~/nodus-guard`, et `nodus-guard` installé dans
  `~/.cargo/bin` (`docs/TRY.fr.md`).
- Le nœud B2 du nœud d'analyse existe (`b2 --data-dir <dossier> init`, ou le nœud d'un
  essai précédent). Arrêtez un nœud de ce dossier lancé à la main.
- systemd garde les services utilisateur sans session ouverte :
  `loginctl enable-linger "$USER"` (une fois).

## Installer

1. Copiez les exemples de réglages :

   ```sh
   mkdir -p ~/.config/b2-update ~/.config/nodus-guard
   cp ~/nodus-guard/deploy/b2-update/b2-update.env ~/.config/b2-update/b2-update.env
   cp ~/nodus-guard/deploy/agent/agent.env ~/.config/nodus-guard/agent.env
   chmod 600 ~/.config/nodus-guard/agent.env
   ```

2. Modifiez `~/.config/b2-update/b2-update.env` : `B2_SOURCE` (le b2 à installer),
   `B2_INSTALLED` (où `b2 service install` met b2), `B2_UPDATE_SCRIPT` (le script dans
   le clone), `B2_RESTART` (les services à redémarrer après une mise à jour, séparés par
   des espaces).
3. Modifiez `~/.config/nodus-guard/agent.env` : `B2` et `NODUS_GUARD` (les programmes),
   `B2_DIR` (le dossier de données du nœud), `B2_RUN_ARGS` (les arguments de `b2 run`,
   souvent vide), `B2_PIN` (le PIN du nœud, s'il en a un : sinon `b2 run` s'arrête avec
   « No such device or address », car il ne peut pas le demander), `NODUS_GUARD_ARGS` (les options de `nodus-guard agent` : `--client`
   pour chaque nœud autorisé, `--languages`…). Chemins complets seulement. systemd coupe
   `B2_RUN_ARGS` et `NODUS_GUARD_ARGS` à chaque espace et ne lit pas les guillemets :
   écrivez une valeur sans espace, par exemple `--request-fields={"temperature":0}`.
4. Activez les services, puis démarrez-les (dans cet ordre : `b2-update` redémarre alors
   un service qu'il connaît) :

   ```sh
   systemctl --user enable ~/nodus-guard/deploy/agent/nodus-guard-b2.service
   systemctl --user enable ~/nodus-guard/deploy/agent/nodus-guard-agent.service
   systemctl --user enable ~/nodus-guard/deploy/b2-update/b2-update.service
   systemctl --user start b2-update nodus-guard-agent
   ```

## Utiliser

| Pour | Commande |
| --- | --- |
| Installer un nouveau b2 | le mettre à `B2_SOURCE`, puis `systemctl --user start b2-update` |
| Utiliser un nouveau b2 quand `B2_INSTALLED` est un lien | `systemctl --user try-restart nodusretis nodus-guard-b2` et les autres services de `B2_RESTART` |
| Voir l'état | `systemctl --user status b2-update nodus-guard-b2 nodus-guard-agent` |
| Lire le journal | `journalctl --user -u b2-update -u nodus-guard-b2 -u nodus-guard-agent -f` |
| Installer un nouveau nodus-guard | `cd ~/nodus-guard && git pull && cargo install --locked --path crates/nodus-guard`, puis `systemctl --user restart nodus-guard-agent` |
| Arrêter le nœud d'analyse | `systemctl --user stop nodus-guard-b2` |
| Retirer | `systemctl --user disable --now nodus-guard-agent nodus-guard-b2 b2-update` |

Après un changement de `agent.env` : `systemctl --user restart nodus-guard-b2`. Après un
`git pull` qui change un fichier de service : `systemctl --user daemon-reload`, puis le
redémarrage.

## Fonctionnement

- `b2-update` ne redémarre que les services de `B2_RESTART` qui tournent
  (`try-restart`), sans les attendre. Si l'installation échoue, ou si `B2_INSTALLED`
  n'est pas le nouveau b2 après elle, il ne redémarre rien et le journal donne la raison
  (lignes `b2-update:`).
- La mise à jour compare les deux fichiers octet par octet (`cmp`).
- Si `B2_INSTALLED` est un lien, par exemple vers un b2 que plusieurs comptes partagent,
  `b2-update` le garde : il n'installe rien et ne redémarre rien. Ne lancez alors pas
  `b2 service install` à la main : cette commande met une copie à la place du lien. Après
  un changement du b2 partagé, redémarrez les services qui l'utilisent. Un lien qui ne mène
  à aucun programme est une erreur.
- S'il n'y a pas encore de service `nodusretis`, `b2 service install` en écrit un pour le
  dossier par défaut de b2 (et le démarre si un nœud s'y trouve) : c'est ainsi que b2
  s'installe.
- `nodus-guard agent` s'arrête quand `b2 mcp` s'arrête. systemd le relance après 30 s.
- Le nœud du nœud d'analyse suit la règle de relance de `b2 service install` : relancé
  après un plantage ou un effacement de panique (code 75), jamais après un autre échec,
  par exemple un `B2_PIN` faux.
