<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard en conteneur

Cette page dit comment faire tourner nodus-guard en conteneur (podman ou docker), à côté
d'un nœud B2, et comment publier l'image. Version anglaise de référence :
[`CONTAINER.md`](CONTAINER.md). Fiche d'outil :
[`tools/container.md`](tools/container.md).

## Ce que contient l'image

- Le programme `nodus-guard`, pour Linux amd64 et arm64. Il tourne sous un utilisateur
  sans droits (`nonroot`).
- Les politiques et consignes écrites, dans `/usr/share/nodus-guard/policy/`. Elles sont
  aussi incluses dans le programme. Partez de ces fichiers pour écrire votre politique.
- Aucun modèle, aucune clé, aucun volume. L'image ne garde rien : ni contenu, ni cache.

L'image fait tourner le service en transport T2 (`serve`) et les commandes ponctuelles
(`screen`, `capabilities`…).

En option, une seconde image (tag `<tag>-b2`) contient aussi `b2`, pris dans la dernière
release de NodusRetis, pour le nœud d'analyse (T3, `agent`) : voir la
[section 9](#9-option--le-nœud-danalyse-avec-b2-t3).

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
politique, montez-le en lecture seule et nommez-le : `-v
~/ma-politique.txt:/policy.txt:ro,Z`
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
   si vous voulez). Cochez `b2` pour construire et publier aussi l'image avec b2
   (`<tag>-b2`, `latest-b2`), avec la release de `b2_release` (par défaut `latest`).
3. Première publication seulement : dans GitHub, *Packages → nodus-guard → Package
   settings*, choisissez *Change visibility → Public*. L'image reste privée tant que ce
   n'est pas fait.

Sans `publish`, le workflow construit et vérifie seulement. Il ne démarre que l'image de
l'architecture du runner : l'image de l'autre architecture est construite, pas démarrée.
Après le lancement, aucune image de nodus-guard et aucun jeton d'accès ne restent sur le
runner ; les images de base restent pour la construction suivante
([`RUNNER.fr.md`](RUNNER.fr.md)).

## 9. Option : le nœud d'analyse avec b2 (T3)

L'image `<tag>-b2` contient nodus-guard et `b2`. Les téléphones et les apps B2 la
joignent par messages privés B2, chiffrés de bout en bout : aucun port à ouvrir.

- **D'où vient b2** : de la release de
  [nodusretis-org](https://github.com/wvmscs/nodusretis-org/releases/latest), `latest` par
  défaut, au moment de la construction de l'image. La construction le vérifie comme le
  dit [`VERIFY.md`](https://github.com/wvmscs/nodusretis-org/blob/main/VERIFY.md) de
  NodusRetis : la signature de `SHA256SUMS.asc` (clé
  `9934918FAC077C3D02BFFF1D405354B48708C96F`, copie dans
  `deploy/container/nodusretis-signer.pub.asc`), le SHA-256 de `NodusRetis-linux.sh`,
  puis la signature de `b2`. Une vérification ratée arrête la construction.
  `b2 --version` dans le conteneur donne la version. Pour une autre release :
  `--build-arg B2_RELEASE=<tag>`. Un b2 plus récent vient avec une nouvelle image :
  tirez-la et relancez le conteneur. Une construction locale avec `latest` peut garder
  un b2 plus ancien de son cache : donnez le tag de la release, ou `--no-cache`.
- **Ce que fait le conteneur au démarrage** : au premier démarrage, il crée l'identité du
  nœud (`b2 init`) dans le volume `/data`. Puis il démarre le nœud (`b2 run`, Tor intégré
  à b2), attend qu'il réponde, et démarre `nodus-guard agent` sur lui. Quand l'un des
  deux s'arrête, le conteneur s'arrête, et sa politique de redémarrage relance les deux.
- **Ce qu'il garde** : le volume `/data` contient l'identité du nœud et les données de
  b2. Gardez-le : sans lui, un nouveau nœud avec une nouvelle empreinte est créé, et il
  faut inviter les apps à nouveau. nodus-guard efface du nœud chaque demande, sa réponse
  et son fichier dès qu'il a répondu. Il n'efface pas ce qui ne lui est pas une demande :
  un message d'un nœud qu'il ne sert pas, un message sans le préfixe T3, ou un fichier
  qu'aucune demande ne nomme. Ils restent dans `/data` comme b2 les garde.

### Le démarrer

1. Écrivez `~/.config/nodus-guard/agent-container.env` (`umask 077` d'abord). Chaque
   ligne est facultative :

   ```sh
   # B2_NICKNAME=nodus-guard   # nom du nœud, pris au premier démarrage seulement
   # B2_PIN=                   # le PIN du nœud, si vous lui en avez donné un
   # B2_RUN_ARGS=              # options de `b2 run`
   # B2_START_WAIT_S=300       # attente maximale du nœud au démarrage, en secondes
   # PROVIDER_KEY=             # la clé d'un fournisseur sur Internet, si vous en utilisez un
   ```

2. Démarrez-le. Les arguments après l'image sont les options de `nodus-guard agent` :

   ```sh
   podman run -d --name nodus-guard-agent --restart=always --network host \
     -v nodus-guard-b2:/data \
     --env-file ~/.config/nodus-guard/agent-container.env \
     ghcr.io/wvmscs/nodus-guard:<tag>-b2 \
     --any-client \
     --model-url http://127.0.0.1:11434/v1 --model <modèle texte> --no-think \
     --vision-model <modèle vision>
   ```

   `--any-client` sert tout nœud B2 qui écrit au nœud d'analyse. Pour ne servir que
   certains nœuds, donnez à la place `--client <empreinte>` pour chacun. Avec un
   fournisseur sur Internet, donnez `--remote --api-key-env PROVIDER_KEY` et son adresse,
   comme à la section 4. `--network host` n'est utile que pour un serveur de modèles sur
   la même machine.

3. Lisez l'empreinte du nœud : `podman exec nodus-guard-agent b2 status` (l'empreinte
   du nœud est dans sa sortie, et aussi au début du journal).

### Inviter les apps

Créez une invitation du nœud d'analyse, puis ouvrez-la dans l'app B2 de chaque téléphone
à protéger (`docs/SERVICE-INVITATIONS.md` de NodusRetis) :

```sh
podman exec nodus-guard-agent b2 service invite --name "Analyse" --kind agent
```

La commande donne un lien `nodusretis://`. Le nœud doit d'abord avoir joint ses relais
(de quelques secondes à quelques minutes après le démarrage, par Tor).

### Mettre à jour

`podman pull ghcr.io/wvmscs/nodus-guard:<tag>-b2`, `podman rm -f nodus-guard-agent`,
puis la même commande `podman run`. Le volume garde le nœud : son empreinte ne change pas.
