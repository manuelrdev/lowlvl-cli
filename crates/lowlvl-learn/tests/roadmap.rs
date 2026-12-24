// SPDX-License-Identifier: Apache-2.0
//! The student's path: locking, hints, checking, resetting. Needs no compiler.

use lowlvl_learn::catalog::Catalog;
use lowlvl_learn::manifest::{LEVELS, level_title};
use lowlvl_learn::progress::{Progress, Status};
use lowlvl_learn::student::{Student, Verdict, verify_solution};
use lowlvl_learn::tools::Toolbox;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn student(dir: &Path) -> Student {
    if !dir.join(".lowlvl").exists() {
        Progress::default().save(dir).unwrap();
    }
    Student::open(dir, Catalog::embedded().unwrap()).unwrap()
}

fn answer(s: &Student, id: &str) {
    let from = checkout().join("learn/solutions").join(id);
    for f in std::fs::read_dir(from).unwrap().flatten() {
        std::fs::copy(f.path(), s.dir(id).join(f.file_name())).unwrap();
    }
}

#[test]
fn a_level_opens_when_the_one_before_is_passed() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = student(dir.path());
    let level1: Vec<String> = s.catalog.level(1).map(|e| e.id.clone()).collect();
    let locked = s.catalog.level(3).next().unwrap().id.clone();
    let e = s.start(&locked).unwrap_err();
    assert!(e.contains("locked"), "{e}");
    assert!(level1.iter().all(|id| e.contains(id.as_str())), "{e}");
    assert!(!s.dir(&locked).exists());
    assert!(s.check(&locked).is_err() && s.hint(&locked, None).is_err());

    for (i, id) in level1.iter().enumerate() {
        assert_eq!(s.next().unwrap().id, *id);
        s.start(id).unwrap();
        assert!(!s.check(id).unwrap().passed, "{id}: the starter passes");
        assert_eq!(s.progress.status(id), Status::InProgress);
        answer(&s, id);
        let o = s.check(id).unwrap();
        assert!(o.passed, "{id}: {:?}", o.result);
        let last = i + 1 == level1.len();
        assert_eq!(o.unlocked, last.then_some(2));
    }
    // a wrong answer later does not take a pass away
    let file = s.find(&level1[0]).unwrap().starter_files[0].clone();
    std::fs::write(s.dir(&level1[0]).join(file), "").unwrap();
    assert!(!s.check(&level1[0]).unwrap().passed);
    let again = student(dir.path());
    assert_eq!(again.progress.status(&level1[0]), Status::Passed);
    assert!(again.progress.unlocked(&again.catalog, 2));
    assert!(!again.progress.unlocked(&again.catalog, 3));
}

#[test]
fn start_and_reset_never_lose_work() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = student(dir.path());
    let id = "l1-voltage-divider";
    assert!(s.start(id).unwrap().contains(&"divider.cir".to_string()));
    let file = s.dir(id).join("divider.cir");
    std::fs::write(&file, "my work").unwrap();
    std::fs::write(s.dir(id).join("notes.txt"), "mine").unwrap();
    assert!(s.start(id).unwrap().is_empty());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "my work");

    let first = s.reset(id).unwrap().unwrap();
    let second = s.reset(id).unwrap().unwrap();
    assert_ne!(first, second);
    assert_eq!(
        std::fs::read_to_string(first.join("divider.cir")).unwrap(),
        "my work"
    );
    assert_eq!(
        std::fs::read_to_string(first.join("notes.txt")).unwrap(),
        "mine"
    );
    assert!(std::fs::read_to_string(&file).unwrap().contains("TODO"));
}

#[test]
fn a_circuit_can_be_opened_after_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = student(dir.path());
    let why = s.circuit("l1-first-circuit").unwrap_err();
    assert!(why.contains("lowlvl start"), "{why}");
    s.start("l1-first-circuit").unwrap();
    assert!(s.circuit("l1-first-circuit").unwrap().is_file());
    s.start("l1-ohms-law").unwrap();
    assert!(s.circuit("l1-ohms-law").is_err());
}

#[test]
fn hints_come_one_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = student(dir.path());
    let id = "l1-led-resistor";
    assert!(s.hint(id, Some(3)).unwrap_err().contains("hint 1"));
    let given: Vec<u8> = (0..4).map(|_| s.hint(id, None).unwrap().0).collect();
    assert_eq!(given, [1, 2, 3, 3]);
    assert_eq!(s.hint(id, Some(1)).unwrap().0, 1);
}

#[test]
fn lessons_match_the_exercises() {
    let cat = Catalog::embedded().unwrap();
    for level in 1..=LEVELS {
        let text = cat.file(&format!("lessons/level-{level}.md")).unwrap();
        let text = std::str::from_utf8(text).unwrap();
        let title = format!("title: \"Level {level}: {}\"", level_title(level));
        assert!(text.contains(&title), "level {level}: {title}");
        let heads: Vec<_> = text.lines().filter_map(|l| l.strip_prefix("## ")).collect();
        let want = [
            "Prerequisites & Unlock Requirement",
            "Core Concept",
            "Worked Example",
            "Common Pitfalls & Safety Notes",
            "Hands-On Exercises",
            "Book References",
        ];
        assert_eq!(heads, want, "level {level}");
        for e in cat.level(level) {
            assert!(
                text.contains(&format!("`{}`: {}", e.id, e.title)),
                "{}",
                e.id
            );
            assert!(
                !e.book_refs.is_empty() || !e.references.is_empty(),
                "{}",
                e.id
            );
        }
    }
}

/// Exercises whose compiler is missing are skipped here; CI runs
/// `lowlvl verify-solutions`, which does not allow that.
#[test]
fn every_solution_passes_and_no_starter_does() {
    let root = checkout();
    let cat = Catalog::from_checkout(&root).unwrap();
    assert!(!cat.exercises.is_empty());
    let tools = Toolbox::detect();
    // independent of each other, so a few threads share the list
    let next = AtomicUsize::new(0);
    let broken = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(e) = cat.exercises.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Verdict::Broken(why) =
                        verify_solution(&cat, &tools, e, &root.join("learn/solutions"))
                    {
                        broken.lock().unwrap().push(format!("{}: {why}", e.id));
                    }
                }
            });
        }
    });
    let broken = broken.into_inner().unwrap();
    assert!(broken.is_empty(), "{}", broken.join("\n\n"));
}

/// Without any compiler an exercise is skipped, never reported as broken.
#[test]
fn a_missing_compiler_is_not_a_broken_solution() {
    let root = checkout();
    let cat = Catalog::from_checkout(&root).unwrap();
    let tools = Toolbox::default();
    let solutions = root.join("learn/solutions");
    let mut skipped = 0;
    for e in &cat.exercises {
        match verify_solution(&cat, &tools, e, &solutions) {
            Verdict::Broken(why) => panic!("{}: {why}", e.id),
            Verdict::Skipped(_) => skipped += 1,
            Verdict::Ok => {}
        }
    }
    assert!(skipped > 0, "the empty toolbox still found a compiler");
}
