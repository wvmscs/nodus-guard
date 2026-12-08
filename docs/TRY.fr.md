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

## Réglages

| Option | Sens |
| --- | --- |
| `--model-url` | Adresse de l'API du serveur. |
| `--model` | Nom du modèle sur ce serveur. |
| `--api-key-env` | Nom de la variable d'environnement qui contient la clé d'accès du serveur, s'il en faut une. |
| `--model-timeout-s` | Attente maximale du modèle (25 s par défaut). Avec les images, mettez le `timeout_s` du nœud au double ou plus. |
| `--no-think` | Demande à un modèle qui raisonne (Qwen 3.5…) de répondre sans réfléchir d'abord. Sur hiha, Qwen 3.5 répond alors en 1 s environ au lieu de 8 à 53 s, avec les mêmes réponses. |
| `--policy` | Un fichier avec la consigne écrite donnée au modèle (par défaut : `policy/text.txt` du dépôt, intégré au programme). Modifiez une copie et donnez-la ici : pas de nouvelle compilation. |
| `--vision-model` | Modèle de vision sur le même serveur, pour les images (`gemma4`). Sans lui, les images restent cachées. |
| `--image-policy` | Consigne écrite pour les images (par défaut : `policy/image.txt`). |
| `--remote` | Obligatoire quand le serveur n'est pas sur cette machine : le contenu en sort alors, et les capacités disent `"remote": true`. |

Sans `--model-url` ni `--model`, seules les données personnelles sont vérifiées (sans
modèle). Les données personnelles sont toujours vérifiées aussi par des règles :
téléphone, courriel, position.

Rien du contenu n'est gardé.
