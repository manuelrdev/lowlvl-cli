// SPDX-License-Identifier: Apache-2.0
//! `.lowlvl/progress.json` and the rule that opens the next level.

use crate::catalog::Catalog;
use crate::manifest::{Exercise, LEVELS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DIR: &str = ".lowlvl";
pub const FORMAT: &str = "lowlvl-progress/1";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    #[default]
    NotStarted,
    InProgress,
    Passed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub hints_seen: u8,
    /// Unix time of the first pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passed_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub format: String,
    #[serde(default)]
    pub exercises: BTreeMap<String, Entry>,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            exercises: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelState {
    /// An earlier level is not finished.
    Locked,
    /// No exercises have been published for it yet.
    Empty,
    Unlocked,
    InProgress,
    Passed,
}

/// The folder holding `.lowlvl/`, at or above `from`.
pub fn find_root(from: &Path) -> Option<PathBuf> {
    from.ancestors()
        .find(|d| d.join(DIR).join("progress.json").is_file())
        .map(Path::to_path_buf)
}

impl Progress {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join(DIR).join("progress.json");
        let src = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let p: Self = serde_json::from_str(&src).map_err(|e| {
            format!(
                "{} is damaged ({e}); fix it, or move it away and run `lowlvl init`",
                path.display()
            )
        })?;
        if p.format != FORMAT {
            return Err(format!(
                "{}: format {:?} is from another version of lowlvl",
                path.display(),
                p.format
            ));
        }
        Ok(p)
    }

    /// Written next to the old file and renamed, so a crash cannot truncate it.
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let dir = root.join(DIR);
        let err = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::create_dir_all(&dir).map_err(err)?;
        let mut json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        json.push('\n');
        let tmp = dir.join("progress.json.new");
        std::fs::write(&tmp, json).map_err(err)?;
        std::fs::rename(&tmp, dir.join("progress.json")).map_err(err)
    }

    pub fn status(&self, id: &str) -> Status {
        self.exercises.get(id).map(|e| e.status).unwrap_or_default()
    }

    pub fn entry(&mut self, id: &str) -> &mut Entry {
        self.exercises.entry(id.to_string()).or_default()
    }

    /// Record a check. A passed exercise stays passed: experimenting with a
    /// finished answer never locks a level again.
    pub fn record(&mut self, id: &str, passed: bool, now: u64) {
        let e = self.entry(id);
        e.attempts = e.attempts.saturating_add(1);
        if passed {
            e.status = Status::Passed;
            e.passed_at.get_or_insert(now);
        } else if e.status != Status::Passed {
            e.status = Status::InProgress;
        }
    }

    /// Required exercises of a level that have not been passed.
    pub fn remaining<'a>(&self, cat: &'a Catalog, level: u8) -> Vec<&'a Exercise> {
        cat.level(level)
            .filter(|e| e.required && self.status(&e.id) != Status::Passed)
            .collect()
    }

    /// A level without required exercises is unfinished content, not a
    /// finished level: it never opens the one after it.
    fn complete(&self, cat: &Catalog, level: u8) -> bool {
        cat.level(level).any(|e| e.required) && self.remaining(cat, level).is_empty()
    }

    /// The first level that is not finished: the last one that is open.
    pub fn current_level(&self, cat: &Catalog) -> u8 {
        (1..LEVELS)
            .find(|l| !self.complete(cat, *l))
            .unwrap_or(LEVELS)
    }

    pub fn unlocked(&self, cat: &Catalog, level: u8) -> bool {
        (1..=self.current_level(cat)).contains(&level)
    }

    pub fn level_state(&self, cat: &Catalog, level: u8) -> LevelState {
        if !self.unlocked(cat, level) {
            LevelState::Locked
        } else if cat.level(level).next().is_none() {
            LevelState::Empty
        } else if self.complete(cat, level) {
            LevelState::Passed
        } else if cat
            .level(level)
            .any(|e| self.status(&e.id) != Status::NotStarted)
        {
            LevelState::InProgress
        } else {
            LevelState::Unlocked
        }
    }
}
