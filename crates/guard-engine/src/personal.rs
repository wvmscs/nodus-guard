// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later
//! Personal data found without an AI, and their removal.
//!
//! Taken from `b2-guard` (nodus-retis PR 193, commit `765869f`, module `personal`), so that
//! the service finds what the node finds; keep both in step.
//!
//! These checks cost little and always run, also when no AI is available: telephone
//! numbers, e-mail addresses, geographic coordinates, links to a map or a position. A
//! street address or the name of a school needs a model.

use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;

/// What replaces a removed piece of personal data.
pub const MASK: &str = "▒▒▒";

fn patterns() -> &'static [Regex] {
    static P: OnceLock<Vec<Regex>> = OnceLock::new();
    P.get_or_init(|| {
        [
            // E-mail address.
            r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b",
            // Link to a map or a position.
            r"(?i)\b(?:https?://)?(?:www\.)?(?:maps\.google\.[a-z.]+|google\.[a-z.]+/maps|goo\.gl/maps|maps\.app\.goo\.gl|maps\.apple\.com|(?:www\.)?openstreetmap\.org|osm\.org|waze\.com)\S*",
            r"(?i)\bgeo:-?\d{1,3}(?:\.\d+)?,-?\d{1,3}(?:\.\d+)?\S*",
            // Geographic coordinates: two decimal numbers with at least 3 decimals.
            r"-?\b\d{1,3}\.\d{3,}\s*[,;]\s*-?\d{1,3}\.\d{3,}\b",
            // Telephone number: an optional international prefix, then 9 to 15 digits,
            // possibly cut by spaces, dots, dashes or brackets.
            r"(?:\+|\b00)?\(?\d(?:[\s.\-()]{0,2}\d){8,14}\b",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("personal data pattern"))
        .collect()
    })
}

/// The byte ranges of the personal data in `text`, in order, without overlap.
pub fn find(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = patterns()
        .iter()
        .flat_map(|p| p.find_iter(text).map(|m| m.range()))
        .collect();
    found.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in found {
        match out.last_mut() {
            Some(last) if r.start < last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// `text` with each range of `found` replaced by [`MASK`].
pub fn redact(text: &str, found: &[Range<usize>]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for r in found {
        out.push_str(&text[at..r.start]);
        out.push_str(MASK);
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masked(text: &str) -> String {
        redact(text, &find(text))
    }

    #[test]
    fn finds_telephone_numbers() {
        assert_eq!(masked("06 12 34 56 78"), MASK);
        assert_eq!(masked("tel: +33 6 12 34 56 78."), format!("tel: {MASK}."));
        assert_eq!(masked("0612345678 ok"), format!("{MASK} ok"));
        assert_eq!(masked("(555) 123-4567"), MASK);
    }

    #[test]
    fn finds_e_mail_and_positions() {
        assert_eq!(masked("écris à a.b@exemple.fr"), format!("écris à {MASK}"));
        assert_eq!(
            masked("je suis à 48.8566, 2.3522"),
            format!("je suis à {MASK}")
        );
        assert_eq!(
            masked("https://maps.app.goo.gl/AbC123 viens"),
            format!("{MASK} viens")
        );
        assert_eq!(masked("geo:48.85,2.35"), MASK);
        assert_eq!(
            masked("https://www.openstreetmap.org/#map=18/48.8/2.3"),
            MASK
        );
    }

    #[test]
    fn leaves_ordinary_text() {
        for t in [
            "rendez-vous à 18h30",
            "le score est 3-2",
            "version 0.32.0",
            "2026",
            "il fait 21.5 degrés",
            "",
        ] {
            assert!(find(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn overlapping_finds_are_merged() {
        let t = "maps.google.com/?q=48.8566,2.3522";
        assert_eq!(find(t), vec![0..t.len()]);
    }
}
