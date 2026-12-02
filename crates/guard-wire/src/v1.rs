// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Version 1: what B2 sends today (nodus-retis PR 193, commit `765869f`).
//!
//! Node setting: `{"kind": "command", "program": "…", "args": [], "timeout_s": 30}`. One
//! [`Request`] on standard input, one [`Answer`] on standard output. Any other result (an
//! error status, no answer, a wrong answer, a timeout) means: not analysed, and the
//! content stays hidden. Version 1 cannot say "this category was not checked": a program
//! that could not check a category must fail rather than answer.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Category, Grade};

/// Version of this exchange.
pub const VERSION: u32 = 1;

/// The content to analyse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Request {
    pub version: u32,
    /// The categories the node needs (those whose tolerance is above 0).
    pub categories: Vec<Category>,
    /// The text of the message, or the name of the file.
    pub text: String,
    /// The file to analyse (image, sound, video): its path, readable by the program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Its media type (`image/jpeg`…), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
}

/// A category found, with its grade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    pub category: Category,
    pub grade: Grade,
}

/// The analysis. Empty: nothing found in the categories asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Answer {
    #[serde(default)]
    pub findings: Vec<Finding>,
}

impl Request {
    /// Reads the request; refuses another version.
    pub fn parse(input: &[u8]) -> Result<Request, String> {
        let r: Request = serde_json::from_slice(input).map_err(|e| format!("request: {e}"))?;
        if r.version != VERSION {
            return Err(format!(
                "request version {} (expected {VERSION})",
                r.version
            ));
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_b2_sends() {
        let r = Request::parse(
            br#"{"version":1,"categories":["nudity","violence"],"text":"x",
                 "file":"/tmp/a.jpg","mime":"image/jpeg"}"#,
        )
        .unwrap();
        assert_eq!(r.categories, [Category::Nudity, Category::Violence]);
        assert_eq!(r.file.as_deref(), Some("/tmp/a.jpg"));
        let r = Request::parse(br#"{"version":1,"categories":[],"text":""}"#).unwrap();
        assert_eq!(r.file, None);
        assert!(Request::parse(br#"{"version":2,"categories":[],"text":""}"#).is_err());
        assert!(Request::parse(b"oui").is_err());
    }

    #[test]
    fn writes_what_b2_reads() {
        let a = Answer {
            findings: vec![Finding {
                category: Category::Nudity,
                grade: Grade::Recognised,
            }],
        };
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            r#"{"findings":[{"category":"nudity","grade":"recognised"}]}"#
        );
    }
}
