<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# guard-engine

The screening cascade of nodus-guard.

## Features

- `Detector`: a detector says which categories it checks on which kind of part (`Media`)
  and gives its findings on a `Part` (text, context). An error: nothing checked by it.
- `Cascade::screen`: a version 2 `ScreenRequest` in, a `ScreenAnswer` out. A requested
  category is checked only when every part of the content (the text; the file, when
  there is one) was checked for it by a detector that ran without error; otherwise it is
  `unchecked`. Several findings of one category: the highest grade, the highest score.
  `Cascade::standard()`: what this build has. `categories(media)`: for the capabilities.
- `PersonalRules`: personal data without a model (telephone, e-mail, position, link to a
  map), `explicit`; text only. `personal`: the patterns of `b2-guard`, with `redact`.
- `llm::PolicyLlm`: a text model behind an OpenAI-compatible server (Ollama,
  llama-server…), with the written policy of the specification (§4). For each category
  asked for, the model chooses `absent`, `recognised`, `present` (`ordinary`) or
  `extreme` (`explicit`). The earlier messages go to the model only for `harassment`. An
  answer that misses a category, or a server that fails: its categories stay unchecked.
  No proxy from the environment: the address is the operator's setting. The policy is
  the text file `policy/text.txt` (built in; the operator may give another file). The
  request fields are the operator's (`request_fields`, `no_think_fields`; defaults
  `DEFAULT_REQUEST_FIELDS`, `DEFAULT_NO_THINK_FIELDS`): the code adds no field of its own.
- `framing::Framing`: the texts around a content given to the model (`policy/framing.txt`
  built in, or the operator's file), with `{text}` and `{caption}`.
- `text::TextTools`: language, translation and correction (§5.7) with the same text
  model (`PolicyLlm::chat`). Prompts: `policy/language.txt`, `translate.txt`,
  `correct.txt`. Language codes are ISO 639-1 (a region such as `pt-BR` is dropped). The
  doubts of a correction are placed in the corrected text, in characters; a passage the
  model did not copy exactly covers the whole text, so the doubt is still shown. Texts
  of 8,000 characters at most by default (`TextTools::with_max_text_chars`). Without `from`, the language is asked first (a separate call); a translation into the language of the text makes no further call.
- `media_of`: the kind of part a media type is.

A file is read into memory (path, base64, or the bytes of a part given to
`Cascade::screen_parts`, 16 MiB at most) only when a detector checks its kind; the size
of a part and the SHA-256 are checked on the bytes. A model request is written once into
the buffer sent: the image is encoded in base64 straight into it, or copied there as the
request gave it (`source: data`, after the checks). `PolicyLlm` with `media: Image` is a vision model (policy `policy/image.txt`):
it gets the caption and the image, only of the types the operator lists (`only_types`;
empty: every image). Sound and video: no detector yet, unchecked.

## Used by

`nodus-guard`.
