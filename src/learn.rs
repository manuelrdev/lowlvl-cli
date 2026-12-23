// SPDX-License-Identifier: Apache-2.0
//! `lowlvl-cli learn`: list, start and check the lessons of Guided Learning.
//! Works offline; the lesson texts are in the wiki.

use clap::{Parser, Subcommand};
use lowlvl_core::paths::AppPaths;
use lowlvl_tui::learn::{self, Active, FOLDER, Lesson, Progress, course};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "lowlvl-cli learn",
    about = "Guided Learning: 21 short lessons, from the first blink to an RTOS",
    after_help = "LESSON is a number (1.1), a name (blink) or both (1-1-blink).\nWithout it, the lesson of the current folder is used, or the one you started last."
)]
struct LearnCli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Show all lessons, your progress and the next lesson
    List,
    /// Create ./lowlvl-learn/LESSON/ with the starter files
    Start {
        /// Default: the next lesson
        lesson: Option<String>,
    },
    /// Check your work and mark the lesson as completed
    Check {
        lesson: Option<String>,
        /// Do not ask about the points that only you can see
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Show a hint: 1 is a nudge, 2 says where to look, 3 is the solution
    Hint {
        #[arg(default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        level: u8,
        lesson: Option<String>,
    },
    /// Forget all progress; your files stay
    Reset {
        /// Do not ask
        #[arg(long, short = 'y')]
        yes: bool,
    },
}

/// The `learn` word, when it is the first argument.
pub fn wanted(args: &[std::ffi::OsString]) -> bool {
    args.get(1).is_some_and(|a| a == "learn")
}

pub fn run(args: Vec<std::ffi::OsString>, version: &str, target: &str) -> ExitCode {
    let cli = LearnCli::parse_from(args);
    let Some(paths) = AppPaths::detect() else {
        eprintln!("lowlvl-cli learn: no config folder (is HOME set?)");
        return ExitCode::FAILURE;
    };
    lowlvl_engine::portable::init(Some(&paths));
    let cwd = std::env::current_dir().unwrap_or_default();
    match execute(
        cli.command.unwrap_or(Cmd::List),
        paths,
        &cwd,
        version,
        target,
    ) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("lowlvl-cli learn: {e}");
            ExitCode::from(2)
        }
    }
}

/// `Ok(false)` when a check did not pass.
fn execute(
    cmd: Cmd,
    paths: AppPaths,
    cwd: &Path,
    version: &str,
    target: &str,
) -> Result<bool, String> {
    let file = learn::progress_file(&paths);
    if let Cmd::Reset { yes } = cmd {
        return reset(&file, yes);
    }
    let mut progress = Progress::load(&file)?;
    match cmd {
        Cmd::List => out(&list(&progress)),
        Cmd::Start { lesson } => {
            let lesson = match lesson {
                Some(name) => find(&name)?,
                None => course()
                    .next(&progress)
                    .ok_or("all lessons are completed; name one to start it again")?,
            };
            out(&start(lesson, cwd, &mut progress)?);
            progress.save(&file)?;
        }
        Cmd::Hint { level, lesson } => {
            let (lesson, _) = current(lesson, cwd, &progress)?;
            let mut text = format!("Lesson {}: {}\n\n", lesson.number, lesson.title);
            text += &lesson.hints[usize::from(level) - 1];
            if level < 3 {
                text += &format!("\n\nStill stuck? lowlvl-cli learn hint {}", level + 1);
            }
            out(&text);
        }
        Cmd::Check { lesson, yes } => {
            let (lesson, dir) = current(lesson, cwd, &progress)?;
            out(&format!("Lesson {}: {}", lesson.number, lesson.title));
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            let found = rt.block_on(learn::check(lesson, &dir, Some(paths), version, target));
            for f in &found {
                out(&format!("  [{}] {}", if f.ok { "✔" } else { "✖" }, f.text));
                if let Some(fix) = &f.fix {
                    out(&format!("      ↳ {}", fix.replace('\n', "\n        ")));
                }
            }
            if found.iter().any(|f| !f.ok) {
                out("\nNot yet. Fix the point marked ✖, or run `lowlvl-cli learn hint`.");
                return Ok(false);
            }
            out(if found.is_empty() {
                "\nThis lesson has no automatic check. Compare your work with the list:"
            } else {
                "\nThe computer cannot see the rest. Compare your work with the list:"
            });
            for item in &lesson.checklist {
                out(&format!("  - {item}"));
            }
            if !yes && !confirm("\nIs all of this true? [y/N] ") {
                out("Not marked as completed. Run the check again when you are ready.");
                return Ok(false);
            }
            progress.complete(&lesson.id);
            progress.save(&file)?;
            out(&format!("\n✔ Lesson {} completed.", lesson.number));
            if let Some(next) = course().next(&progress) {
                out(&format!("Next: {}", next_line(next)));
            } else {
                out("That was the last lesson. The Learning Roadmap goes deeper.");
            }
        }
        Cmd::Reset { .. } => {}
    }
    Ok(true)
}

/// Print a line; a closed pipe (`| head`) is not an error worth a panic.
fn out(text: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{text}");
}

fn confirm(question: &str) -> bool {
    print!("{question}");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok()
        && ["y", "yes"].contains(&answer.trim().to_ascii_lowercase().as_str())
}

fn find(name: &str) -> Result<&'static Lesson, String> {
    course()
        .find(name)
        .ok_or_else(|| format!("no lesson '{name}' (see `lowlvl-cli learn list`)"))
}

/// The lesson that is meant, and the folder with its files.
fn current(
    name: Option<String>,
    cwd: &Path,
    progress: &Progress,
) -> Result<(&'static Lesson, PathBuf), String> {
    let here = cwd.ancestors().find_map(|d| {
        let l = course().find(d.file_name()?.to_str()?)?;
        (d.file_name()? == l.id.as_str()).then(|| (l, d.to_path_buf()))
    });
    let active = progress.active.as_ref();
    let lesson = match (name, &here, active) {
        (Some(n), _, _) => find(&n)?,
        (None, Some((l, _)), _) => l,
        (None, None, Some(a)) => find(&a.lesson)?,
        (None, None, None) => {
            return Err("name a lesson, or start one with `lowlvl-cli learn start`".into());
        }
    };
    let dir = here
        .filter(|(l, _)| l.id == lesson.id)
        .map(|(_, d)| d)
        .or_else(|| {
            active
                .filter(|a| a.lesson == lesson.id)
                .map(|a| a.dir.clone())
        })
        .unwrap_or_else(|| cwd.join(FOLDER).join(&lesson.id));
    Ok((lesson, dir))
}

fn next_line(l: &Lesson) -> String {
    format!(
        "{} {} ({} min)   lowlvl-cli learn start {}",
        l.number, l.title, l.duration_min, l.number
    )
}

fn list(p: &Progress) -> String {
    let c = course();
    let next = c.next(p);
    let mut s = format!(
        "Guided Learning · {} of {} lessons completed\n",
        c.completed(p),
        c.total()
    );
    for m in &c.modules {
        s += &format!(
            "\nModule {}: {} · {} min{}\n",
            m.module,
            m.title,
            m.duration_min,
            if m.optional { " · optional" } else { "" }
        );
        for l in &m.lessons {
            s += &format!(
                "  [{}] {}  {:<44} {:>2} min{}\n",
                if p.done(&l.id) { "✔" } else { " " },
                l.number,
                l.title,
                l.duration_min,
                if next.is_some_and(|n| n.id == l.id) {
                    "  ← next"
                } else {
                    ""
                }
            );
        }
    }
    s + &match next {
        Some(l) => format!("\nNext: {}", next_line(l)),
        None => "\nAll lessons are completed.".into(),
    }
}

fn start(lesson: &Lesson, cwd: &Path, progress: &mut Progress) -> Result<String, String> {
    let mut s = format!(
        "Lesson {}: {} ({} min)\n",
        lesson.number, lesson.title, lesson.duration_min
    );
    for goal in &lesson.objectives {
        s += &format!("  - {goal}\n");
    }
    let open: Vec<&str> = lesson
        .prereqs
        .iter()
        .filter(|id| !progress.done(id))
        .filter_map(|id| course().find(id))
        .map(|l| l.number.as_str())
        .collect();
    if !open.is_empty() {
        s += &format!("\nTip: this lesson builds on {}.\n", open.join(" and "));
    }
    let started = learn::start(lesson, cwd)?;
    let mut steps = vec![format!("Read the lesson:  {}", lesson.url())];
    let mut dir = cwd.join(FOLDER).join(&lesson.id);
    if let Some(st) = started {
        dir = st.dir;
        let shown = Path::new(".").join(FOLDER).join(&lesson.id);
        s += &format!("\nFiles in {}\n", shown.display());
        for name in &st.written {
            s += &format!("  + {name}\n");
        }
        for name in &st.kept {
            s += &format!("  = {name} (kept your version)\n");
        }
        if !lesson.files.is_empty() {
            steps.push(format!("Open the project: lowlvl-cli {}", shown.display()));
        }
        if let Some(circuit) = &lesson.sim_project {
            steps.push(format!(
                "In the simulator: lowlvl-sim {}",
                shown.join(circuit).display()
            ));
        }
    }
    steps.push("Check your work:  lowlvl-cli learn check".into());
    s += "\n";
    for (i, step) in steps.iter().enumerate() {
        s += &format!("{}. {step}\n", i + 1);
    }
    progress.active = Some(Active {
        lesson: lesson.id.clone(),
        dir,
    });
    Ok(s.trim_end().into())
}

fn reset(file: &Path, yes: bool) -> Result<bool, String> {
    if !file.exists() {
        out("There is no progress to reset.");
        return Ok(true);
    }
    if !yes && !confirm("Forget all lesson progress? Your files stay. [y/N] ") {
        out("Nothing was changed.");
        return Ok(true);
    }
    std::fs::remove_file(file).map_err(|e| format!("{}: {e}", file.display()))?;
    out("Progress deleted.");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<LearnCli, clap::Error> {
        LearnCli::try_parse_from(std::iter::once("learn").chain(args.iter().copied()))
    }

    #[test]
    fn arguments() {
        assert!(parse(&[]).unwrap().command.is_none());
        assert!(matches!(
            parse(&["hint"]).unwrap().command,
            Some(Cmd::Hint { level: 1, .. })
        ));
        assert!(matches!(
            parse(&["hint", "3", "blink"]).unwrap().command,
            Some(Cmd::Hint {
                level: 3,
                lesson: Some(_)
            })
        ));
        assert!(parse(&["hint", "4"]).is_err());
        assert!(wanted(&["lowlvl-cli".into(), "learn".into()]));
        assert!(!wanted(&["lowlvl-cli".into(), "./learn".into()]));
    }

    #[test]
    fn list_marks_done_and_next() {
        let mut p = Progress::default();
        p.complete("0-1-choose-your-lab");
        let s = list(&p);
        assert!(s.contains("1 of 21"), "{s}");
        assert!(s.contains("[✔] 0.1") && s.contains("[ ] 0.2"), "{s}");
        assert_eq!(s.matches("← next").count(), 1);
        for l in course().lessons() {
            p.complete(&l.id);
        }
        assert!(list(&p).ends_with("All lessons are completed."));
    }

    #[test]
    fn the_lesson_comes_from_name_folder_or_last_start() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path();
        let mut p = Progress::default();
        assert!(current(None, cwd, &p).is_err());
        assert!(current(Some("nope".into()), cwd, &p).is_err());
        let text = start(find("1.4").unwrap(), cwd, &mut p).unwrap();
        assert!(text.contains("builds on 1.2 and 1.3"), "{text}");
        let sos = cwd.join(FOLDER).join("1-4-sos-beacon");
        let (l, d) = current(None, Path::new("/"), &p).unwrap();
        assert_eq!((l.number.as_str(), &d), ("1.4", &sos));
        // inside another lesson's folder, that lesson wins
        let inside = cwd.join(FOLDER).join("1-1-blink").join("src");
        let (l, d) = current(None, &inside, &p).unwrap();
        assert_eq!(
            (l.number.as_str(), Some(d.as_path())),
            ("1.1", inside.parent())
        );
        // a folder that is only called "blink" is not a lesson
        assert_eq!(
            current(None, Path::new("/x/blink"), &p).unwrap().0.number,
            "1.4"
        );
    }
}
