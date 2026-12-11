// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Version 2: the unified interface (`cahier-des-charges-ia.md` §5).
//!
//! | Operation    | T2 (HTTP)               | T3 (B2 message)   |
//! | ------------ | ----------------------- | ----------------- |
//! | Capabilities | `GET /v2/capabilities`  | `ai.capabilities` |
//! | Screening    | `POST /v2/screen`       | `ai.screen`       |
//! | Language     | `POST /v2/language`     | `ai.language`     |
//! | Translation  | `POST /v2/translate`    | `ai.translate`    |
//! | Correction   | `POST /v2/correct`      | `ai.correct`      |
//!
//! Minimisation: a request carries the content and the categories wanted, never the
//! identity, the profile, the age or the correspondent.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{v1, Category, Grade};

/// Version of this interface.
pub const VERSION: u32 = 2;

/// At most this many earlier messages in [`ScreenRequest::context`].
pub const MAX_CONTEXT: usize = 10;

/// A kind of content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Media {
    Text,
    Image,
    Audio,
    Video,
}

/// A function of the service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Function {
    Screen,
    Language,
    Translate,
    Correct,
}

/// A model the service uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Model {
    pub name: String,
    pub version: String,
    pub media: Vec<Media>,
}

/// What the service can do. The node reads it at start and at each change of setting; a
/// category missing here stays "unchecked", and the content stays hidden.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Capabilities {
    pub version: u32,
    pub service: String,
    pub service_version: String,
    pub models: Vec<Model>,
    pub categories: Vec<Category>,
    pub media: Vec<Media>,
    /// Largest file accepted, in bytes.
    pub max_bytes: u64,
    /// Languages the service reads well (ISO 639-1).
    pub languages: Vec<String>,
    pub functions: Vec<Function>,
    /// True when content leaves the operator's machine (a cloud provider chosen by the
    /// operator). The app then warns the admin.
    #[serde(default)]
    pub remote: bool,
    /// True when the service reads a file sent as bytes: a `multipart/form-data` request
    /// (T2) with the part [`PART_REQUEST`] first, then the part that
    /// [`Source::Part`] names (B2 PR 278). Else the node sends the file in base64.
    #[serde(default)]
    pub multipart: bool,
}

/// The name of the part that holds the JSON of a `multipart/form-data` request (T2).
pub const PART_REQUEST: &str = "request";

/// The name of the part that holds the bytes of the file in a `multipart/form-data`
/// request (T2), as a B2 node sends it.
pub const PART_FILE: &str = "file";

/// Where the service reads a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A path readable by the service (T1, local T2).
    Path(String),
    /// The file itself, in base64 (remote T2, small files).
    Data(String),
    /// An encrypted file on Blossom (T3).
    Blossom(BlossomRef),
    /// A file the node sent to the analysis node just before, as an ordinary B2 file
    /// (T3): its name, as the analysis node receives it (B2 PR 263).
    B2File(String),
    /// The bytes of the file, in the part of this name of a `multipart/form-data`
    /// request (T2, B2 PR 278): no base64.
    Part(String),
}

/// A file on Blossom, encrypted like any B2 file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BlossomRef {
    pub sha256: String,
    pub key: String,
    pub servers: Vec<String>,
}

/// The file of a content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MediaRef {
    pub mime: String,
    pub size: u64,
    pub sha256: String,
    pub source: Source,
}

/// A content to screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScreenRequest {
    pub version: u32,
    /// Identifier of the request, given back in the answer. No link with the user.
    pub id: String,
    /// The categories the node wants (tolerance above 0).
    pub categories: Vec<Category>,
    /// The text of the message, or the name of the file. May be empty.
    pub text: String,
    /// The language of the text, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Up to ten earlier messages of the conversation, text only; sent only when
    /// `harassment` is asked for (progressive solicitation).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<String>,
    /// The file, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<MediaRef>,
}

/// The outcome of a screening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Analysed: `findings` and `unchecked` say what was found and what was not checked.
    Analysed,
    /// Nothing could be analysed; `reason` says why.
    Failed,
    /// Try again later, after `retry_after_s`.
    Busy,
}

/// A category found, with its grade and the confidence of the service.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    pub category: Category,
    pub grade: Grade,
    /// Confidence from 0 to 1, for the central study and the thresholds. The node does
    /// not decide with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f32>,
}

/// The answer to a [`ScreenRequest`]. A requested category neither found nor listed in
/// `unchecked` means: nothing found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScreenAnswer {
    pub version: u32,
    pub id: String,
    pub status: Status,
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// Categories asked for but not analysed (e.g. no model for this media).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unchecked: Vec<Category>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// The model used, written in the node's journal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Why nothing was analysed (`failed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When to try again (`busy`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_s: Option<u32>,
}

/// Why a version 2 answer cannot be given to a version 1 node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotChecked {
    /// The status is `failed` or `busy`.
    Status(Status),
    /// Some categories were not checked; version 1 cannot say so.
    Unchecked(Vec<Category>),
}

impl ScreenRequest {
    /// Checks the version and the size of the context.
    pub fn validate(&self) -> Result<(), ErrorBody> {
        if self.version != VERSION {
            return Err(ErrorBody::new("version"));
        }
        if self.context.len() > MAX_CONTEXT {
            return Err(ErrorBody::new("context"));
        }
        Ok(())
    }

    /// The version 2 request for a version 1 one.
    pub fn from_v1(id: impl Into<String>, r: &v1::Request) -> ScreenRequest {
        ScreenRequest {
            version: VERSION,
            id: id.into(),
            categories: r.categories.clone(),
            text: r.text.clone(),
            lang: None,
            context: Vec::new(),
            media: r.file.as_ref().map(|path| MediaRef {
                mime: r.mime.clone().unwrap_or_default(),
                size: 0,
                sha256: String::new(),
                source: Source::Path(path.clone()),
            }),
        }
    }
}

impl ScreenAnswer {
    /// The answer for a version 1 node. Version 1 reads a missing category as "nothing
    /// found", so an answer with unchecked categories, or not analysed, is refused: the
    /// program must then fail, and the content stays hidden.
    pub fn to_v1(&self) -> Result<v1::Answer, NotChecked> {
        if self.status != Status::Analysed {
            return Err(NotChecked::Status(self.status));
        }
        if !self.unchecked.is_empty() {
            return Err(NotChecked::Unchecked(self.unchecked.clone()));
        }
        Ok(v1::Answer {
            findings: self
                .findings
                .iter()
                .map(|f| v1::Finding {
                    category: f.category,
                    grade: f.grade,
                })
                .collect(),
        })
    }
}

/// `POST /v2/language`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LanguageRequest {
    pub version: u32,
    pub id: String,
    pub text: String,
}

/// The language of a text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LanguageAnswer {
    pub id: String,
    pub lang: String,
    pub score: f32,
}

/// `POST /v2/translate`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TranslateRequest {
    pub version: u32,
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub to: String,
}

/// A translated text, with the language it came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TranslateAnswer {
    pub id: String,
    pub text: String,
    pub from: String,
}

/// `POST /v2/correct`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CorrectRequest {
    pub version: u32,
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

/// A passage the service is not sure of (characters `start` to `end` of the corrected
/// text). The app shows it to the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Doubt {
    pub start: u32,
    pub end: u32,
    pub note: String,
}

/// A corrected text, with the doubts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CorrectAnswer {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub doubts: Vec<Doubt>,
}

/// The body of a T2 error (`{"error": "version"}`, status 400).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorBody {
    pub error: String,
}

impl ErrorBody {
    pub fn new(error: &str) -> ErrorBody {
        ErrorBody {
            error: error.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The request of the specification, §5.5.
    #[test]
    fn reads_the_example_request() {
        let r: ScreenRequest = serde_json::from_str(
            r#"{"version":2,"id":"01JD","categories":["nudity","sexual_explicit","harassment","self_harm"],
                "text":"texte","lang":"fr","context":["a","b"],
                "media":{"mime":"image/jpeg","size":482113,"sha256":"9f2c",
                         "source":{"path":"/chemin"}}}"#,
        )
        .unwrap();
        assert!(r.validate().is_ok());
        assert_eq!(r.media.unwrap().source, Source::Path("/chemin".into()));
        let b: Source = serde_json::from_str(
            r#"{"blossom":{"sha256":"ab","key":"k","servers":["https://b"]}}"#,
        )
        .unwrap();
        assert!(matches!(b, Source::Blossom(_)));
    }

    #[test]
    fn refuses_another_version_and_a_long_context() {
        let mut r = ScreenRequest::from_v1(
            "1",
            &v1::Request {
                version: 1,
                categories: vec![Category::Hate],
                text: "x".into(),
                file: None,
                mime: None,
            },
        );
        assert!(r.validate().is_ok());
        r.context = vec![String::new(); MAX_CONTEXT + 1];
        assert_eq!(r.validate(), Err(ErrorBody::new("context")));
        r.version = 3;
        assert_eq!(r.validate(), Err(ErrorBody::new("version")));
    }

    fn answer(status: Status, unchecked: Vec<Category>) -> ScreenAnswer {
        ScreenAnswer {
            version: VERSION,
            id: "01JD".into(),
            status,
            findings: vec![Finding {
                category: Category::Harassment,
                grade: Grade::Explicit,
                score: Some(0.78),
            }],
            unchecked,
            lang: Some("fr".into()),
            model: Some("m".into()),
            duration_ms: Some(840),
            reason: None,
            retry_after_s: None,
        }
    }

    /// A version 1 node reads a version 2 answer (§5.6, compatibility).
    #[test]
    fn a_v2_answer_reads_as_v1() {
        let text = serde_json::to_string(&answer(Status::Analysed, vec![])).unwrap();
        let old: v1::Answer = serde_json::from_str(&text).unwrap();
        assert_eq!(old.findings.len(), 1);
        assert_eq!(old.findings[0].grade, Grade::Explicit);
    }

    /// Never "nothing found" to a version 1 node when something was not checked.
    #[test]
    fn unchecked_never_becomes_nothing_found() {
        assert!(answer(Status::Analysed, vec![]).to_v1().is_ok());
        assert_eq!(
            answer(Status::Analysed, vec![Category::SelfHarm]).to_v1(),
            Err(NotChecked::Unchecked(vec![Category::SelfHarm]))
        );
        assert_eq!(
            answer(Status::Busy, vec![]).to_v1(),
            Err(NotChecked::Status(Status::Busy))
        );
        assert_eq!(
            answer(Status::Failed, vec![]).to_v1(),
            Err(NotChecked::Status(Status::Failed))
        );
    }

    #[test]
    fn capabilities_of_the_specification() {
        let c: Capabilities = serde_json::from_str(
            r#"{"version":2,"service":"nodus-guard","service_version":"0.1.0",
                "models":[{"name":"whisper-base","version":"x","media":["audio"]}],
                "categories":["nudity"],"media":["text","image","audio","video"],
                "max_bytes":104857600,"languages":["fr"],
                "functions":["screen","language","translate","correct"]}"#,
        )
        .unwrap();
        assert!(!c.remote);
        assert_eq!(c.functions.len(), 4);
    }
}
