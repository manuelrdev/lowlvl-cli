// SPDX-License-Identifier: Apache-2.0
//! `exercise.toml`: what an exercise is and how it is checked.

use serde::Deserialize;

pub const LEVELS: u8 = 10;

/// The six categories, in order, with the levels they cover.
pub const CATEGORIES: [(&str, &str, std::ops::RangeInclusive<u8>); 6] = [
    (
        "electronics",
        "Electronics Foundations & Bench Mastery",
        1..=2,
    ),
    ("digital", "Digital Logic & Embedded C/C++", 3..=4),
    ("microcontrollers", "Microcontrollers & Arduino", 5..=6),
    ("protocols", "Interfacing & Protocols", 7..=7),
    ("processors", "Processors & RISC-V", 8..=8),
    ("firmware", "Firmware Architecture & Capstone", 9..=10),
];

pub const LEVEL_TITLES: [&str; LEVELS as usize] = [
    "Electricity, Components & Multimeter",
    "Oscilloscopes, Schematics & Datasheets",
    "Binary, Logic Gates & C Basics",
    "Pointers, Memory & Bit Manipulation",
    "Arduino & Rapid Prototyping",
    "Bare-Metal Microcontrollers",
    "Serial Buses & Sensor Drivers",
    "Processor Internals & RISC-V Assembly",
    "Startup Code, Linker Scripts & Concurrency",
    "Custom Firmware Capstone",
];

pub fn level_title(level: u8) -> &'static str {
    LEVEL_TITLES
        .get((level as usize).wrapping_sub(1))
        .copied()
        .unwrap_or("?")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Measurement,
    /// Like `measurement`; the questions are about a datasheet or schematic.
    Datasheet,
    CircuitSim,
    /// Wire a schematic in lowlvl-sim; graded by what it does, not by layout.
    CircuitBuild,
    /// The same, with the student's firmware running in it.
    CoSimBuild,
    HostC,
    HostCpp,
    FirmwareSim,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookRef {
    pub book: String,
    pub section: String,
    /// Printed pages, or `PDF p. N` where the book has no printed numbers.
    #[serde(default)]
    pub pages: String,
}

/// A rule about the student's source text (comments are ignored).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub file: String,
    #[serde(default)]
    pub forbid: Vec<String>,
    #[serde(default)]
    pub require: Vec<String>,
    /// Shown when the rule is broken.
    pub why: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exercise {
    pub id: String,
    pub title: String,
    pub level: u8,
    pub category: String,
    pub mode: Mode,
    #[serde(default = "yes")]
    pub required: bool,
    /// Position within the level.
    #[serde(default)]
    pub order: u32,
    pub problem: String,
    #[serde(default)]
    pub references: Vec<String>,
    /// Files in `starter/` that are copied into the student's folder.
    pub starter_files: Vec<String>,
    pub hints: Vec<String>,
    #[serde(default)]
    pub book_refs: Vec<BookRef>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Depends on `mode`; see `verify`.
    pub test_harness: toml::Table,
}

fn yes() -> bool {
    true
}

/// A relative path of plain components: it cannot leave its folder.
pub fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && !p.contains(['\\', ':'])
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

impl Exercise {
    pub fn parse(src: &str) -> Result<Self, String> {
        let e: Self = toml::from_str(src).map_err(|e| e.to_string())?;
        let id_ok = !e.id.is_empty()
            && e.id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_ok {
            return Err(format!("id {:?}: use a-z, 0-9 and -", e.id));
        }
        let level = CATEGORIES
            .iter()
            .find(|c| c.0 == e.category)
            .map(|c| c.2.contains(&e.level));
        match level {
            None => return Err(format!("unknown category {:?}", e.category)),
            Some(false) => {
                return Err(format!("level {} is not in {:?}", e.level, e.category));
            }
            Some(true) => {}
        }
        if !e.id.starts_with(&format!("l{}-", e.level)) {
            return Err(format!("the id must start with l{}-", e.level));
        }
        if e.hints.len() != 3 || e.hints.iter().any(|h| h.trim().is_empty()) {
            return Err("exactly three hints are needed".into());
        }
        if e.starter_files.is_empty() {
            return Err("starter_files is empty".into());
        }
        if let Some(p) = e.starter_files.iter().find(|p| !safe_path(p)) {
            return Err(format!("unsafe path {p:?}"));
        }
        crate::verify::validate(&e)?;
        Ok(e)
    }
}
