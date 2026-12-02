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
- `media_of`: the kind of part a media type is.

Files are not read yet: a content with a file leaves every category unchecked.

## Used by

`nodus-guard`.
