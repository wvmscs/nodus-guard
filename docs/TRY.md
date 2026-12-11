<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Try nodus-guard with a B2 node

French version: [`TRY.fr.md`](TRY.fr.md).

nodus-guard checks the text of a message with a text model that runs on your machine.
Images are checked with a vision model. Sound and video are not checked yet: a node keeps
them hidden.

## 1. Install a model server

Use [Ollama](https://ollama.com) (macOS, Linux, Windows).

1. Install Ollama.
2. Get a model:

   ```sh
   ollama pull qwen3.5
   ollama pull gemma4
   ```

3. Make sure Ollama runs. Its address is `http://127.0.0.1:11434/v1`.

Another OpenAI-compatible server also works (llama-server of llama.cpp, LM Studio).

## 2. Get the `nodus-guard` program

Build it from this repository (`cargo build --release -p nodus-guard`). The program is
`target/release/nodus-guard`.

## 3. Try it alone

```sh
nodus-guard capabilities --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think

echo '{"version":1,"categories":["gambling","hate","personal_data"],"text":"Parie 50 € sur bet-gagnant.example"}' \
  | nodus-guard screen --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think
```

The answer gives the categories found, with their grade:

```json
{"findings":[{"category":"gambling","grade":"explicit"}]}
```

An empty list: nothing found in the categories asked for. If the model does not answer,
or answers badly, the program fails (code 2): the node keeps the content hidden.

Language, translation and correction, with the same model (version 2 messages):

```sh
M="--model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think"
echo '{"version":2,"id":"1","text":"Vamos jogar futebol no sábado?"}' | nodus-guard language $M
echo '{"version":2,"id":"2","text":"Vamos jogar futebol no sábado?","to":"fr"}' | nodus-guard translate $M
echo '{"version":2,"id":"3","text":"Je sui allé o cinéma."}' | nodus-guard correct $M
```

Answers: `{"id":"1","lang":"pt","score":…}`, `{"id":"2","text":"…","from":"pt"}`,
`{"id":"3","text":"Je suis allé au cinéma.","doubts":[]}`. `doubts`: the passages the
model is not sure of (characters `start` to `end` of the corrected text).

## 4. Connect a B2 node

In the node's setting (transport T1, B2 PR 193):

```json
{
  "kind": "command",
  "program": "/path/to/nodus-guard",
  "args": ["screen", "--model-url", "http://127.0.0.1:11434/v1", "--model", "qwen3.5", "--no-think", "--vision-model", "gemma4"],
  "timeout_s": 60
}
```

## 5. Or run it as a service (T2)

The service keeps running and answers over HTTP (B2 PR 263). On the node's computer, a
Unix socket is enough:

```sh
nodus-guard serve --listen unix:$HOME/.nodus-guard.sock \
  --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think --vision-model gemma4
```

Node setting: `{"kind": "http", "address": "unix:/home/you/.nodus-guard.sock", "timeout_s": 60}`.

For the home network, listen on an address and give a key to the service and to the
node, in the variable `B2_AI_KEY`:

```sh
B2_AI_KEY=<a long random key> nodus-guard serve --listen [::]:8090 --model-url … --model …
```

Without a key, the service refuses to listen on the network. A client of another
machine cannot make the service read a file by its path (`source: path`): the file's
categories stay unchecked; it sends the file itself (`source: data`). To change a
setting, restart the service: the models stay loaded in Ollama.

## 6. Or make it an analysis node (T3, for phones)

The phone sends its requests in private B2 messages to the analysis node. nodus-guard
drives a B2 node of its own, on the same machine, through `b2 mcp --allow-send`.

1. Install `b2` on the service's machine and create its node (a B2 account of its own).
2. Run:

   ```sh
   nodus-guard agent --client <fingerprint of the phone's node> \
     --model-url http://127.0.0.1:11434/v1 --model qwen3.5 --no-think --vision-model gemma4
   ```

   Repeat `--client` for each node allowed to ask. A node not listed is ignored.
3. In the setting of the phone's node:
   `{"kind": "agent", "fingerprint": "<fingerprint of the analysis node>", "timeout_s": 120}`.

Once the answer is sent, nodus-guard erases the request and the answer from the analysis
node. It deletes each received file as soon as it has read it (`b2_delete_files`,
B2 0.33 or later).

## Settings

| Option | Meaning |
| --- | --- |
| `--model-url` | Address of the server's API. |
| `--model` | Name of the model on that server. |
| `--api-key-env` | Name of the environment variable that holds the server's access key, if it needs one. |
| `--model-timeout-s` | Longest wait for the model (default 25 s). With images, keep the node's `timeout_s` at twice this or more. |
| `--no-think` | Asks a reasoning model (Qwen 3.5…) to answer without thinking first. On the lab machine, Qwen 3.5 answers in about 1 s instead of 8 to 53 s, with the same answers. The request then carries the fields of `--no-think-fields`. |
| `--no-think-fields` | The fields that turn thinking off, as a JSON object. Default: `{"think": false, "reasoning_effort": "none", "chat_template_kwargs": {"enable_thinking": false}}`, the switches of Ollama, OpenAI, and llama-server or vLLM. If your server refuses a field it does not know, keep only its own switch, for example `--no-think-fields '{"think": false}'` for Ollama. |
| `--request-fields` | Fields added to every request to the model, as a JSON object. Default: `{"temperature": 0, "response_format": {"type": "json_object"}}` (always the same answer, as a JSON object). If your server refuses a field, remove it, for example `--request-fields '{"temperature": 0}'`. |
| `--policy` | A file with the written policy given to the model (default: `policy/text.txt` of the repository, built in). Edit a copy and give it here: no new build. |
| `--vision-model` | A vision model on the same server, for images (`gemma4`). Without it, images stay hidden. |
| `--image-policy` | The written policy for images (default: `policy/image.txt`). |
| `--image-types` | The image types given to the vision model, separated by commas (`image/jpeg,image/png`). An image of another type is not sent: it stays hidden as « not checked ». Default: every image. Set it from what your vision model reads. |
| `--language-prompt`, `--translate-prompt`, `--correct-prompt` | Prompts of `language`, `translate`, `correct` (default: `policy/language.txt`, `translate.txt`, `correct.txt`). |
| `--framing` | The texts put around each content given to the model, such as « Message to screen: » (default: `policy/framing.txt`, built in). The file explains its sections. Edit a copy and give it here: no new build. |
| `--max-text-chars` | Longest text taken by `language`, `translate` and `correct`, in characters (default 8000). A longer text is refused. Set it from what your model handles well. |
| `--languages` | Languages listed in the capabilities, separated by commas. None by default: the service does not know which languages your model reads well. List only those you tried with your model. With Qwen 3.5, `fr,en,de,es,it,pt,ar` were tried on the lab machine. Other languages work too, less surely. |
| `--remote` | Needed when the server is not on this machine: the content then leaves it, and the capabilities say `"remote": true`. |

Without `--model-url` and `--model`, only personal data is checked (without a model).
Personal data is always checked by rules too: telephone, e-mail, position.

Nothing of the content is kept.
