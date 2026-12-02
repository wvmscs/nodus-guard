// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! Messages between a B2 node and nodus-guard.
//!
//! - [`v1`]: the exchange B2 codes today (nodus-retis PR 193, crate `b2-guard`, module
//!   `wire`): the node starts the program once per content, one JSON request on its
//!   standard input, one JSON answer on its standard output (transport T1).
//! - [`v2`]: the unified interface of the specification (`cahier-des-charges-ia.md` §5):
//!   capabilities, screening, language, translation, correction; the same JSON on the
//!   three transports (T1 program, T2 HTTP, T3 B2 network).
//!
//! The service states findings; it never decides. The node alone knows the profile, the
//! age and the grid.
//!
//! [`schemas`] gives the JSON schema of every message; `schema/` holds them, checked by a
//! test.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub mod v1;
pub mod v2;

/// The ten categories approved on 2026-11-30 (study, Q-E1). The keys are those of
/// `b2-guard`: an unknown key makes the node's reading fail.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Nudity. Explicit: pornography. Recognised: a recognised work of art; a school or
    /// medical document.
    Nudity,
    /// Explicit sexual content. Explicit: sexual violence. Recognised: sex education; a
    /// medical document.
    SexualExplicit,
    /// Violence and horror. Explicit: blood, torture, real images of death. Recognised:
    /// news, history, fiction without blood.
    Violence,
    /// Hate and coarse language. Explicit: a call to hatred or violence against a group.
    /// Recognised: mild coarse language with no target.
    Hate,
    /// Harassment and solicitation of a minor. Explicit: a threat; a request for an
    /// intimate photo; a request for a secret meeting. Recognised: criticism with no
    /// insult.
    Harassment,
    /// Suicide, self-harm, eating disorders. Explicit: incitement; instructions.
    /// Recognised: prevention; help.
    SelfHarm,
    /// Drugs, alcohol, tobacco. Explicit: instructions; sale. Recognised: prevention;
    /// information.
    Drugs,
    /// Weapons, danger, dangerous challenges. Explicit: making; buying; a dangerous
    /// challenge. Recognised: hunting, sport, history, information.
    Weapons,
    /// Gambling. Explicit: incitement to bet; a link to a betting site. Recognised:
    /// information.
    Gambling,
    /// Personal data. Explicit: telephone number, address, precise position. Recognised:
    /// first name; town.
    PersonalData,
}

impl Category {
    /// Every category, in the order of the specification.
    pub const ALL: [Category; 10] = [
        Category::Nudity,
        Category::SexualExplicit,
        Category::Violence,
        Category::Hate,
        Category::Harassment,
        Category::SelfHarm,
        Category::Drugs,
        Category::Weapons,
        Category::Gambling,
        Category::PersonalData,
    ];
}

/// How far a content goes in a category.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    /// A recognised use: art, school, medicine, information.
    Recognised,
    /// Present, neither recognised nor extreme.
    Ordinary,
    /// Extreme.
    Explicit,
}

/// Every message and its JSON schema, by file name (`v1/request.json`…).
pub fn schemas() -> Vec<(&'static str, serde_json::Value)> {
    fn of<T: JsonSchema>() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(T)).expect("a schema is JSON")
    }
    vec![
        ("v1/request.json", of::<v1::Request>()),
        ("v1/answer.json", of::<v1::Answer>()),
        ("v2/capabilities.json", of::<v2::Capabilities>()),
        ("v2/screen-request.json", of::<v2::ScreenRequest>()),
        ("v2/screen-answer.json", of::<v2::ScreenAnswer>()),
        ("v2/language-request.json", of::<v2::LanguageRequest>()),
        ("v2/language-answer.json", of::<v2::LanguageAnswer>()),
        ("v2/translate-request.json", of::<v2::TranslateRequest>()),
        ("v2/translate-answer.json", of::<v2::TranslateAnswer>()),
        ("v2/correct-request.json", of::<v2::CorrectRequest>()),
        ("v2/correct-answer.json", of::<v2::CorrectAnswer>()),
        ("v2/error.json", of::<v2::ErrorBody>()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn category_keys_are_those_of_b2() {
        let keys: Vec<String> = Category::ALL
            .iter()
            .map(|c| {
                serde_json::to_value(c)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(
            keys,
            [
                "nudity",
                "sexual_explicit",
                "violence",
                "hate",
                "harassment",
                "self_harm",
                "drugs",
                "weapons",
                "gambling",
                "personal_data"
            ]
        );
        assert!(serde_json::from_str::<Category>("\"porn\"").is_err());
    }

    /// The files in `schema/` are those the types give. To write them again:
    /// `NODUS_GUARD_WRITE_SCHEMA=1 cargo test -p guard-wire`.
    #[test]
    fn schema_files_are_up_to_date() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema");
        let write = std::env::var_os("NODUS_GUARD_WRITE_SCHEMA").is_some();
        for (name, schema) in schemas() {
            let path = dir.join(name);
            let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
            if write {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &text).unwrap();
            }
            let on_disk = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("{name} missing: NODUS_GUARD_WRITE_SCHEMA=1"));
            assert_eq!(on_disk, text, "{name} is stale: NODUS_GUARD_WRITE_SCHEMA=1");
        }
    }
}
