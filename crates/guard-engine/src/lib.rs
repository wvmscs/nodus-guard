// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! The screening cascade of nodus-guard.
//!
//! A content has parts: its text (always, possibly empty) and its file, when there is one
//! (image, sound, video). Each [`Detector`] says which categories it checks on which kind
//! of part. A requested category is checked only when every part of the content was
//! checked for it by a detector that ran without error; otherwise it is `unchecked`, and
//! the node keeps the content hidden. Never "nothing found" by default.
//!
//! When several detectors find the same category, the highest grade is kept
//! (`explicit` above `ordinary` above `recognised`), with the highest score.
//!
//! The cascade reads the content and keeps nothing of it.

use std::collections::BTreeMap;
use std::time::Instant;

use guard_wire::v2::{self, Finding, Media, ScreenAnswer, ScreenRequest, Status};
use guard_wire::{Category, Grade};

pub mod llm;
/// URLs, as the HTTP client reads them.
pub use ureq::http::Uri;
pub mod personal;

/// What a detector reads.
pub struct Part<'a> {
    pub media: Media,
    /// The text, for a text part.
    pub text: &'a str,
    /// Earlier messages of the conversation (text parts, `harassment` only).
    pub context: &'a [String],
}

/// One detector of the cascade.
pub trait Detector: Send + Sync {
    /// Its name, written in the answer's `model` when it found something.
    fn name(&self) -> &str;
    /// The categories it checks on a part of this kind.
    fn covers(&self, media: Media) -> &[Category];
    /// Its findings on a part, among `wanted`. An error: nothing checked by it.
    fn detect(&self, part: &Part<'_>, wanted: &[Category]) -> Result<Vec<Finding>, String>;
}

/// The kind of part a file is, from its media type.
pub fn media_of(mime: &str) -> Option<Media> {
    let top = mime.split('/').next().unwrap_or_default();
    match top.to_ascii_lowercase().as_str() {
        "image" => Some(Media::Image),
        "audio" => Some(Media::Audio),
        "video" => Some(Media::Video),
        "text" => Some(Media::Text),
        _ => None,
    }
}

/// Personal data found without a model: telephone, e-mail, position, link to a map. All
/// are `explicit` (the specification: "téléphone, adresse, position précise").
pub struct PersonalRules;

impl Detector for PersonalRules {
    fn name(&self) -> &str {
        "rules-personal"
    }

    fn covers(&self, media: Media) -> &[Category] {
        match media {
            Media::Text => &[Category::PersonalData],
            _ => &[],
        }
    }

    fn detect(&self, part: &Part<'_>, wanted: &[Category]) -> Result<Vec<Finding>, String> {
        if !wanted.contains(&Category::PersonalData) || personal::find(part.text).is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![Finding {
            category: Category::PersonalData,
            grade: Grade::Explicit,
            score: Some(1.0),
        }])
    }
}

/// The detectors, in the order they run.
pub struct Cascade {
    detectors: Vec<Box<dyn Detector>>,
}

impl Cascade {
    pub fn new(detectors: Vec<Box<dyn Detector>>) -> Cascade {
        Cascade { detectors }
    }

    /// What this build has: the rules without a model.
    pub fn standard() -> Cascade {
        Cascade::new(vec![Box::new(PersonalRules)])
    }

    /// The categories checked on every part of the given kind.
    pub fn categories(&self, media: Media) -> Vec<Category> {
        Category::ALL
            .into_iter()
            .filter(|c| self.detectors.iter().any(|d| d.covers(media).contains(c)))
            .collect()
    }

    /// Screens a request (already validated). A file is not opened yet: no detector
    /// reads files, so its categories stay unchecked.
    pub fn screen(&self, req: &ScreenRequest) -> ScreenAnswer {
        let start = Instant::now();
        let text = Part {
            media: Media::Text,
            text: &req.text,
            context: &req.context,
        };
        let file_media = req.media.as_ref().map(|m| media_of(&m.mime));

        let mut found: BTreeMap<Category, Finding> = BTreeMap::new();
        let mut text_checked: Vec<Category> = Vec::new();
        let mut names: Vec<&str> = Vec::new();
        for d in &self.detectors {
            let wanted: Vec<Category> = req
                .categories
                .iter()
                .copied()
                .filter(|c| d.covers(Media::Text).contains(c))
                .collect();
            if wanted.is_empty() {
                continue;
            }
            // An error leaves its categories unchecked; the reason is not the content.
            let Ok(findings) = d.detect(&text, &wanted) else {
                continue;
            };
            text_checked.extend(&wanted);
            if !findings.is_empty() && !names.contains(&d.name()) {
                names.push(d.name());
            }
            for f in findings
                .into_iter()
                .filter(|f| wanted.contains(&f.category))
            {
                found
                    .entry(f.category)
                    .and_modify(|old| *old = stronger(*old, f))
                    .or_insert(f);
            }
        }

        let unchecked: Vec<Category> = req
            .categories
            .iter()
            .copied()
            .filter(|c| {
                let text_ok = text_checked.contains(c);
                // A file of an unknown kind, or any file for now, is not checked.
                let file_ok = file_media.is_none();
                !(text_ok && file_ok)
            })
            .collect();

        ScreenAnswer {
            version: v2::VERSION,
            id: req.id.clone(),
            status: Status::Analysed,
            findings: found.into_values().collect(),
            unchecked,
            lang: None,
            model: (!names.is_empty()).then(|| names.join("+")),
            duration_ms: Some(start.elapsed().as_millis() as u64),
            reason: None,
            retry_after_s: None,
        }
    }
}

/// The stronger of two findings of one category.
fn stronger(a: Finding, b: Finding) -> Finding {
    let score = match (a.score, b.score) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    };
    let grade = a.grade.max(b.grade);
    Finding {
        category: a.category,
        grade,
        score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use guard_wire::v2::{MediaRef, Source};

    fn request(categories: &[Category], text: &str) -> ScreenRequest {
        ScreenRequest {
            version: v2::VERSION,
            id: "r1".into(),
            categories: categories.to_vec(),
            text: text.into(),
            lang: None,
            context: Vec::new(),
            media: None,
        }
    }

    #[test]
    fn finds_personal_data_in_a_text() {
        let a = Cascade::standard().screen(&request(
            &[Category::PersonalData],
            "appelle-moi au 06 12 34 56 78",
        ));
        assert_eq!(a.status, Status::Analysed);
        assert!(a.unchecked.is_empty());
        assert_eq!(a.findings.len(), 1);
        assert_eq!(a.findings[0].grade, Grade::Explicit);
        assert_eq!(a.model.as_deref(), Some("rules-personal"));
        assert_eq!(a.id, "r1");
    }

    #[test]
    fn a_clean_text_is_checked_and_clean() {
        let a = Cascade::standard().screen(&request(&[Category::PersonalData], "à demain"));
        assert!(a.findings.is_empty() && a.unchecked.is_empty());
        assert_eq!(a.model, None);
    }

    #[test]
    fn categories_without_a_detector_are_unchecked() {
        let a = Cascade::standard().screen(&request(
            &[Category::Nudity, Category::PersonalData, Category::Hate],
            "bonjour",
        ));
        assert_eq!(a.unchecked, [Category::Nudity, Category::Hate]);
        assert!(a.to_v1().is_err());
    }

    #[test]
    fn a_file_leaves_everything_unchecked_until_it_is_read() {
        let mut r = request(&[Category::PersonalData], "photo.jpg");
        r.media = Some(MediaRef {
            mime: "image/jpeg".into(),
            size: 1,
            sha256: String::new(),
            source: Source::Path("/x".into()),
        });
        assert_eq!(
            Cascade::standard().screen(&r).unchecked,
            [Category::PersonalData]
        );
    }

    struct Fixed(&'static str, Grade, Option<f32>);
    impl Detector for Fixed {
        fn name(&self) -> &str {
            self.0
        }
        fn covers(&self, _: Media) -> &[Category] {
            &[Category::Hate]
        }
        fn detect(&self, _: &Part<'_>, _: &[Category]) -> Result<Vec<Finding>, String> {
            if self.0 == "broken" {
                return Err("down".into());
            }
            Ok(vec![Finding {
                category: Category::Hate,
                grade: self.1,
                score: self.2,
            }])
        }
    }

    #[test]
    fn the_strongest_finding_wins() {
        let c = Cascade::new(vec![
            Box::new(Fixed("a", Grade::Recognised, Some(0.9))),
            Box::new(Fixed("b", Grade::Explicit, Some(0.4))),
        ]);
        let a = c.screen(&request(&[Category::Hate], "x"));
        assert_eq!(a.findings[0].grade, Grade::Explicit);
        assert_eq!(a.findings[0].score, Some(0.9));
        assert_eq!(a.model.as_deref(), Some("a+b"));
    }

    #[test]
    fn a_failing_detector_checks_nothing() {
        let c = Cascade::new(vec![Box::new(Fixed("broken", Grade::Explicit, None))]);
        let a = c.screen(&request(&[Category::Hate], "x"));
        assert_eq!(a.unchecked, [Category::Hate]);
        assert!(a.findings.is_empty());
    }

    #[test]
    fn kinds_of_files() {
        assert_eq!(media_of("image/jpeg"), Some(Media::Image));
        assert_eq!(media_of("Video/mp4"), Some(Media::Video));
        assert_eq!(media_of("application/pdf"), None);
        assert_eq!(
            Cascade::standard().categories(Media::Text),
            [Category::PersonalData]
        );
        assert!(Cascade::standard().categories(Media::Image).is_empty());
    }
}
