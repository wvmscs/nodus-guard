<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Échantillon bitchat sur la machine du labo : mode d'emploi

Version anglaise : [`CAPTURE.md`](CAPTURE.md). Règles de la collection :
[`BITCHAT-SAMPLE.md`](BITCHAT-SAMPLE.md). Mention : [`COLLECTION-NOTICE.fr.md`](COLLECTION-NOTICE.fr.md).

Deux étapes :

1. **Relevé** (48 h) : le programme écoute tous les relais de bitchat et compte, pour
   chaque geohash, les auteurs et les messages. Il n'écrit aucun texte.
2. **Capture** (en continu) : le programme garde les messages des geohash choisis, avec
   des pseudonymes et les données personnelles masquées. Les jours de plus de 12 mois sont
   effacés.

Tout est dans `~/nodus-guard-data/` sur la machine du labo.

## Étape 1 : lancer le relevé

1. Connectez-vous à la machine du labo, sous l'utilisateur du runner :

   ```sh
   ssh <utilisateur>@<machine>
   ```

2. Mettez le dépôt à jour :

   ```sh
   cd nodus-guard
   git checkout main
   git pull
   ```

3. Installez le programme :

   ```sh
   cargo install --path crates/guard-capture --locked
   ```

4. Installez les services :

   ```sh
   mkdir -p ~/.config/systemd/user
   cp deploy/lab/nodus-guard-*.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   ```

5. Lancez le relevé :

   ```sh
   systemctl --user start nodus-guard-survey
   ```

6. Vérifiez :

   ```sh
   systemctl --user status nodus-guard-survey
   ```

   Résultat attendu : `active (running)`.

Le relevé s'arrête seul après 48 h. Le classement est dans
`~/nodus-guard-data/bitchat-survey.json`.

## Étape 2 : lancer la capture

Après le relevé, Claude lit le classement et vous propose les geohash.

1. Écrivez les geohash choisis (exemple avec deux geohash) :

   ```sh
   echo 'GEOHASHES=--geohash u09tv --geohash u0' > ~/nodus-guard-data/geohashes
   ```

2. Lancez la capture, aussi après chaque redémarrage de la machine :

   ```sh
   systemctl --user enable --now nodus-guard-capture
   ```

3. Vérifiez :

   ```sh
   systemctl --user status nodus-guard-capture
   ```

   Résultat attendu : `active (running)`.

Les messages sont dans `~/nodus-guard-data/bitchat/<geohash>/<date>.jsonl`.

## Arrêter

```sh
systemctl --user disable --now nodus-guard-capture
```
