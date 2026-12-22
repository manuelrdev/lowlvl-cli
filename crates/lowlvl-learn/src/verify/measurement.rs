// SPDX-License-Identifier: Apache-2.0
//! Written answers in `answers.toml`: numbers with units, and short text.

use super::{Check, Context, Error};
use crate::units;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harness {
    question: Vec<Question>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    /// Key in answers.toml.
    id: String,
    /// What the answer is, shown with the result.
    name: String,
    value: Option<f64>,
    #[serde(default)]
    unit: String,
    #[serde(default = "two_percent")]
    tolerance: f64,
    /// Accepted texts instead of a number (letter case is ignored).
    #[serde(default)]
    accept: Vec<String>,
    /// Shown when the answer is wrong. Never the answer itself.
    #[serde(default)]
    nudge: String,
}

fn two_percent() -> f64 {
    0.02
}

pub fn validate(h: &Harness) -> Result<(), String> {
    for q in &h.question {
        if q.value.is_some() != q.accept.is_empty() {
            return Err(format!("question {}: set either value or accept", q.id));
        }
        if !units::known_unit(&q.unit) {
            return Err(format!("question {}: unknown unit {:?}", q.id, q.unit));
        }
    }
    Ok(())
}

pub fn run(ctx: &Context, h: &Harness) -> Result<Vec<Check>, Error> {
    let answers: toml::Table = ctx
        .read("answers.toml")?
        .parse()
        .map_err(|e: toml::de::Error| Error::Student(format!("answers.toml: {e}")))?;
    let words = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    Ok(h.question
        .iter()
        .map(|q| {
            let given = match answers.get(&q.id) {
                Some(toml::Value::String(s)) => s.trim().to_string(),
                Some(v @ (toml::Value::Integer(_) | toml::Value::Float(_))) => v.to_string(),
                _ => String::new(),
            };
            if given.is_empty() || given == "TODO" {
                return Check::new(&q.name, false, format!("no answer yet for `{}`", q.id));
            }
            let nudge = |what: String| match q.nudge.as_str() {
                "" => what,
                n => format!("{what}. {n}"),
            };
            let Some(want) = q.value else {
                let ok = q.accept.iter().any(|a| words(a) == words(&given));
                return Check::new(&q.name, ok, nudge(format!("{given:?} is not right")));
            };
            match units::parse(&given, &q.unit) {
                Err(e) => Check::new(&q.name, false, e),
                Ok(v) => {
                    let ok = units::close(v, want, q.tolerance);
                    let shown = units::show(v, &q.unit);
                    Check::new(&q.name, ok, nudge(format!("{shown} is not right")))
                }
            }
        })
        .collect())
}
