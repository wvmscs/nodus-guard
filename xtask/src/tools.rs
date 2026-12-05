// SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask tools`: every durable tool of the repository has a tool sheet.
//!
//! The rules are not in this file: they are read at run time from
//! `docs/tools/criteria.toml` (what a durable tool is, the sections of a sheet, how much a
//! section must say) and `docs/tools/registry.toml` (which sheet covers which tool, and the
//! throwaway tools with their end date). A test runs this check in T0.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::Deserialize;

/// Directory of the criteria, the registry and the sheets, from the repository root.
pub const DIR: &str = "docs/tools";

/// `docs/tools/criteria.toml`.
#[derive(Debug, Deserialize)]
pub struct Criteria {
    /// Where durable tools are found: paths from the root, `*` inside one path segment.
    pub discover: Vec<String>,
    /// A path with one of these directories in it is a throwaway script, never checked.
    #[serde(default)]
    pub throwaway_dirs: Vec<String>,
    /// Words a section must hold at least.
    pub min_words: usize,
    /// A section that starts with this text, followed by a reason, is accepted.
    pub not_applicable: String,
    /// Words the reason of a "not applicable" section must hold at least.
    pub min_reason_words: usize,
    /// How many of the attributes a sheet must hold at least, beyond the required ones.
    pub minimum: usize,
    #[serde(rename = "attribute")]
    pub attributes: Vec<Attribute>,
}

/// One attribute of a tool sheet: a section `## <heading>`.
#[derive(Debug, Deserialize)]
pub struct Attribute {
    pub id: String,
    pub heading: String,
    #[serde(default)]
    pub title_fr: String,
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub required: bool,
}

/// `docs/tools/registry.toml`.
#[derive(Debug, Default, Deserialize)]
pub struct Registry {
    #[serde(default, rename = "tool")]
    pub tools: Vec<Tool>,
    #[serde(default, rename = "throwaway")]
    pub throwaways: Vec<Throwaway>,
}

/// A durable tool: its sheet and its entry points.
#[derive(Debug, Deserialize)]
pub struct Tool {
    pub name: String,
    /// File name in `docs/tools/`.
    pub sheet: String,
    /// Paths found by `discover` that this tool covers.
    pub entries: Vec<String>,
}

/// A tool kept for a while only, with the reason and the date it must be gone (or
/// documented) by.
#[derive(Debug, Deserialize)]
pub struct Throwaway {
    pub entry: String,
    pub reason: String,
    /// `YYYY-MM-DD`.
    pub until: String,
}

/// Reads the criteria and the registry.
pub fn load(root: &Path) -> Result<(Criteria, Registry)> {
    let dir = root.join(DIR);
    Ok((
        read_toml(&dir.join("criteria.toml"))?,
        read_toml(&dir.join("registry.toml"))?,
    ))
}

/// Lists what is wrong (empty: all good).
#[cfg(test)]
pub fn check(root: &Path) -> Result<Vec<String>> {
    let (criteria, registry) = load(root)?;
    Ok(problems(root, &criteria, &registry, today()))
}

fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let text = std::fs::read_to_string(path).with_context(|| format!("{}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("{}", path.display()))
}

/// What is wrong, given the criteria, the registry and today's date (`YYYY-MM-DD`).
pub fn problems(
    root: &Path,
    criteria: &Criteria,
    registry: &Registry,
    today: String,
) -> Vec<String> {
    let mut out = Vec::new();
    let found: Vec<String> = criteria
        .discover
        .iter()
        .flat_map(|pattern| glob(root, pattern))
        .filter(|p| {
            !p.split('/')
                .any(|seg| criteria.throwaway_dirs.iter().any(|d| d == seg))
        })
        .collect();

    // Who covers each entry point.
    let mut covered: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for tool in &registry.tools {
        for entry in &tool.entries {
            covered
                .entry(entry.as_str())
                .or_default()
                .push(format!("sheet of `{}`", tool.name));
        }
    }
    for t in &registry.throwaways {
        covered
            .entry(t.entry.as_str())
            .or_default()
            .push("throwaway".to_owned());
        if t.reason.split_whitespace().count() < criteria.min_reason_words {
            out.push(format!("{}: throwaway without a reason", t.entry));
        }
        if !valid_date(&t.until) {
            out.push(format!(
                "{}: `until = \"{}\"` is not YYYY-MM-DD",
                t.entry, t.until
            ));
        } else if t.until < today {
            out.push(format!(
                "{}: throwaway until {}, now past: delete it, or move it to a tool with a sheet",
                t.entry, t.until
            ));
        }
    }
    for entry in &found {
        match covered.get(entry.as_str()) {
            None => out.push(format!(
                "{entry}: durable tool without a sheet (add it to {DIR}/registry.toml)"
            )),
            Some(by) if by.len() > 1 => out.push(format!(
                "{entry}: covered more than once ({})",
                by.join(", ")
            )),
            Some(_) => {}
        }
    }
    for entry in covered.keys() {
        if !root.join(entry).exists() {
            out.push(format!(
                "{entry}: in the registry, but not in the repository"
            ));
        }
    }

    for tool in &registry.tools {
        let path = root.join(DIR).join(&tool.sheet);
        match std::fs::read_to_string(&path) {
            Ok(text) => out.extend(
                check_sheet(&text, criteria)
                    .into_iter()
                    .map(|p| format!("{DIR}/{} ({}): {p}", tool.sheet, tool.name)),
            ),
            Err(_) => out.push(format!(
                "{DIR}/{}: sheet of `{}` missing",
                tool.sheet, tool.name
            )),
        }
    }
    out
}

/// What a sheet lacks.
pub fn check_sheet(text: &str, criteria: &Criteria) -> Vec<String> {
    let sections = sections(text);
    let mut out = Vec::new();
    let mut held = 0;
    for a in &criteria.attributes {
        let body = sections
            .iter()
            .find(|(h, _)| h.eq_ignore_ascii_case(&a.heading))
            .map(|(_, b)| b.as_str());
        let verdict = match body {
            None => Err(format!("no section `## {}`", a.heading)),
            Some(body) => section_ok(body, criteria),
        };
        match verdict {
            Ok(()) => held += 1,
            Err(why) if a.required => out.push(format!("[{}] {why}", a.id)),
            Err(_) => {}
        }
    }
    if held < criteria.minimum {
        out.push(format!(
            "{held} attribute(s) documented, {} at least",
            criteria.minimum
        ));
    }
    out
}

fn section_ok(body: &str, criteria: &Criteria) -> Result<(), String> {
    let text = body.trim();
    if let Some(reason) = text.strip_prefix(criteria.not_applicable.as_str()) {
        let words = reason.split_whitespace().count();
        return if words >= criteria.min_reason_words {
            Ok(())
        } else {
            Err(format!(
                "`{}` without a reason ({} words at least)",
                criteria.not_applicable, criteria.min_reason_words
            ))
        };
    }
    let words = text.split_whitespace().count();
    if words >= criteria.min_words {
        Ok(())
    } else {
        Err(format!(
            "{words} words, {} at least (or `{} <reason>`)",
            criteria.min_words, criteria.not_applicable
        ))
    }
}

/// The `## ` sections of a Markdown text: heading, body (up to the next `## ` or `# `).
fn sections(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        if !fence {
            if let Some(h) = line.strip_prefix("## ") {
                out.push((h.trim().to_owned(), String::new()));
                continue;
            }
            if line.starts_with("# ") {
                out.push((String::new(), String::new()));
                continue;
            }
        }
        if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

/// Paths under `root` matching `pattern` (`/`-separated, `*` inside one segment), sorted.
pub fn glob(root: &Path, pattern: &str) -> Vec<String> {
    let mut paths = vec![(root.to_path_buf(), String::new())];
    for seg in pattern.split('/').filter(|s| !s.is_empty()) {
        let mut next = Vec::new();
        for (dir, rel) in paths {
            let join = |name: &str| {
                if rel.is_empty() {
                    name.to_owned()
                } else {
                    format!("{rel}/{name}")
                }
            };
            if !seg.contains('*') {
                let p = dir.join(seg);
                if p.exists() {
                    next.push((p, join(seg)));
                }
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') && matches(seg, &name) {
                    next.push((e.path(), join(&name)));
                }
            }
        }
        paths = next;
    }
    let mut out: Vec<String> = paths
        .into_iter()
        .filter(|(p, _)| p.is_file())
        .map(|(_, rel)| rel)
        .collect();
    out.sort();
    out
}

/// `*` matches any run of characters (one segment).
fn matches(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !name.starts_with(first) || name.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &name[first.len()..];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Today (UTC) as `YYYY-MM-DD`.
pub fn today() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `cargo xtask tools`: the report, then an error when something is wrong.
pub fn run(root: &Path) -> Result<()> {
    let (criteria, registry) = load(root)?;
    for tool in &registry.tools {
        println!("tool       {} ({DIR}/{})", tool.name, tool.sheet);
    }
    for t in &registry.throwaways {
        println!("throwaway  {} until {}", t.entry, t.until);
    }
    let problems = problems(root, &criteria, &registry, today());
    if problems.is_empty() {
        println!("every durable tool has a complete sheet");
        return Ok(());
    }
    for p in &problems {
        println!("FAILED     {p}");
    }
    println!("\nWhat each section answers ({DIR}/criteria.toml):");
    for a in &criteria.attributes {
        println!("## {} ({}): {}", a.heading, a.title_fr, a.question);
    }
    anyhow::bail!("{} problem(s) in the tool sheets", problems.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn criteria() -> Criteria {
        toml::from_str(
            r#"
            discover = ["crates/*/src/main.rs", "scripts/*"]
            throwaway_dirs = ["scratch"]
            min_words = 3
            not_applicable = "Not applicable:"
            min_reason_words = 2
            minimum = 2
            [[attribute]]
            id = "inputs"
            heading = "Inputs"
            required = true
            [[attribute]]
            id = "metrics"
            heading = "Metrics"
            required = false
            [[attribute]]
            id = "manual"
            heading = "Manual"
            required = false
            "#,
        )
        .unwrap()
    }

    #[test]
    fn a_sheet_needs_its_sections() {
        let c = criteria();
        let good =
            "# T\n\n## Inputs\n\nOne two three.\n\n## Metrics\n\nNot applicable: no service.\n";
        assert!(check_sheet(good, &c).is_empty());
        let short = "# T\n\n## Inputs\n\nOne.\n\n## Manual\n\nNot applicable:\n";
        let p = check_sheet(short, &c);
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(p[0].starts_with("[inputs] 1 words"));
        assert!(p[1].contains("0 attribute(s)"));
        let fenced = "## Inputs\n\n```\n## Metrics\n```\nsome more words\n";
        assert_eq!(check_sheet(fenced, &c).len(), 1);
    }

    #[test]
    fn globs_and_dates() {
        assert!(matches("*", "update.sh"));
        assert!(matches("*.sh", "update.sh"));
        assert!(!matches("*.sh", "update.py"));
        assert!(matches("a*b*c", "aXbYc"));
        assert!(valid_date("2026-12-31"));
        assert!(!valid_date("2026-1-31"));
        assert_eq!(today().len(), 10);
        let found = glob(&crate::root(), "xtask/src/*.rs");
        assert!(found.contains(&"xtask/src/main.rs".to_owned()), "{found:?}");
    }

    #[test]
    fn registry_covers_each_tool_once() {
        let dir = std::env::temp_dir().join(format!("xtask-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for f in [
            "crates/a/src/main.rs",
            "scripts/x.sh",
            "scripts/scratch/y.sh",
        ] {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        std::fs::create_dir_all(dir.join(DIR)).unwrap();
        std::fs::write(
            dir.join(DIR).join("a.md"),
            "## Inputs\n\na b c\n\n## Manual\n\nd e f\n",
        )
        .unwrap();
        let registry: Registry = toml::from_str(
            r#"
            [[tool]]
            name = "a"
            sheet = "a.md"
            entries = ["crates/a/src/main.rs"]
            [[throwaway]]
            entry = "scripts/x.sh"
            reason = "one trial"
            until = "2026-12-31"
            "#,
        )
        .unwrap();
        let c = criteria();
        assert!(problems(&dir, &c, &registry, "2026-12-01".into()).is_empty());
        let late = problems(&dir, &c, &registry, "2027-01-01".into());
        assert_eq!(late.len(), 1);
        assert!(late[0].contains("now past"));
        std::fs::write(dir.join("scripts/z.sh"), "").unwrap();
        let new = problems(&dir, &c, &registry, "2026-12-01".into());
        assert_eq!(
            new,
            ["scripts/z.sh: durable tool without a sheet (add it to docs/tools/registry.toml)"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The repository's own tools: every durable tool has a complete sheet.
    #[test]
    fn durable_tools_have_a_sheet() {
        let problems = check(&crate::root()).unwrap();
        assert!(
            problems.is_empty(),
            "run `cargo xtask tools`:\n{}",
            problems.join("\n")
        );
    }
}
