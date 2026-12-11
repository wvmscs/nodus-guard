<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Le nœud d'analyse en service utilisateur (Linux)

Version anglaise (référence) : [`AGENT-SERVICE.md`](AGENT-SERVICE.md).

`deploy/agent/nodus-guard-agent.service` fait tourner le nœud d'analyse de B2
(transport T3), sans droits d'administrateur :

- le nœud B2 est le service utilisateur `nodusretis`, écrit par `b2 service install`
  (NodusRetis `docs/SERVICE.md`) ;
- `nodus-guard agent` tourne dans `nodus-guard-agent.service`, après le nœud B2 ;
- avant chaque démarrage de `nodus-guard-agent.service`, `deploy/agent/b2-update.sh`
  lance `b2 service install` avec le b2 de `B2_SOURCE` quand il diffère de
  `~/.local/bin/b2`. `b2 service install` copie le nouveau b2 et redémarre le nœud B2.

Un compte utilisateur a un seul service `nodusretis`. Utilisez un compte dont le service
`nodusretis` fait tourner le nœud du nœud d'analyse, ou n'a pas encore de service
`nodusretis`. Si ce service fait déjà tourner un autre nœud (autre dossier de données),
`b2-update.sh` ne change rien et le dit dans le journal.

## Avant

- Un clone de ce dépôt dans `~/nodus-guard`, et `nodus-guard` installé dans
  `~/.cargo/bin` (`docs/TRY.fr.md`).
- Le nœud B2 du nœud d'analyse existe (`b2 -d <dossier> init`, ou le nœud d'un essai
  précédent).
- systemd garde les services utilisateur sans session ouverte :
  `loginctl enable-linger "$USER"` (une fois).

## Installer

1. Copiez l'exemple de réglages :

   ```sh
   mkdir -p ~/.config/nodus-guard
   cp ~/nodus-guard/deploy/agent/agent.env ~/.config/nodus-guard/agent.env
   ```

2. Modifiez `~/.config/nodus-guard/agent.env` : `B2_SOURCE` (le b2 à installer),
   `B2_DIR` (le dossier de données du nœud B2, chemin complet), `NODUS_GUARD_ARGS` (les
   options de `nodus-guard agent`).
3. Activez et démarrez le service :

   ```sh
   systemctl --user enable --now ~/nodus-guard/deploy/agent/nodus-guard-agent.service
   ```

## Utiliser

| Pour | Commande |
| --- | --- |
| Voir l'état | `systemctl --user status nodus-guard-agent nodusretis` |
| Lire le journal | `journalctl --user -u nodus-guard-agent -u nodusretis -f` |
| Installer un nouveau b2 | le mettre à `B2_SOURCE`, puis `systemctl --user restart nodus-guard-agent` |
| Installer un nouveau nodus-guard | `cd ~/nodus-guard && git pull && cargo install --locked --path crates/nodus-guard`, puis `systemctl --user restart nodus-guard-agent` |
| Arrêter | `systemctl --user stop nodus-guard-agent` (le nœud B2 continue) |
| Retirer | `systemctl --user disable --now nodus-guard-agent` |

Après un changement de `agent.env` : `systemctl --user restart nodus-guard-agent`. Après
un `git pull` qui change le fichier de service : `systemctl --user daemon-reload`, puis le
redémarrage.

## Fonctionnement

- `nodus-guard agent` s'arrête quand `b2 mcp` s'arrête (par exemple quand le nœud B2
  redémarre). systemd le relance après 30 s.
- Une mise à jour en échec n'arrête pas le service : il démarre avec le b2 déjà installé,
  et le journal donne la raison (lignes `b2-update:`).
- La mise à jour compare les deux fichiers octet par octet (`cmp`). Elle a lieu à chaque
  démarrage de `nodus-guard-agent.service` seulement, pas pendant qu'il tourne.
