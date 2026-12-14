<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard en conteneur

Cette page dit comment faire tourner nodus-guard en conteneur (podman ou docker), à côté
d'un nœud B2, et comment publier l'image. Version anglaise de référence :
[`CONTAINER.md`](CONTAINER.md). Fiche d'outil : [`tools/container.md`](tools/container.md).

## Ce que contient l'image

- Le programme `nodus-guard`, pour Linux amd64 et arm64. Il tourne sous un utilisateur
  sans droits (`nonroot`).
- Les politiques et consignes écrites, dans `/usr/share/nodus-guard/policy/`. Elles sont
  aussi incluses dans le programme. Partez de ces fichiers pour écrire votre politique.
- Aucun modèle, aucune clé, aucun volume. L'image ne garde rien : ni contenu, ni cache.

L'image fait tourner le service en transport T2 (`serve`) et les commandes ponctuelles
(`screen`, `capabilities`…). Le nœud d'analyse (T3, `agent`) a besoin de `b2` sur la même
machine ; `b2` n'est pas dans l'image.

## 1. Obtenir l'image

```sh
podman pull ghcr.io/wvmscs/nodus-guard:<tag>
```

Avec docker (BuildKit, par défaut depuis docker 23), écrivez `docker` à la place de
`podman` dans toutes les commandes de cette page.

Ou construisez-la depuis la racine du dépôt. Sur 4 cœurs, avec les crates déjà
téléchargées, une construction pour une architecture a pris 41 s ; la première
construction télécharge aussi l'image Rust (1,2 Go sur disque) :

```sh
podman build -f deploy/container/Containerfile -t nodus-guard .
```

## 2. Choisir le serveur de modèles

nodus-guard a besoin d'un serveur de modèles compatible OpenAI. Choisissez :

- **Un serveur sur la même machine** (Ollama, llama-server, LM Studio). Sous Linux,
  lancez le conteneur avec `--network host` : l'adresse `http://127.0.0.1:11434/v1`
  marche alors, et le contenu ne quitte pas la machine.
- **Un fournisseur sur Internet**, avec votre propre clé d'accès. Donnez la clé au
  conteneur dans une variable d'environnement, nommez cette variable avec
  `--api-key-env`, et ajoutez `--remote`. Le contenu quitte alors la machine, et les
  capacités disent `"remote": true`. La documentation du fournisseur donne son adresse et
  le nom de ses modèles.

Sans modèle, le service ne vérifie que les données personnelles (règles, sans IA). Les
autres catégories restent `unchecked`, et le nœud garde le contenu masqué.

## 3. Créer la clé d'accès du service

Le nœud et le service partagent une clé dans la variable `B2_AI_KEY`. Sans clé, le
service refuse d'écouter sur le réseau.

```sh
mkdir -p ~/.config/nodus-guard
umask 077
printf 'B2_AI_KEY=%s\n' "$(head -c 32 /dev/urandom | base64 | tr -d '/+=')" \
  > ~/.config/nodus-guard/container.env
```

Pour un fournisseur sur Internet, ajoutez sa clé sur une nouvelle ligne du même fichier,
par exemple `PROVIDER_KEY=<votre clé>`. Ne mettez pas de clé dans la ligne de commande :
les autres utilisateurs de la machine peuvent l'y lire.

## 4. Démarrer le service

Les exemples écoutent sur le port 8090. Choisissez un autre port si vous voulez.

Serveur de modèles sur la même machine Linux :

```sh
podman run -d --name nodus-guard --restart=always --network host \
  --env-file ~/.config/nodus-guard/container.env \
  ghcr.io/wvmscs/nodus-guard:<tag> \
  serve --listen [::]:8090 \
  --model-url http://127.0.0.1:11434/v1 --model <modèle texte> --no-think \
  --vision-model <modèle vision>
```

Fournisseur sur Internet :

```sh
podman run -d --name nodus-guard --restart=always -p 8090:8090 \
  --env-file ~/.config/nodus-guard/container.env \
  ghcr.io/wvmscs/nodus-guard:<tag> \
  serve --listen 0.0.0.0:8090 --remote \
  --model-url <adresse du fournisseur, finissant par /v1> --api-key-env PROVIDER_KEY \
  --model <modèle texte> --vision-model <modèle vision>
```

Le point d'écoute est votre choix :

- `-p 8090:8090` ouvre le port au réseau de la machine. Pour le garder sur la machine
  seule, écrivez `-p 127.0.0.1:8090:8090` (ou `-p [::1]:8090:8090`).
- Dans le conteneur, `--listen 0.0.0.0:8090` prend IPv4. Écrivez `[::]:8090` quand le
  réseau du conteneur a IPv6 (par exemple avec `--network host` sur une machine en
  IPv6). Sur un réseau de conteneurs sans IPv6, `[::]:8090` échoue avec « Address family
  not supported ».

Le journal du conteneur est gardé par podman ou docker sur la machine. Il contient des
dates, des durées et des états, jamais un contenu. Sans limite, il peut grossir : ajoutez
`--log-opt max-size=10m` (docker), ou `--log-driver journald` (podman : les limites de
journald s'appliquent).

Les autres réglages (`--policy`, `--request-fields`, `--max-parallel`…) sont dans
[`TRY.fr.md`](TRY.fr.md) et dans `nodus-guard --help`. Pour votre propre fichier de
politique, montez-le en lecture seule et nommez-le : `-v ~/ma-politique.txt:/policy.txt:ro,Z`
puis `--policy /policy.txt`.

## 5. Vérifier

```sh
podman logs nodus-guard
. ~/.config/nodus-guard/container.env
curl -s -H "Authorization: Bearer $B2_AI_KEY" http://[::1]:8090/v2/capabilities
```

Utilisez l'adresse donnée dans `-p` (ici `[::1]`, la machine elle-même). Le journal
dit `T2 on … (key)`. Les capacités donnent les catégories et les modèles.
Sans la clé, le service répond 401. Les comptes et durées sont sur `/metrics`
(OpenMetrics, même clé).

## 6. Brancher le nœud B2

1. Mettez la même ligne `B2_AI_KEY=…` dans l'environnement du nœud B2 (par exemple dans
   `nodusretis.env`, voir `docs/SERVICE.md` de NodusRetis). Redémarrez le nœud.
2. Dans les réglages du nœud, choisissez le service d'IA par HTTP :

   ```json
   {"kind": "http", "address": "[::1]:8090", "timeout_s": 60}
   ```

   Donnez l'adresse et le port de la machine du conteneur quand le nœud tourne sur une
   autre machine.

## 7. Démarrer avec la machine, mettre à jour, arrêter

- `--restart=always` relance le conteneur après une panne. Avec docker, il le démarre
  aussi avec la machine. Avec podman sans root, faites-le démarrer par systemd : écrivez
  `~/.config/containers/systemd/nodus-guard.container` (Quadlet, podman 4.4 ou plus) :

  ```ini
  [Container]
  Image=ghcr.io/wvmscs/nodus-guard:<tag>
  EnvironmentFile=%h/.config/nodus-guard/container.env
  Network=host
  Exec=serve --listen [::]:8090 --model-url http://127.0.0.1:11434/v1 --model <modèle texte> --no-think

  [Install]
  WantedBy=default.target
  ```

  puis `systemctl --user daemon-reload && systemctl --user start nodus-guard` et
  `loginctl enable-linger $USER` (démarrage sans session ouverte). N'utilisez pas
  `--restart` et Quadlet ensemble.
- Mise à jour : `podman pull` du nouveau tag, `podman rm -f nodus-guard`, puis la même
  commande `podman run` avec le nouveau tag. Avec Quadlet : changez `Image=`, puis
  `systemctl --user restart nodus-guard`.
- Arrêt : `podman stop nodus-guard`. Suppression : `podman rm -f nodus-guard`.

## 8. Publier l'image (mainteneur)

Le workflow `Container` construit l'image sur le runner du labo, vérifie qu'elle démarre,
et la publie sur `ghcr.io/wvmscs/nodus-guard` quand on le demande. Il se lance à la main
seulement.

1. Sur la machine du runner, installez podman une fois (`podman --version` doit répondre
   pour l'utilisateur du runner).
2. Dans GitHub : *Actions → Container → Run workflow*. Donnez `ref` (le commit ou le
   tag), `tag` (par exemple `0.1.0`), les architectures, et cochez `publish` (et `latest`
   si vous voulez).
3. Première publication seulement : dans GitHub, *Packages → nodus-guard → Package
   settings*, choisissez *Change visibility → Public*. L'image reste privée tant que ce
   n'est pas fait.

Sans `publish`, le workflow construit et vérifie seulement. Il ne démarre que l'image de
l'architecture du runner : l'image de l'autre architecture est construite, pas démarrée.
Après le lancement, aucune image de nodus-guard et aucun jeton d'accès ne restent sur le
runner ; les images de base restent pour la construction suivante
([`RUNNER.fr.md`](RUNNER.fr.md)).
