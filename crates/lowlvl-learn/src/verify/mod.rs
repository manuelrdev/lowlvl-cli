// SPDX-License-Identifier: Apache-2.0
//! Checking an answer. Each mode reads its own `[test_harness]` table.

mod build;
mod circuit;
mod firmware;
mod host;
mod measurement;
pub mod wave;

use crate::catalog::Catalog;
use crate::manifest::{Exercise, Mode, Rule};
use crate::tools::Toolbox;
use serde::de::DeserializeOwned;
use std::path::Path;

/// One thing that was tested.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    /// Why it failed: expected and actual values.
    pub detail: String,
}

impl Check {
    pub fn new(name: impl Into<String>, ok: bool, detail: impl Into<String>) -> Self {
        let detail = if ok { String::new() } else { detail.into() };
        Self {
            name: name.into(),
            ok,
            detail,
        }
    }
}

/// Why nothing could be tested.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The student's files: a missing answer file, a compiler error.
    Student(String),
    /// A tool this exercise needs is not installed.
    MissingTool(String),
    /// The exercise itself is broken.
    Exercise(String),
}

pub struct Context<'a> {
    pub catalog: &'a Catalog,
    pub tools: &'a Toolbox,
    pub exercise: &'a Exercise,
    /// The student's folder.
    pub dir: &'a Path,
    /// `tests/` of the exercise and `support/`, in a temporary folder.
    pub scratch: &'a Path,
}

impl Context<'_> {
    pub fn read(&self, file: &str) -> Result<String, Error> {
        std::fs::read_to_string(self.dir.join(file)).map_err(|e| {
            Error::Student(format!(
                "{file}: {e}. `lowlvl reset {}` brings the starter files back.",
                self.exercise.id
            ))
        })
    }

    fn harness<T: DeserializeOwned>(&self) -> Result<T, Error> {
        harness(self.exercise).map_err(Error::Exercise)
    }

    /// Compiler output with the student's file names instead of long paths.
    fn shorten(&self, text: &str) -> String {
        let mut s = text.to_string();
        for (dir, name) in [(self.scratch, "<tests>/"), (self.dir, "")] {
            let prefix = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
            s = s.replace(&prefix, name);
        }
        s.trim_end().to_string()
    }
}

fn harness<T: DeserializeOwned>(e: &Exercise) -> Result<T, String> {
    e.test_harness
        .clone()
        .try_into()
        .map_err(|err: toml::de::Error| format!("[test_harness]: {}", err.message()))
}

/// Everything about a manifest that can be checked without running it.
pub fn validate(e: &Exercise) -> Result<(), String> {
    match e.mode {
        Mode::Measurement | Mode::Datasheet => measurement::validate(&harness(e)?),
        Mode::CircuitSim => circuit::validate(&harness(e)?),
        Mode::CircuitBuild => build::validate(&harness(e)?, false),
        Mode::CoSimBuild => build::validate(&harness(e)?, true),
        Mode::HostC | Mode::HostCpp => host::validate(&harness(e)?),
        Mode::FirmwareSim => firmware::validate(&harness(e)?),
    }
}

/// Run every check of an exercise against the files in `dir`.
pub fn run(
    catalog: &Catalog,
    tools: &Toolbox,
    exercise: &Exercise,
    dir: &Path,
) -> Result<Vec<Check>, Error> {
    let scratch = tempfile::tempdir().map_err(|e| Error::Exercise(e.to_string()))?;
    let scratch = scratch
        .path()
        .canonicalize()
        .map(|p| lowlvl_core::paths::strip_verbatim(&p))
        .map_err(|e| Error::Exercise(e.to_string()))?;
    for (prefix, to) in [
        (format!("exercises/{}/tests/", exercise.id), "tests"),
        ("support/".to_string(), "support"),
    ] {
        catalog
            .extract(&prefix, &scratch.join(to))
            .map_err(Error::Exercise)?;
    }
    let ctx = Context {
        catalog,
        tools,
        exercise,
        dir,
        scratch: &scratch,
    };
    let mut checks = Vec::new();
    for rule in &exercise.rules {
        checks.extend(apply_rule(rule, &ctx.read(&rule.file)?));
    }
    checks.extend(match exercise.mode {
        Mode::Measurement | Mode::Datasheet => measurement::run(&ctx, &ctx.harness()?)?,
        Mode::CircuitSim => circuit::run(&ctx, &ctx.harness()?)?,
        Mode::CircuitBuild | Mode::CoSimBuild => build::run(&ctx, &ctx.harness()?)?,
        Mode::HostC => host::run(&ctx, &ctx.harness()?, false)?,
        Mode::HostCpp => host::run(&ctx, &ctx.harness()?, true)?,
        Mode::FirmwareSim => firmware::run(&ctx, &ctx.harness()?)?,
    });
    if checks.is_empty() {
        return Err(Error::Exercise("the exercise tested nothing".into()));
    }
    Ok(checks)
}

fn apply_rule(rule: &Rule, src: &str) -> Option<Check> {
    let code = strip_comments(src);
    let broken = rule
        .forbid
        .iter()
        .find(|w| code.contains(w.as_str()))
        .map(|w| format!("{} uses `{w}`", rule.file))
        .or_else(|| {
            rule.require
                .iter()
                .find(|w| !code.contains(w.as_str()))
                .map(|w| format!("{} does not use `{w}`", rule.file))
        })?;
    Some(Check::new(&rule.why, false, broken))
}

/// Remove `//` and `/* */` comments, keeping strings.
fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == q || c == '\n' {
                quote = None;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|c| *c != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                out.push(' ');
            }
            ('"' | '\'', _) => {
                quote = Some(c);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_ignore_comments_but_not_strings() {
        let src = "// delay(5)\nint a; /* delay( */ x = \"// no\"; y();";
        let code = strip_comments(src);
        assert!(!code.contains("delay"), "{code}");
        assert!(code.contains("// no") && code.contains("y();"));
        let rule = Rule {
            file: "a.c".into(),
            forbid: vec!["delay(".into()],
            require: vec!["y(".into()],
            why: "no blocking".into(),
        };
        assert_eq!(apply_rule(&rule, src), None);
        assert!(!apply_rule(&rule, "delay(1); y();").unwrap().ok);
        assert!(!apply_rule(&rule, "// y()").unwrap().ok);
    }
}
