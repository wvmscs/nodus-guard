<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Essayer nodus-guard avec un nœud B2

Version anglaise : [`TRY.md`](TRY.md).

nodus-guard vérifie le texte d'un message avec un modèle de texte qui tourne sur votre
machine, et les images avec un modèle de vision. Le son et la vidéo ne sont pas encore
vérifiés : le nœud les garde cachés.

## 1. Installer un serveur de modèle

Utilisez [Ollama](https://ollama.com) (macOS, Linux, Windows).

1. Installez Ollama.
2. Prenez un modèle :

   ```sh
   ollama pull qwen3.5
   ollama pull gemma4
   ```

3. Vérifiez qu'Ollama tourne. Son adresse est `http://127.0.0.1:11434/v1`.

Un autre serveur compatible OpenAI convient aussi (llama-server de llama.cpp, LM Studio).

## 2. Obtenir le programme `nodus-guard`

Compilez-le depuis ce dépôt (`cargo build --release -p nodus-guard`). Le programme est
`target/release/nodus-guard`.

## 3. L'essayer seul

```sh
nodus-guard capabilities --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think

echo '{"version":1,"categories":["gambling","hate","personal_data"],"text":"Parie 50 € sur bet-gagnant.example"}' \
  | nodus-guard screen --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think
```

La réponse donne les catégories trouvées, avec leur degré :

```json
{"findings":[{"category":"gambling","grade":"explicit"}]}
```

Liste vide : rien trouvé dans les catégories demandées. Si le modèle ne répond pas, ou
répond mal, le programme échoue (code 2) : le nœud garde le contenu caché.

Langue, traduction et correction, avec le même modèle (messages de la version 2) :

```sh
M="--model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think"
echo '{"version":2,"id":"1","text":"Vamos jogar futebol no sábado?"}' | nodus-guard language $M
echo '{"version":2,"id":"2","text":"Vamos jogar futebol no sábado?","to":"fr"}' | nodus-guard translate $M
echo '{"version":2,"id":"3","text":"Je sui allé o cinéma."}' | nodus-guard correct $M
```

Réponses : `{"id":"1","lang":"pt","score":…}`, `{"id":"2","text":"…","from":"pt"}`,
`{"id":"3","text":"Je suis allé au cinéma.","doubts":[]}`. `doubts` : les passages où le
modèle n'est pas sûr (caractères `start` à `end` du texte corrigé).

## 4. Brancher un nœud B2

Dans le réglage du nœud (transport T1, PR 193 de B2) :

```json
{
  "kind": "command",
  "program": "/chemin/de/nodus-guard",
  "args": ["screen", "--model-url", "http://127.0.0.1:11434/v1", "--model", "qwen3.5", "--no-think", "--vision-model", "gemma4"],
  "timeout_s": 60
}
```

## 5. Ou le lancer comme service (T2)

Le service tourne en continu et répond en HTTP (PR 263 de B2). Sur l'ordinateur du nœud,
une socket Unix suffit :

```sh
nodus-guard serve --listen unix:$HOME/.nodus-guard.sock \
  --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think --vision-model gemma4
```

Réglage du nœud : `{"kind": "http", "address": "unix:/home/vous/.nodus-guard.sock", "timeout_s": 60}`.

Pour le réseau du foyer, écoutez sur une adresse et donnez une clé au service et au
nœud, dans la variable `B2_AI_KEY` :

```sh
B2_AI_KEY=<une longue clé au hasard> nodus-guard serve --listen [::]:8090 --model-url … --model …
```

Sans clé, le service refuse d'écouter sur le réseau. Un client d'une autre machine ne
peut pas faire lire au service un fichier par son chemin (`source: path`) : les
catégories du fichier restent non vérifiées ; il envoie le fichier lui-même
(`source: data`). Pour changer un réglage, redémarrez le service : les modèles restent
chargés dans Ollama.

## 6. Ou en faire un nœud d'analyse (T3, pour les téléphones)

Le téléphone envoie ses demandes en messages privés B2 au nœud d'analyse. nodus-guard
pilote un nœud B2 à lui, sur la même machine, par `b2 mcp --allow-send`.

1. Installez `b2` sur la machine du service et créez son nœud (son propre compte B2).
2. Lancez :

   ```sh
   nodus-guard agent --client <empreinte du nœud du téléphone> \
     --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think --vision-model gemma4
   ```

   Répétez `--client` pour chaque nœud qui peut demander. Un nœud qui n'est pas listé
   est ignoré.
3. Dans le réglage du nœud du téléphone :
   `{"kind": "agent", "fingerprint": "<empreinte du nœud d'analyse>", "timeout_s": 120}`.

Une fois la réponse envoyée, nodus-guard efface du nœud d'analyse la demande et la
réponse. Il efface chaque fichier reçu dès qu'il l'a lu (`b2_delete_files`, B2 0.33
ou plus récent).

## Réglages

| Option | Sens |
| --- | --- |
| `--model-url` | Adresse de l'API du serveur. |
| `--model` | Nom du modèle sur ce serveur. |
| `--api-key-env` | Nom de la variable d'environnement qui contient la clé d'accès du serveur, s'il en faut une. |
| `--model-timeout-s` | Attente maximale du modèle (25 s par défaut). Avec les images, mettez le `timeout_s` du nœud au double ou plus. |
| `--no-think` | Demande à un modèle qui raisonne (Qwen 3.5…) de répondre sans réfléchir d'abord. Sur la machine du labo, Qwen 3.5 répond alors en 1 s environ au lieu de 8 à 53 s, avec les mêmes réponses. La requête porte alors les champs de `--no-think-fields`. |
| `--no-think-fields` | Les champs qui coupent la réflexion, en objet JSON. Par défaut : `{"think": false, "reasoning_effort": "none", "chat_template_kwargs": {"enable_thinking": false}}`, les interrupteurs d'Ollama, d'OpenAI, et de llama-server ou vLLM. Si votre serveur refuse un champ qu'il ne connaît pas, gardez seulement le sien, par exemple `--no-think-fields '{"think": false}'` pour Ollama. |
| `--request-fields` | Champs ajoutés à chaque requête au modèle, en objet JSON. Par défaut : `{"temperature": 0, "response_format": {"type": "json_object"}}` (toujours la même réponse, en objet JSON). Si votre serveur refuse un champ, retirez-le, par exemple `--request-fields '{"temperature": 0}'`. |
| `--policy` | Un fichier avec la consigne écrite donnée au modèle (par défaut : `policy/text.txt` du dépôt, intégré au programme). Modifiez une copie et donnez-la ici : pas de nouvelle compilation. |
| `--vision-model` | Modèle de vision sur le même serveur, pour les images (`gemma4`). Sans lui, les images restent cachées. |
| `--image-policy` | Consigne écrite pour les images (par défaut : `policy/image.txt`). |
| `--image-types` | Types d'images donnés au modèle de vision, séparés par des virgules (`image/jpeg,image/png`). Une image d'un autre type n'est pas envoyée : elle reste cachée, « non vérifiée ». Par défaut : toutes les images. Réglez-le selon ce que lit votre modèle de vision. |
| `--language-prompt`, `--translate-prompt`, `--correct-prompt` | Consignes de `language`, `translate`, `correct` (par défaut : `policy/language.txt`, `translate.txt`, `correct.txt`). |
| `--framing` | Les textes mis autour de chaque contenu donné au modèle, comme « Message to screen: » (par défaut : `policy/framing.txt`, intégré). Le fichier explique ses sections. Modifiez une copie et donnez-la ici : pas de nouvelle compilation. |
| `--max-text-chars` | Plus long texte accepté par `language`, `translate` et `correct`, en caractères (8000 par défaut). Un texte plus long est refusé. Réglez-le selon ce que votre modèle traite bien. |
| `--languages` | Langues annoncées dans les capacités, séparées par des virgules. Aucune par défaut : le service ne sait pas quelles langues votre modèle lit bien. N'indiquez que celles essayées avec votre modèle. Avec Qwen 3.5, `fr,en,de,es,it,pt,ar` ont été essayées sur la machine du labo. Les autres langues marchent aussi, moins sûrement. |
| `--remote` | Obligatoire quand le serveur n'est pas sur cette machine : le contenu en sort alors, et les capacités disent `"remote": true`. |

Sans `--model-url` ni `--model`, seules les données personnelles sont vérifiées (sans
modèle). Les données personnelles sont toujours vérifiées aussi par des règles :
téléphone, courriel, position.

Rien du contenu n'est gardé.
