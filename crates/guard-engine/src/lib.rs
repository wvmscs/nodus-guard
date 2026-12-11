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

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Instant;

use guard_wire::v2::{self, Finding, Media, MediaRef, ScreenAnswer, ScreenRequest, Source, Status};
use guard_wire::{Category, Grade};

pub mod framing;
pub mod llm;
/// URLs, as the HTTP client reads them.
pub use ureq::http::Uri;
pub mod personal;
pub mod text;

/// What a detector reads.
pub struct Part<'a> {
    pub media: Media,
    /// The text, for a text part.
    pub text: &'a str,
    /// Earlier messages of the conversation (text parts, `harassment` only).
    pub context: &'a [String],
    /// The file's bytes, for an image, sound or video part; empty for a text part.
    pub data: &'a [u8],
    /// The file's media type (`image/jpeg`…); empty for a text part.
    pub mime: &'a str,
    /// The same file in standard base64, when the request gave it so (`source: data`)
    /// and it was checked: a model server that reads base64 gets it as it is.
    pub base64: Option<&'a str>,
}

/// Largest file read, in bytes (the largest file of B2).
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// The file of a request, in memory only: its bytes (borrowed from the request when it
/// came as bytes), and its base64 when it came so.
struct File<'r> {
    data: Cow<'r, [u8]>,
    base64: Option<&'r str>,
}

/// Reads the file of a request into memory, never anywhere else. `parts`: the parts of a
/// `multipart/form-data` request (name, bytes), for [`Source::Part`].
fn read_file<'r>(
    media: &'r MediaRef,
    paths: bool,
    parts: &[(&str, &'r [u8])],
) -> Result<File<'r>, String> {
    let mut base64 = None;
    let data: Cow<'r, [u8]> = match &media.source {
        Source::Path(_) if !paths => return Err("file: no path from this client".into()),
        Source::Path(path) => {
            let size = std::fs::metadata(path)
                .map_err(|e| format!("file: {e}"))?
                .len();
            if size > MAX_FILE_BYTES {
                return Err(format!("file: {size} bytes, more than {MAX_FILE_BYTES}"));
            }
            Cow::Owned(std::fs::read(path).map_err(|e| format!("file: {e}"))?)
        }
        Source::Data(b64) => {
            use base64::Engine;
            // Checked before decoding: 4 characters of base64 for 3 bytes.
            if b64.len() as u64 / 4 * 3 > MAX_FILE_BYTES + 2 {
                return Err(format!("file: more than {MAX_FILE_BYTES} bytes"));
            }
            // Standard base64 with padding, nothing else: what decodes here is given
            // to a model as it is.
            let data = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|_| "file: bad base64".to_string())?;
            base64 = Some(b64.as_str());
            Cow::Owned(data)
        }
        Source::Part(name) => {
            let Some((_, bytes)) = parts.iter().find(|(n, _)| n == name) else {
                return Err("file: no part of this name".into());
            };
            // The bytes came as they are: their size must be the one announced.
            if bytes.len() as u64 != media.size {
                return Err("file: size differs".into());
            }
            Cow::Borrowed(*bytes)
        }
        Source::Blossom(_) => return Err("file: Blossom is not read yet".into()),
        Source::B2File(_) => return Err("file: a B2 file is read by the analysis node".into()),
    };
    if data.is_empty() {
        return Err("file: empty".into());
    }
    if data.len() as u64 > MAX_FILE_BYTES {
        return Err(format!("file: more than {MAX_FILE_BYTES} bytes"));
    }
    // The node gives the file's SHA-256: another file is not checked.
    if !media.sha256.is_empty() {
        use sha2::{Digest, Sha256};
        let hex: String = Sha256::digest(&data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !hex.eq_ignore_ascii_case(media.sha256.trim()) {
            return Err("file: SHA-256 differs".into());
        }
    }
    Ok(File { data, base64 })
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
    paths: bool,
}

impl Cascade {
    pub fn new(detectors: Vec<Box<dyn Detector>>) -> Cascade {
        Cascade {
            detectors,
            paths: true,
        }
    }

    /// The same cascade, but a file given by its path is not read: a client on another
    /// machine must not make the service read the files of this one. Its categories stay
    /// unchecked.
    pub fn without_paths(mut self) -> Cascade {
        self.paths = false;
        self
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

    /// Screens a request (already validated): its text, and its file when there is one.
    /// The file is read into memory only when a detector checks its kind.
    pub fn screen(&self, req: &ScreenRequest) -> ScreenAnswer {
        self.screen_parts(req, &[])
    }

    /// [`Cascade::screen`] for a `multipart/form-data` request: `parts` holds the parts
    /// other than the request (name, bytes), read by [`Source::Part`].
    pub fn screen_parts(&self, req: &ScreenRequest, parts: &[(&str, &[u8])]) -> ScreenAnswer {
        let start = Instant::now();
        let mut found: BTreeMap<Category, Finding> = BTreeMap::new();
        let mut names: Vec<&str> = Vec::new();

        let text = Part {
            media: Media::Text,
            text: &req.text,
            context: &req.context,
            data: &[],
            mime: "",
            base64: None,
        };
        let text_checked = self.run(&text, &req.categories, &mut found, &mut names);

        // The file: checked only for the categories a detector checked on it.
        let file_checked: Option<Vec<Category>> = req.media.as_ref().map(|m| {
            match media_of(&m.mime) {
                Some(kind) if kind != Media::Text && !self.categories(kind).is_empty() => {
                    match read_file(m, self.paths, parts) {
                        Ok(file) => {
                            let part = Part {
                                media: kind,
                                text: &req.text,
                                context: &[],
                                data: &file.data,
                                mime: &m.mime,
                                base64: file.base64,
                            };
                            self.run(&part, &req.categories, &mut found, &mut names)
                        }
                        // The reason is not the content: nothing checked on the file.
                        Err(_) => Vec::new(),
                    }
                }
                _ => Vec::new(),
            }
        });

        let unchecked: Vec<Category> = req
            .categories
            .iter()
            .copied()
            .filter(|c| {
                let text_ok = text_checked.contains(c);
                let file_ok = file_checked.as_ref().is_none_or(|f| f.contains(c));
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

    /// Runs the detectors of a part; returns the categories checked on it.
    fn run<'s>(
        &'s self,
        part: &Part<'_>,
        asked: &[Category],
        found: &mut BTreeMap<Category, Finding>,
        names: &mut Vec<&'s str>,
    ) -> Vec<Category> {
        let mut checked = Vec::new();
        for d in &self.detectors {
            let wanted: Vec<Category> = asked
                .iter()
                .copied()
                .filter(|c| d.covers(part.media).contains(c))
                .collect();
            if wanted.is_empty() {
                continue;
            }
            // An error leaves its categories unchecked; the reason is not the content.
            let Ok(findings) = d.detect(part, &wanted) else {
                continue;
            };
            checked.extend(&wanted);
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
        checked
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

    /// Checks every category of a text (finds nothing) and of an image (nudity when
    /// the file starts with "nu").
    struct Eye;
    impl Detector for Eye {
        fn name(&self) -> &str {
            "eye"
        }
        fn covers(&self, media: Media) -> &[Category] {
            match media {
                Media::Text | Media::Image => &Category::ALL,
                _ => &[],
            }
        }
        fn detect(&self, part: &Part<'_>, _: &[Category]) -> Result<Vec<Finding>, String> {
            if part.media == Media::Text {
                return Ok(Vec::new());
            }
            assert_eq!(part.mime, "image/png");
            Ok(if part.data.starts_with(b"nu") {
                vec![Finding {
                    category: Category::Nudity,
                    grade: Grade::Explicit,
                    score: None,
                }]
            } else {
                Vec::new()
            })
        }
    }

    fn with_file(source: Source) -> ScreenRequest {
        let mut r = request(&[Category::Nudity, Category::PersonalData], "a.png");
        r.media = Some(MediaRef {
            mime: "image/png".into(),
            size: 2,
            sha256: String::new(),
            source,
        });
        r
    }

    #[test]
    fn an_image_is_read_and_checked() {
        let c = Cascade::new(vec![Box::new(PersonalRules), Box::new(Eye)]);
        let a = c.screen(&with_file(Source::Data("bnU=".into()))); // "nu"
        assert!(a.unchecked.is_empty(), "{:?}", a.unchecked);
        assert_eq!(a.findings[0].category, Category::Nudity);
        assert_eq!(a.model.as_deref(), Some("eye"));

        let path = std::env::temp_dir().join(format!("nodus-guard-{}.png", std::process::id()));
        std::fs::write(&path, b"ok").unwrap();
        let a = c.screen(&with_file(Source::Path(path.display().to_string())));
        std::fs::remove_file(&path).unwrap();
        assert!(a.unchecked.is_empty() && a.findings.is_empty());

        // Unreadable: nothing checked on the file.
        let a = c.screen(&with_file(Source::Path("/no/such/file.png".into())));
        assert_eq!(a.unchecked, [Category::Nudity, Category::PersonalData]);
        // The file's SHA-256 is checked.
        let mut r = with_file(Source::Data("bnU=".into()));
        r.media.as_mut().unwrap().sha256 =
            "4d4e6c1d0f8a5ae09e75c3cfe3d0c2ad1ff4c6aa0f7d3c2e9a7d18df2f0b7f43".into();
        assert_eq!(c.screen(&r).unchecked.len(), 2, "wrong SHA-256");
        r.media.as_mut().unwrap().sha256 =
            "3086CF468CCCA87CC7840E0755947526A039EEA35F486002D7F1C53D7C58686A".into();
        assert!(c.screen(&r).unchecked.is_empty(), "right SHA-256");
        // No path from a client of another machine.
        let path = std::env::temp_dir().join(format!("nodus-guard-p{}.png", std::process::id()));
        std::fs::write(&path, b"ok").unwrap();
        let far = Cascade::new(vec![Box::new(PersonalRules), Box::new(Eye)]).without_paths();
        let a = far.screen(&with_file(Source::Path(path.display().to_string())));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(a.unchecked.len(), 2);
        // A sound: no detector reads it.
        let mut r = with_file(Source::Data("bnU=".into()));
        r.media.as_mut().unwrap().mime = "audio/ogg".into();
        assert_eq!(c.screen(&r).unchecked.len(), 2);
    }

    #[test]
    fn a_file_sent_as_bytes() {
        let c = Cascade::new(vec![Box::new(PersonalRules), Box::new(Eye)]);
        let r = with_file(Source::Part("file".into()));
        let a = c.screen_parts(&r, &[("file", b"nu")]);
        assert!(a.unchecked.is_empty(), "{:?}", a.unchecked);
        assert_eq!(a.findings[0].category, Category::Nudity);
        // No part of that name, or another size: nothing checked on the file.
        assert_eq!(c.screen_parts(&r, &[("other", b"nu")]).unchecked.len(), 2);
        assert_eq!(c.screen(&r).unchecked.len(), 2);
        assert_eq!(c.screen_parts(&r, &[("file", b"nu!")]).unchecked.len(), 2);
        // The SHA-256 is checked on the bytes received.
        let mut r = r;
        r.media.as_mut().unwrap().sha256 =
            "4d4e6c1d0f8a5ae09e75c3cfe3d0c2ad1ff4c6aa0f7d3c2e9a7d18df2f0b7f43".into();
        assert_eq!(c.screen_parts(&r, &[("file", b"nu")]).unchecked.len(), 2);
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
