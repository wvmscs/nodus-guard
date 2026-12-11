<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Le nœud d'analyse en services utilisateur (Linux)

Version anglaise (référence) : [`AGENT-SERVICE.md`](AGENT-SERVICE.md).

Deux services utilisateur systemd, dans `deploy/agent/`, font tourner le nœud d'analyse
de B2 (transport T3), sans droits d'administrateur :

- `nodus-guard-b2.service` lance le nœud B2 du nœud d'analyse : `b2 --data-dir
  <B2_DIR> run`. Il est à part du service `nodusretis` du compte (le nœud écrit par
  `b2 service install`) : le compte peut faire tourner les deux nœuds.
- `nodus-guard-agent.service` lance `nodus-guard agent` sur ce nœud. Il démarre après le
  nœud, et s'arrête et redémarre avec lui.
- Avant chaque démarrage de `nodus-guard-b2.service`, `deploy/agent/b2-update.sh` compare
  le b2 de `B2_SOURCE` à `~/.local/bin/b2`. S'ils diffèrent, il lance
  `b2 service install` (NodusRetis `docs/SERVICE.md`) : le nouveau b2 est copié dans
  `~/.local/bin/b2` et `nodusretis` redémarre avec le dossier qu'il utilise déjà. Puis le
  nœud du nœud d'analyse démarre avec le nouveau b2.

## Avant

- Un clone de ce dépôt dans `~/nodus-guard`, et `nodus-guard` installé dans
  `~/.cargo/bin` (`docs/TRY.fr.md`).
- Le nœud B2 du nœud d'analyse existe (`b2 --data-dir <dossier> init`, ou le nœud d'un
  essai précédent). Arrêtez un nœud de ce dossier lancé à la main.
- systemd garde les services utilisateur sans session ouverte :
  `loginctl enable-linger "$USER"` (une fois).

## Installer

1. Copiez l'exemple de réglages :

   ```sh
   mkdir -p ~/.config/nodus-guard
   cp ~/nodus-guard/deploy/agent/agent.env ~/.config/nodus-guard/agent.env
   ```

2. Modifiez `~/.config/nodus-guard/agent.env` : `B2_SOURCE` (le b2 à installer),
   `B2_DIR` (le dossier de données du nœud, chemin complet), `B2_RUN_ARGS` (les arguments
   de `b2 run`, souvent vide), `NODUS_GUARD_ARGS` (les options de `nodus-guard agent`).
3. Activez et démarrez les deux services :

   ```sh
   systemctl --user enable ~/nodus-guard/deploy/agent/nodus-guard-b2.service
   systemctl --user enable --now ~/nodus-guard/deploy/agent/nodus-guard-agent.service
   ```

## Utiliser

| Pour | Commande |
| --- | --- |
| Voir l'état | `systemctl --user status nodus-guard-b2 nodus-guard-agent` |
| Lire le journal | `journalctl --user -u nodus-guard-b2 -u nodus-guard-agent -f` |
| Installer un nouveau b2 | le mettre à `B2_SOURCE`, puis `systemctl --user restart nodus-guard-b2` |
| Installer un nouveau nodus-guard | `cd ~/nodus-guard && git pull && cargo install --locked --path crates/nodus-guard`, puis `systemctl --user restart nodus-guard-agent` |
| Arrêter les deux | `systemctl --user stop nodus-guard-b2` |
| Retirer | `systemctl --user disable --now nodus-guard-agent nodus-guard-b2` |

Après un changement de `agent.env` : `systemctl --user restart nodus-guard-b2`. Après un
`git pull` qui change un fichier de service : `systemctl --user daemon-reload`, puis le
redémarrage.

## Fonctionnement

- `nodus-guard agent` s'arrête quand `b2 mcp` s'arrête. systemd le relance après 30 s.
- Le nœud suit la règle de relance de `b2 service install` : relancé après un plantage ou
  un effacement de panique (code 75), jamais après un autre échec, par exemple un
  `B2_PIN` faux.
- Une mise à jour en échec n'arrête pas le nœud : il démarre avec le b2 déjà installé, et
  le journal donne la raison (lignes `b2-update:`).
- La mise à jour compare les deux fichiers octet par octet (`cmp`). Elle a lieu à chaque
  démarrage de `nodus-guard-b2.service` seulement.
- S'il n'y a pas encore de service `nodusretis`, `b2 service install` en écrit un pour le
  dossier par défaut de b2 (et le démarre si un nœud s'y trouve) : c'est ainsi que b2
  s'installe.
