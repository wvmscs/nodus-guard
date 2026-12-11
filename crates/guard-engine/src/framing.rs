// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! How a content is framed for the model (the user message): texts, not code. Shipped in
//! `policy/framing.txt`; the operator may give another file (`--framing`).

/// The framing built in (`policy/framing.txt` of the repository).
pub const DEFAULT_FRAMING: &str = include_str!("../../../policy/framing.txt");

/// The sections of a framing file, in the order of [`Framing`]'s fields.
const SECTIONS: [&str; 7] = [
    "context",
    "context_item",
    "message",
    "image",
    "language",
    "translate",
    "correct",
];

/// The texts around a content given to a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Framing {
    /// Before the earlier messages of a conversation.
    pub context: String,
    /// One earlier message: `{text}`.
    pub context_item: String,
    /// The message to screen: `{text}`.
    pub message: String,
    /// Before an image: `{caption}`.
    pub image: String,
    /// The text of `language`: `{text}`.
    pub language: String,
    /// The text of `translate`: `{text}`.
    pub translate: String,
    /// The text of `correct`: `{text}`.
    pub correct: String,
}

impl Default for Framing {
    /// The framing built in.
    fn default() -> Framing {
        // A test checks that the shipped file parses.
        Framing::parse(DEFAULT_FRAMING).unwrap_or_else(|e| panic!("policy/framing.txt: {e}"))
    }
}

impl Framing {
    /// Reads a framing file: sections `[name]`, each to the next; lines before the first
    /// section are notes. Every section of [`SECTIONS`] is required, once.
    pub fn parse(text: &str) -> Result<Framing, String> {
        let mut found: Vec<(String, Vec<&str>)> = Vec::new();
        for line in text.lines() {
            let header = line
                .trim()
                .strip_prefix('[')
                .and_then(|l| l.strip_suffix(']'))
                .filter(|n| SECTIONS.contains(n));
            match (header, found.last_mut()) {
                (Some(name), _) => {
                    if found.iter().any(|(n, _)| n == name) {
                        return Err(format!("section [{name}] given twice"));
                    }
                    found.push((name.to_owned(), Vec::new()));
                }
                (None, Some((_, lines))) => lines.push(line),
                (None, None) => {}
            }
        }
        let mut get = |name: &str| -> Result<String, String> {
            let i = found
                .iter()
                .position(|(n, _)| n == name)
                .ok_or_else(|| format!("section [{name}] is missing"))?;
            let (_, lines) = found.swap_remove(i);
            Ok(lines.join("\n").trim_matches('\n').to_owned())
        };
        let f = Framing {
            context: get("context")?,
            context_item: get("context_item")?,
            message: get("message")?,
            image: get("image")?,
            language: get("language")?,
            translate: get("translate")?,
            correct: get("correct")?,
        };
        // Without its place holder, a section would send no content: the model could then
        // answer « nothing found » for a content it never saw.
        for (name, text, holder) in [
            ("context_item", &f.context_item, "{text}"),
            ("message", &f.message, "{text}"),
            ("image", &f.image, "{caption}"),
            ("language", &f.language, "{text}"),
            ("translate", &f.translate, "{text}"),
            ("correct", &f.correct, "{text}"),
        ] {
            if !text.contains(holder) {
                return Err(format!("section [{name}] has no {holder}"));
            }
        }
        Ok(f)
    }
}

/// The lines just before and just after the line of `{text}` in `template` (such as
/// `<<<` and `>>>`): a model may copy them around its answer, and they are taken off.
pub fn marks(template: &str) -> (Option<&str>, Option<&str>) {
    let lines: Vec<&str> = template.lines().collect();
    let Some(i) = lines.iter().position(|l| l.trim() == "{text}") else {
        return (None, None);
    };
    let before = i
        .checked_sub(1)
        .map(|j| lines[j].trim())
        .filter(|l| !l.is_empty());
    let after = lines.get(i + 1).map(|l| l.trim()).filter(|l| !l.is_empty());
    (before, after)
}

/// `template` with `{name}` replaced by `value`.
pub fn fill(template: &str, name: &str, value: &str) -> String {
    template.replace(&format!("{{{name}}}"), value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_framing_parses() {
        let f = Framing::default();
        assert_eq!(
            f.context,
            "Earlier messages of the conversation (context only):"
        );
        assert_eq!(
            fill(&f.message, "text", "hi"),
            "Message to screen:\n<<<\nhi\n>>>"
        );
        assert_eq!(
            fill(&f.image, "caption", "a.png"),
            "Caption or file name:\n<<<\na.png\n>>>\nImage to screen:"
        );
        assert_eq!(fill(&f.language, "text", "x"), "Message:\n<<<\nx\n>>>");
    }

    #[test]
    fn a_section_without_its_place_holder_is_an_error() {
        let no_text = DEFAULT_FRAMING.replacen("Message to screen:\n<<<\n{text}", "Message:", 1);
        let e = Framing::parse(&no_text).unwrap_err();
        assert!(e.contains("[message]") && e.contains("{text}"), "{e}");
        let no_caption = DEFAULT_FRAMING.replace("{caption}", "x");
        assert!(Framing::parse(&no_caption)
            .unwrap_err()
            .contains("{caption}"));
    }

    #[test]
    fn the_marks_around_the_text_are_found() {
        let f = Framing::default();
        assert_eq!(marks(&f.correct), (Some("<<<"), Some(">>>")));
        assert_eq!(marks("A {text}"), (None, None));
        assert_eq!(marks("[[\n{text}\n]]"), (Some("[["), Some("]]")));
    }

    #[test]
    fn a_missing_or_repeated_section_is_an_error() {
        let e = Framing::parse("[context]\nA\n").unwrap_err();
        assert!(e.contains("[context_item]"), "{e}");
        let twice = format!("{DEFAULT_FRAMING}\n[message]\nB\n");
        assert!(Framing::parse(&twice).unwrap_err().contains("twice"));
    }
}
