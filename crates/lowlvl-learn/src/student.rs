// SPDX-License-Identifier: Apache-2.0
//! A student's folder: `.lowlvl/progress.json` and `workspace/<id>/`.

use crate::catalog::{Catalog, write_file};
use crate::manifest::{Exercise, level_title};
use crate::progress::{DIR, Progress, Status};
use crate::tools::Toolbox;
use crate::verify::{self, Check, Error};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Student {
    pub root: PathBuf,
    pub progress: Progress,
    pub catalog: Catalog,
    pub tools: Toolbox,
}

pub struct Outcome {
    pub result: Result<Vec<Check>, Error>,
    pub passed: bool,
    /// The level this pass has opened.
    pub unlocked: Option<u8>,
}

pub fn passed(result: &Result<Vec<Check>, Error>) -> bool {
    matches!(result, Ok(checks) if !checks.is_empty() && checks.iter().all(|c| c.ok))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Student {
    pub fn open(from: &Path, catalog: Catalog) -> Result<Self, String> {
        let root = crate::progress::find_root(from).ok_or(
            "this folder is not set up for the exercises yet; run `lowlvl init` where you want to work",
        )?;
        Ok(Self {
            progress: Progress::load(&root)?,
            root,
            catalog,
            tools: Toolbox::detect(),
        })
    }

    pub fn dir(&self, id: &str) -> PathBuf {
        self.root.join("workspace").join(id)
    }

    /// The simulator file in the student's copy of an exercise.
    pub fn circuit(&self, id: &str) -> Result<PathBuf, String> {
        let e = self.unlocked(id)?;
        let name = e
            .starter_files
            .iter()
            .find(|f| f.ends_with(".lsim"))
            .ok_or_else(|| format!("{id} has no circuit; edit its files in a text editor"))?;
        let path = self.dir(id).join(name);
        if path.is_file() {
            Ok(path)
        } else {
            Err(format!(
                "{id} has not been started; run `lowlvl start {id}`"
            ))
        }
    }

    pub fn find(&self, id: &str) -> Result<&Exercise, String> {
        self.catalog
            .get(id)
            .ok_or_else(|| format!("there is no exercise {id:?}; `lowlvl roadmap` lists them all"))
    }

    /// The exercise, or what is left to do before its level opens.
    pub fn unlocked(&self, id: &str) -> Result<&Exercise, String> {
        let e = self.find(id)?;
        if self.progress.unlocked(&self.catalog, e.level) {
            return Ok(e);
        }
        let current = self.progress.current_level(&self.catalog);
        let left = self.progress.remaining(&self.catalog, current);
        let mut msg = format!(
            "level {} ({}) is locked.\nFirst finish level {current} ({}):",
            e.level,
            level_title(e.level),
            level_title(current)
        );
        for e in &left {
            msg.push_str(&format!("\n  {:<22} {}", e.id, e.title));
        }
        if left.is_empty() {
            msg.push_str("\n  its exercises have not been published yet");
        }
        Err(msg)
    }

    /// Create the exercise folder. Files that exist are left alone.
    pub fn start(&mut self, id: &str) -> Result<Vec<String>, String> {
        let e = self.unlocked(id)?.clone();
        let dir = self.dir(id);
        let mut written = Vec::new();
        let readme = readme(&e);
        let starter = e
            .starter_files
            .iter()
            .filter_map(|f| Some((f.as_str(), self.catalog.starter(id, f)?)));
        for (name, bytes) in starter.chain([("README.md", readme.as_bytes())]) {
            let path = dir.join(name);
            if !path.exists() {
                write_file(&path, bytes)?;
                written.push(name.to_string());
            }
        }
        let entry = self.progress.entry(id);
        if entry.status == Status::NotStarted {
            entry.status = Status::InProgress;
        }
        self.progress.save(&self.root)?;
        Ok(written)
    }

    /// Bring the starter files back. The student's versions are moved to
    /// `.lowlvl/backup/`, never deleted.
    pub fn reset(&mut self, id: &str) -> Result<Option<PathBuf>, String> {
        self.unlocked(id)?;
        let dir = self.dir(id);
        let mut backup = None;
        if dir.exists() {
            let base = self.root.join(DIR).join("backup");
            std::fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
            let to = (0..)
                .map(|n| base.join(format!("{id}-{}-{n}", now())))
                .find(|p| !p.exists())
                .ok_or("no free backup name")?;
            std::fs::rename(&dir, &to).map_err(|e| format!("{}: {e}", dir.display()))?;
            backup = Some(to);
        }
        self.start(id)?;
        Ok(backup)
    }

    /// The next hint, or hint number `tier` again.
    pub fn hint(&mut self, id: &str, tier: Option<u8>) -> Result<(u8, String), String> {
        let e = self.unlocked(id)?.clone();
        let seen = self.progress.entry(id).hints_seen;
        let n = tier.unwrap_or(seen + 1).clamp(1, 3);
        if n > seen + 1 {
            return Err(format!("read hint {} first", seen + 1));
        }
        self.progress.entry(id).hints_seen = seen.max(n);
        self.progress.save(&self.root)?;
        Ok((n, e.hints[n as usize - 1].trim().to_string()))
    }

    pub fn check(&mut self, id: &str) -> Result<Outcome, String> {
        let e = self.unlocked(id)?.clone();
        let dir = self.dir(id);
        if !dir.is_dir() {
            return Err(format!("start it first: lowlvl start {id}"));
        }
        let before = self.progress.current_level(&self.catalog);
        let result = verify::run(&self.catalog, &self.tools, &e, &dir);
        let ok = passed(&result);
        // a missing compiler is not an attempt
        if !matches!(result, Err(Error::MissingTool(_) | Error::Exercise(_))) {
            self.progress.record(id, ok, now());
            self.progress.save(&self.root)?;
        }
        let after = self.progress.current_level(&self.catalog);
        Ok(Outcome {
            result,
            passed: ok,
            unlocked: (after > before).then_some(after),
        })
    }

    /// The first exercise of the open levels that is not passed.
    pub fn next(&self) -> Option<&Exercise> {
        let open = |e: &&Exercise| {
            self.progress.unlocked(&self.catalog, e.level)
                && self.progress.status(&e.id) != Status::Passed
        };
        let mut left = self.catalog.exercises.iter().filter(open);
        let first = left.clone().next();
        left.find(|e| e.required).or(first)
    }
}

/// The problem statement, placed next to the starter files.
pub fn readme(e: &Exercise) -> String {
    let mut s = format!("# {}\n\n{}\n", e.title, e.problem.trim());
    s.push_str(&format!(
        "\n## Commands\n\n```sh\nlowlvl check {0}\nlowlvl hint {0}\nlowlvl reset {0}\n```\n",
        e.id
    ));
    if !e.references.is_empty() || !e.book_refs.is_empty() {
        s.push_str("\n## References\n\n");
        for r in &e.references {
            s.push_str(&format!("- {r}\n"));
        }
        for b in &e.book_refs {
            let pages = if b.pages.is_empty() {
                String::new()
            } else {
                format!(", {}", b.pages)
            };
            s.push_str(&format!("- *{}*, {}{pages}\n", b.book, b.section));
        }
    }
    s.push_str("\nExercise text and starter files: CC BY-NC-SA 4.0, lowlvl-cli contributors.\n");
    s
}

pub enum Verdict {
    Ok,
    Skipped(String),
    Broken(String),
}

/// For maintainers: the starter has to fail and the solution has to pass.
pub fn verify_solution(
    catalog: &Catalog,
    tools: &Toolbox,
    e: &Exercise,
    solutions: &Path,
) -> Verdict {
    let attempt = || -> Result<Option<String>, String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        // resolved, so that compiler messages can be shortened
        let dir_path = dir.path().canonicalize().map_err(|e| e.to_string())?;
        let dir_path = lowlvl_core::paths::strip_verbatim(&dir_path);
        for f in &e.starter_files {
            let bytes = catalog
                .starter(&e.id, f)
                .ok_or(format!("starter/{f} is missing"))?;
            write_file(&dir_path.join(f), bytes)?;
        }
        match verify::run(catalog, tools, e, &dir_path) {
            Err(Error::MissingTool(t)) => return Ok(Some(t)),
            Err(Error::Exercise(m)) => return Err(m),
            r if passed(&r) => return Err("the untouched starter files already pass".into()),
            _ => {}
        }
        let from = solutions.join(&e.id);
        let mut copied = 0;
        for f in &e.starter_files {
            let path = from.join(f);
            if path.is_file() {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                write_file(&dir_path.join(f), &bytes)?;
                copied += 1;
            }
        }
        if copied == 0 {
            return Err(format!("{} has no solution files", from.display()));
        }
        match verify::run(catalog, tools, e, &dir_path) {
            // a build is wired right before its firmware needs a compiler
            Err(Error::MissingTool(t)) => Ok(Some(t)),
            Err(Error::Student(m) | Error::Exercise(m)) => Err(format!("the solution fails: {m}")),
            Ok(checks) => {
                let bad: Vec<String> = checks
                    .iter()
                    .filter(|c| !c.ok)
                    .map(|c| format!("{}: {}", c.name, c.detail))
                    .collect();
                if bad.is_empty() {
                    Ok(None)
                } else {
                    Err(format!("the solution fails:\n    {}", bad.join("\n    ")))
                }
            }
        }
    };
    match attempt() {
        Ok(None) => Verdict::Ok,
        Ok(Some(tool)) => Verdict::Skipped(tool),
        Err(e) => Verdict::Broken(e),
    }
}
