// SPDX-License-Identifier: Apache-2.0
//! Guided Learning in the terminal: the lessons of the wiki's course, their
//! starter files, local checks and the progress file.
//!
//! The course is `website/wiki/learn/manifest.json`, written by
//! `scripts/build-wiki.py` from `docs/wiki/learn/`. Nothing here uses the
//! network.

use crate::overlays::{Overlay, PickerKind};
use crate::widgets::LineInput;
use lowlvl_core::diag::Severity;
use lowlvl_core::manifest::{MANIFEST_FILE, Manifest};
use lowlvl_core::paths::AppPaths;
use lowlvl_engine::arduino_cli::{ArduinoCli, CompileRequest};
use lowlvl_engine::doctor::{self, DoctorOptions, Status};
use lowlvl_engine::toolchain::{DetectOptions, detect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Starter files go to `<parent>/lowlvl-learn/<lesson-id>/`.
pub const FOLDER: &str = "lowlvl-learn";
pub const PROGRESS_FILE: &str = "learn-progress.json";
const WIKI: &str = "https://manuelrdev.github.io/lowlvl-cli/wiki/";
const MANIFEST: &str = include_str!("../../../website/wiki/learn/manifest.json");
const CIRCUITS: &[(&str, &str)] = &[
    (
        "1-1-blink.lsim",
        include_str!("../../../learn/circuits/1-1-blink.lsim"),
    ),
    (
        "1-2-ohms-law.lsim",
        include_str!("../../../learn/circuits/1-2-ohms-law.lsim"),
    ),
    (
        "1-3-button.lsim",
        include_str!("../../../learn/circuits/1-3-button.lsim"),
    ),
    (
        "1-4-sos-beacon.lsim",
        include_str!("../../../learn/circuits/1-4-sos-beacon.lsim"),
    ),
    (
        "2-1-potentiometer.lsim",
        include_str!("../../../learn/circuits/2-1-potentiometer.lsim"),
    ),
    (
        "4-1-pwm.lsim",
        include_str!("../../../learn/circuits/4-1-pwm.lsim"),
    ),
];

#[derive(Debug, Deserialize)]
pub struct Course {
    pub modules: Vec<Module>,
}

#[derive(Debug, Deserialize)]
pub struct Module {
    pub module: u8,
    pub title: String,
    pub optional: bool,
    pub duration_min: u32,
    pub lessons: Vec<Lesson>,
}

#[derive(Debug, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub slug: String,
    /// `1.4`
    pub number: String,
    pub title: String,
    pub duration_min: u32,
    pub prereqs: Vec<String>,
    pub objectives: Vec<String>,
    pub sim_project: Option<String>,
    pub verify: Option<Verify>,
    pub hints: Vec<String>,
    pub checklist: Vec<String>,
    pub board: Option<String>,
    /// File name → starter content.
    pub files: BTreeMap<String, String>,
}

/// What `learn check` can test without asking the learner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Verify {
    /// The Environment Doctor reports no failure.
    Doctor,
    /// The sketch was changed and builds.
    Compile,
    /// `lowlvl.toml` has at least this many `[env.*]` tables.
    Envs { min: usize },
    /// Like `Compile`, and the variables need less RAM than this.
    Ram { max_bytes: u64 },
}

/// The course in this program. A test parses it, so it cannot be malformed.
pub fn course() -> &'static Course {
    static COURSE: OnceLock<Course> = OnceLock::new();
    COURSE.get_or_init(|| {
        serde_json::from_str(MANIFEST).unwrap_or(Course {
            modules: Vec::new(),
        })
    })
}

impl Course {
    pub fn lessons(&self) -> impl Iterator<Item = &Lesson> {
        self.modules.iter().flat_map(|m| &m.lessons)
    }

    /// By id (`1-1-blink`), number (`1.1`, `1-1`) or name (`blink`).
    pub fn find(&self, wanted: &str) -> Option<&Lesson> {
        let w = wanted.trim().trim_end_matches('/').to_ascii_lowercase();
        self.lessons().find(|l| {
            l.id == w
                || l.number == w
                || l.number.replace('.', "-") == w
                || l.id.splitn(3, '-').nth(2) == Some(&w)
        })
    }

    /// The first lesson that is not completed yet.
    pub fn next(&self, p: &Progress) -> Option<&Lesson> {
        self.lessons().find(|l| !p.done(&l.id))
    }

    pub fn total(&self) -> usize {
        self.lessons().count()
    }

    pub fn completed(&self, p: &Progress) -> usize {
        self.lessons().filter(|l| p.done(&l.id)).count()
    }
}

impl Lesson {
    pub fn url(&self) -> String {
        format!("{WIKI}{}", self.slug)
    }
}

/// The last lesson that was started, and its folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Active {
    pub lesson: String,
    pub dir: PathBuf,
}

/// Written in the format that the wiki exports and imports, plus `active`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub version: u32,
    /// Lesson id → UTC time of completion.
    #[serde(default)]
    pub lessons: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<Active>,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            version: 1,
            lessons: BTreeMap::new(),
            active: None,
        }
    }
}

impl Progress {
    /// A missing file is an empty progress. A damaged one is an error, so that
    /// saving never replaces it without the learner knowing.
    pub fn load(path: &Path) -> Result<Self, String> {
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let p: Self = serde_json::from_str(&src).map_err(|e| {
            format!(
                "{} is damaged ({e}).\nRepair it, or start again with `lowlvl-cli learn reset`.",
                path.display()
            )
        })?;
        if p.version != 1 {
            return Err(format!(
                "{} was written by a newer lowlvl-cli",
                path.display()
            ));
        }
        Ok(p)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(err)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text + "\n").map_err(err)?;
        std::fs::rename(&tmp, path).map_err(err)
    }

    pub fn done(&self, id: &str) -> bool {
        self.lessons.contains_key(id)
    }

    /// Keeps the time of the first completion.
    pub fn complete(&mut self, id: &str) {
        self.lessons
            .entry(id.into())
            .or_insert_with(|| iso_time(lowlvl_engine::updater::now_secs()));
    }
}

/// `2026-12-23T10:00:00Z`, like the wiki's `toISOString()`.
fn iso_time(secs: u64) -> String {
    let s = lowlvl_engine::project::utc_stamp(secs); // 20261223-100000
    format!(
        "{}-{}-{}T{}:{}:{}Z",
        &s[..4],
        &s[4..6],
        &s[6..8],
        &s[9..11],
        &s[11..13],
        &s[13..15]
    )
}

pub fn progress_file(paths: &AppPaths) -> PathBuf {
    paths.config_dir.join(PROGRESS_FILE)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Started {
    pub dir: PathBuf,
    pub written: Vec<String>,
    /// Files that were there already. They are never overwritten.
    pub kept: Vec<String>,
}

/// The lesson's files, by name: starters, the project file and the circuit.
pub fn files(lesson: &Lesson) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = lesson
        .files
        .iter()
        .map(|(n, c)| (n.clone(), c.clone()))
        .collect();
    if lesson.files.keys().any(|n| n.ends_with(".ino")) {
        let fqbn = lesson.board.as_deref().unwrap_or("arduino:avr:uno");
        let env = fqbn.rsplit(':').next().unwrap_or("uno").to_lowercase();
        out.push((
            MANIFEST_FILE.into(),
            format!(
                "[project]\nname = \"{}\"\ndefault_env = \"{env}\"\n\n[env.{env}]\nfqbn = \"{fqbn}\"\nmonitor_baud = 115200\n",
                lesson.id
            ),
        ));
    }
    if let Some(name) = &lesson.sim_project
        && let Some((_, circuit)) = CIRCUITS.iter().find(|(n, _)| n == name)
    {
        out.push((name.clone(), (*circuit).into()));
    }
    out
}

/// Create `<parent>/lowlvl-learn/<id>/`. `None` if the lesson needs no files.
pub fn start(lesson: &Lesson, parent: &Path) -> Result<Option<Started>, String> {
    let files = files(lesson);
    if files.is_empty() {
        return Ok(None);
    }
    let dir = parent.join(FOLDER).join(&lesson.id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut out = Started {
        dir,
        ..Default::default()
    };
    for (name, content) in files {
        let path = out.dir.join(&name);
        let new = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match new.and_then(|mut f| std::io::Write::write_all(&mut f, content.as_bytes())) {
            Ok(()) => out.written.push(name),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => out.kept.push(name),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Ok(Some(out))
}

/// One line of `learn check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub ok: bool,
    pub text: String,
    /// What to do about it.
    pub fix: Option<String>,
}

fn pass(text: impl Into<String>) -> Finding {
    Finding {
        ok: true,
        text: text.into(),
        fix: None,
    }
}

fn fail(text: impl Into<String>, fix: impl Into<String>) -> Finding {
    Finding {
        ok: false,
        text: text.into(),
        fix: Some(fix.into()),
    }
}

/// Test what can be tested on this computer. Empty for a lesson without checks.
pub async fn check(
    lesson: &Lesson,
    dir: &Path,
    paths: Option<AppPaths>,
    version: &str,
    target: &str,
) -> Vec<Finding> {
    match lesson.verify {
        None => Vec::new(),
        Some(Verify::Doctor) => {
            let report = doctor::run(&DoctorOptions {
                paths,
                version: version.into(),
                target: target.into(),
            })
            .await;
            let failed: Vec<Finding> = report
                .checks
                .iter()
                .filter(|c| c.status == Status::Fail)
                .map(|c| {
                    fail(
                        format!("{}: {}", c.title, c.detail),
                        c.fix
                            .clone()
                            .unwrap_or_else(|| "Run `lowlvl-cli --doctor` for details.".into()),
                    )
                })
                .collect();
            if failed.is_empty() {
                vec![pass("The Environment Doctor reports 0 failures")]
            } else {
                failed
            }
        }
        Some(Verify::Envs { min }) => vec![check_envs(dir, min)],
        Some(Verify::Compile) => check_build(lesson, dir, None, paths).await,
        Some(Verify::Ram { max_bytes }) => check_build(lesson, dir, Some(max_bytes), paths).await,
    }
}

fn check_envs(dir: &Path, min: usize) -> Finding {
    match Manifest::load(dir) {
        Err(e) => fail("lowlvl.toml has a mistake", e),
        Ok(None) => fail(
            format!("No lowlvl.toml in {}", dir.display()),
            "Create it, or import a platformio.ini with `lowlvl-cli --import-pio .`",
        ),
        Ok(Some(m)) if m.env.len() < min => fail(
            format!("lowlvl.toml has {} of {min} environments", m.env.len()),
            "Add another [env.NAME] table with the fqbn of a second board.",
        ),
        Ok(Some(m)) => {
            let names: Vec<&str> = m.env.keys().map(String::as_str).collect();
            pass(format!(
                "lowlvl.toml has {} environments: {}",
                names.len(),
                names.join(", ")
            ))
        }
    }
}

/// Did the learner change the starter sketch?
fn check_changed(lesson: &Lesson, dir: &Path) -> Finding {
    let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let sketch = lesson.files.iter().find(|(n, _)| n.ends_with(".ino"));
    let Some((name, starter)) = sketch else {
        return pass("No starter sketch to compare");
    };
    match std::fs::read_to_string(dir.join(name)) {
        Err(_) => fail(
            format!("No {name} in {}", dir.display()),
            format!("Create it with `lowlvl-cli learn start {}`", lesson.id),
        ),
        Ok(s) if squeeze(&s) == squeeze(starter) => fail(
            format!("{name} is still the starter sketch"),
            "Do the Modify step of the lesson, then save the file.",
        ),
        Ok(_) => pass(format!("{name} was changed")),
    }
}

async fn check_build(
    lesson: &Lesson,
    dir: &Path,
    max_ram: Option<u64>,
    paths: Option<AppPaths>,
) -> Vec<Finding> {
    let changed = check_changed(lesson, dir);
    if !changed.ok {
        return vec![changed];
    }
    let request = match Manifest::load(dir) {
        Err(e) => return vec![changed, fail("lowlvl.toml has a mistake", e)],
        Ok(m) => m
            .as_ref()
            .and_then(Manifest::default_env)
            .map(|(_, env)| CompileRequest::from_env(dir, env)),
    };
    let request = match request {
        Some(Ok(r)) => r,
        Some(Err(e)) => return vec![changed, fail("No board to build for", e.to_string())],
        None => {
            return vec![
                changed,
                fail(
                    "lowlvl.toml names no board",
                    format!("Restore it with `lowlvl-cli learn start {}`", lesson.id),
                ),
            ];
        }
    };
    let home = crate::packages::root_for(paths.as_ref());
    let tools = detect(&DetectOptions {
        extra_dirs: vec![home.join("bin")],
        ..Default::default()
    })
    .await;
    let Some(tool) = tools.get("arduino-cli") else {
        return vec![
            changed,
            fail("arduino-cli not found", "Run `lowlvl-cli --doctor`."),
        ];
    };
    let board = request.fqbn.clone();
    let result = match ArduinoCli::new(&tool.path).compile(&request).await {
        Ok(r) => r,
        Err(e) => return vec![changed, fail("The build did not start", e.to_string())],
    };
    if !result.success {
        let first = result
            .diagnostics
            .items()
            .iter()
            .find(|d| d.severity == Severity::Error)
            .map(|d| format!("{} {}", d.location(), d.message))
            .or(result.error)
            .unwrap_or_else(|| "Run Verify in lowlvl-cli to see the messages.".into());
        return vec![changed, fail(format!("Does not build for {board}"), first)];
    }
    let mut out = vec![changed, pass(format!("Builds for {board}"))];
    if let Some(max) = max_ram {
        out.push(
            match result
                .sections
                .iter()
                .find(|s| s.name == "data")
                .map(|s| s.size)
            {
                Some(ram) if ram < max => pass(format!("Uses {ram} bytes of RAM (below {max})")),
                Some(ram) => fail(
                    format!("Uses {ram} bytes of RAM, the goal is below {max}"),
                    "Look for the largest variable in the Firmware Memory Inspector.",
                ),
                None => fail(
                    "The build reports no RAM size",
                    "Set the board to arduino:avr:uno in lowlvl.toml.",
                ),
            },
        );
    }
    out
}

impl crate::app::App {
    /// The lessons, with the next one selected. Enter starts one.
    pub(crate) fn open_lessons(&mut self) {
        let progress = match self.lesson_progress() {
            Ok((p, _)) => p,
            Err(e) => return self.set_status(e.replace('\n', " "), true),
        };
        let c = course();
        let next = c.next(&progress).map(|l| l.id.as_str());
        let items = c
            .lessons()
            .map(|l| {
                let mark = if progress.done(&l.id) { "✔" } else { " " };
                (
                    format!("{mark} {}  {}", l.number, l.title),
                    format!("{} min", l.duration_min),
                    l.id.clone(),
                )
            })
            .collect();
        self.overlays.push(Overlay::Picker {
            title: format!(
                "Guided Learning — {} of {} completed",
                c.completed(&progress),
                c.total()
            ),
            input: LineInput::default(),
            items,
            sel: c
                .lessons()
                .position(|l| Some(l.id.as_str()) == next)
                .unwrap_or(0),
            kind: PickerKind::Lesson,
        });
    }

    /// Create the lesson's files in the sketchbook and open them. A lesson
    /// without files opens in the wiki.
    pub(crate) fn start_lesson(&mut self, id: &str) {
        self.start_lesson_in(id, &lowlvl_engine::project::sketchbook_dir());
    }

    pub(crate) fn start_lesson_in(&mut self, id: &str, book: &Path) {
        let Some(lesson) = course().find(id) else {
            return;
        };
        match start(lesson, book) {
            Err(e) => self.set_status(e, true),
            Ok(started) => {
                let dir = started.map(|s| s.dir);
                if let Ok((mut p, file)) = self.lesson_progress() {
                    p.active = Some(Active {
                        lesson: lesson.id.clone(),
                        dir: dir
                            .clone()
                            .unwrap_or_else(|| book.join(FOLDER).join(&lesson.id)),
                    });
                    if let Err(e) = p.save(&file) {
                        return self.set_status(e, true);
                    }
                }
                match dir.filter(|_| !lesson.files.is_empty()) {
                    Some(dir) => {
                        self.open_path(dir);
                        self.set_status(
                            format!("Lesson {} · {}", lesson.number, lesson.url()),
                            false,
                        );
                    }
                    None => self.open_url(
                        &lesson.url(),
                        &format!("Lesson {} opens in your browser", lesson.number),
                    ),
                }
            }
        }
    }

    fn lesson_progress(&self) -> Result<(Progress, PathBuf), String> {
        let paths = self.paths.as_ref().ok_or("no config folder")?;
        let file = progress_file(paths);
        Ok((Progress::load(&file)?, file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_course_is_complete() {
        let c = course();
        assert_eq!((c.modules.len(), c.total()), (6, 21));
        for l in c.lessons() {
            assert_eq!(l.hints.len(), 3, "{}", l.id);
            assert!(
                !l.checklist.is_empty() && !l.objectives.is_empty(),
                "{}",
                l.id
            );
            assert!(l.prereqs.iter().all(|p| c.find(p).is_some()), "{}", l.id);
            for text in l.hints.iter().chain(&l.checklist) {
                assert!(
                    !text.contains("```") && !text.contains("[["),
                    "{}: {text}",
                    l.id
                );
            }
            if let Some(name) = &l.sim_project {
                assert!(files(l).iter().any(|(n, _)| n == name), "{}", l.id);
            }
            if let Some((_, toml)) = files(l).iter().find(|(n, _)| n == MANIFEST_FILE) {
                let m = Manifest::parse(toml).unwrap();
                assert!(m.default_env().is_some(), "{}", l.id);
            }
            if matches!(l.verify, Some(Verify::Compile | Verify::Ram { .. })) {
                assert!(l.files.contains_key(&format!("{}.ino", l.id)), "{}", l.id);
            }
        }
    }

    #[test]
    fn times_match_the_wiki() {
        assert_eq!(iso_time(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_time(1_798_020_005), "2026-12-23T10:00:05Z");
    }

    #[test]
    fn lessons_have_several_names() {
        let c = course();
        for name in ["1-1-blink", "1.1", "1-1", "blink", "BLINK", "1-1-blink/"] {
            assert_eq!(c.find(name).unwrap().id, "1-1-blink", "{name}");
        }
        for name in ["", "9.9", "../1-1-blink", "1"] {
            assert!(c.find(name).is_none(), "{name}");
        }
    }

    #[test]
    fn progress_survives_a_round_trip_and_never_hides_damage() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config").join(PROGRESS_FILE);
        let mut p = Progress::load(&file).unwrap();
        assert_eq!(p, Progress::default());
        assert_eq!(course().next(&p).unwrap().id, "0-1-choose-your-lab");
        p.complete("0-1-choose-your-lab");
        let first = p.lessons.clone();
        p.complete("0-1-choose-your-lab");
        assert_eq!(p.lessons, first);
        p.save(&file).unwrap();
        assert_eq!(Progress::load(&file).unwrap(), p);
        assert_eq!(course().completed(&p), 1);
        assert_eq!(course().next(&p).unwrap().id, "0-2-install-and-doctor");
        // a file exported by the wiki
        std::fs::write(
            &file,
            r#"{"version":1,"labs":{"1-1-blink":"x"},"lessons":{"1-1-blink":"2026-12-23T10:00:00.000Z"},"checks":{"1-1-blink":[0]}}"#,
        )
        .unwrap();
        assert!(Progress::load(&file).unwrap().done("1-1-blink"));
        for bad in ["{", "[]", r#"{"version":2}"#] {
            std::fs::write(&file, bad).unwrap();
            assert!(Progress::load(&file).is_err(), "{bad}");
        }
    }

    #[test]
    fn start_writes_files_once() {
        let dir = tempfile::tempdir().unwrap();
        let blink = course().find("1.1").unwrap();
        let s = start(blink, dir.path()).unwrap().unwrap();
        assert_eq!(s.dir, dir.path().join(FOLDER).join("1-1-blink"));
        assert_eq!(
            s.written,
            ["1-1-blink.ino", MANIFEST_FILE, "1-1-blink.lsim"]
        );
        std::fs::write(s.dir.join("1-1-blink.ino"), "mine").unwrap();
        let again = start(blink, dir.path()).unwrap().unwrap();
        assert!(again.written.is_empty());
        assert_eq!(again.kept.len(), 3);
        assert_eq!(
            std::fs::read_to_string(s.dir.join("1-1-blink.ino")).unwrap(),
            "mine"
        );
        assert_eq!(start(course().find("5.3").unwrap(), dir.path()), Ok(None));
    }

    #[tokio::test]
    async fn checks_explain_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let run = async |id: &str, dir: &Path| {
            check(course().find(id).unwrap(), dir, None, "0", "test").await
        };
        // the starter has one environment; the lesson asks for two
        let s = start(course().find("3.1").unwrap(), dir.path())
            .unwrap()
            .unwrap();
        let f = run("3.1", &s.dir).await;
        assert!(!f[0].ok && f[0].text.contains("1 of 2"), "{f:?}");
        let toml = s.dir.join(MANIFEST_FILE);
        let mut text = std::fs::read_to_string(&toml).unwrap();
        text += "[env.r4]\nfqbn = \"arduino:renesas_uno:unor4wifi\"\n";
        std::fs::write(&toml, text).unwrap();
        let f = run("3.1", &s.dir).await;
        assert!(f[0].ok && f[0].text.ends_with("r4, uno"), "{f:?}");
        std::fs::write(&toml, "[env.uno\n").unwrap();
        assert!(!run("3.1", &s.dir).await[0].ok);
        // an unchanged starter never passes, and stops before a build
        let s = start(course().find("1.1").unwrap(), dir.path())
            .unwrap()
            .unwrap();
        let f = run("1.1", &s.dir).await;
        assert!(
            f.len() == 1 && f[0].text.contains("still the starter"),
            "{f:?}"
        );
        assert!(
            run("1.1", dir.path()).await[0]
                .text
                .starts_with("No 1-1-blink.ino")
        );
        assert!(run("5.3", dir.path()).await.is_empty());
    }
}
