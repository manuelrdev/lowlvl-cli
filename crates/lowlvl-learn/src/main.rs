// SPDX-License-Identifier: Apache-2.0
//! `lowlvl`: the command line of the learning roadmap.
#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use lowlvl_core::paths::{find_companion_binary, find_known_companion};
use lowlvl_learn::catalog::Catalog;
use lowlvl_learn::manifest::{CATEGORIES, LEVELS, level_title};
use lowlvl_learn::progress::{LevelState, Progress, Status, find_root};
use lowlvl_learn::student::{Outcome, Student, Verdict, verify_solution};
use lowlvl_learn::tools::Toolbox;
use lowlvl_learn::verify::Error;
use std::io::{IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, SystemTime};

const SIM: &str = "lowlvl-sim";
const WIKI: &str = "https://manuelrdev.github.io/lowlvl-cli/wiki/roadmap";

/// `println!` that ends quietly when the output is closed early (`| head`).
macro_rules! say {
    ($($arg:tt)*) => {
        if writeln!(std::io::stdout().lock(), $($arg)*).is_err() {
            std::process::exit(0);
        }
    };
}

#[derive(Parser)]
#[command(
    name = "lowlvl",
    version,
    about = "Learn electronics, embedded C and firmware, one checked exercise at a time",
    after_help = "Start with:  lowlvl init  →  lowlvl roadmap  →  lowlvl start <exercise>"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Set up this folder and show which tools are installed
    Init,
    /// Show the ten levels and your progress
    Roadmap,
    /// Read the lesson of a level or an exercise
    Read {
        /// A level (1-10) or an exercise id
        lesson: String,
        /// Open the wiki page in the browser instead
        #[arg(long)]
        web: bool,
    },
    /// Create the files of an exercise in workspace/
    Start { exercise: String },
    /// Open the circuit of an exercise in lowlvl-sim
    Open { exercise: String },
    /// Show the next of three hints
    Hint {
        exercise: String,
        /// Show hint 1, 2 or 3 again
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=3))]
        tier: Option<u8>,
    },
    /// Check your answer
    Check {
        #[arg(required_unless_present = "all")]
        exercise: Option<String>,
        /// Check every exercise you have started
        #[arg(long, conflicts_with = "exercise")]
        all: bool,
    },
    /// Check again whenever you save a file
    Watch {
        /// Default: the next exercise that is not passed
        exercise: Option<String>,
    },
    /// Bring the starter files back (yours are kept in .lowlvl/backup)
    Reset { exercise: String },
    /// For maintainers: check every reference solution of a checkout
    VerifySolutions {
        /// Only this level
        #[arg(long)]
        level: Option<u8>,
        /// Count exercises whose compiler is missing as skipped, not failed
        #[arg(long)]
        allow_missing_tools: bool,
    },
}

#[derive(Clone, Copy)]
struct Style(bool);

impl Style {
    fn paint(self, code: &str, s: &str) -> String {
        if self.0 {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn good(self, s: &str) -> String {
        self.paint("32", s)
    }
    fn bad(self, s: &str) -> String {
        self.paint("31", s)
    }
    fn warn(self, s: &str) -> String {
        self.paint("33", s)
    }
    fn dim(self, s: &str) -> String {
        self.paint("2", s)
    }
    fn bold(self, s: &str) -> String {
        self.paint("1", s)
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    match run(cli.command, Style(color)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("lowlvl: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(cmd: Cmd, st: Style) -> Result<bool, String> {
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    if let Cmd::VerifySolutions {
        level,
        allow_missing_tools,
    } = cmd
    {
        return verify_solutions(&here, level, allow_missing_tools, st);
    }
    let catalog = Catalog::embedded()?;
    match cmd {
        Cmd::Init => init(&here, &catalog, st),
        Cmd::Roadmap => {
            // useful before `init` as well
            let progress = match find_root(&here) {
                Some(root) => Progress::load(&root)?,
                None => Progress::default(),
            };
            roadmap(&catalog, &progress, st);
            Ok(true)
        }
        Cmd::Read { lesson, web } => read(&catalog, &lesson, web, st),
        Cmd::Start { exercise } => {
            let mut s = Student::open(&here, catalog)?;
            let written = s.start(&exercise)?;
            let e = s.find(&exercise)?;
            say!("{}\n\n{}\n", st.bold(&e.title), e.problem.trim());
            let dir = s.dir(&exercise);
            say!("Folder: {}", dir.display());
            if written.is_empty() {
                say!("Your files were already there and are unchanged.");
            } else {
                say!("Created: {}", written.join(", "));
            }
            let open = s.circuit(&exercise).is_ok();
            let open = if open {
                format!("lowlvl open {exercise}   then   ")
            } else {
                String::new()
            };
            say!("\nNext:  {open}lowlvl check {exercise}\nStuck: lowlvl hint {exercise}");
            Ok(true)
        }
        Cmd::Open { exercise } => {
            let circuit = Student::open(&here, catalog)?.circuit(&exercise)?;
            let sim = find_companion_binary(SIM, None).ok_or_else(|| {
                format!("{SIM} is not installed; {WIKI}/start/ explains how to get it")
            })?;
            Command::new(&sim)
                .arg(&circuit)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("cannot start {}: {e}", sim.display()))?;
            say!("Opened {} in {SIM}", circuit.display());
            Ok(true)
        }
        Cmd::Hint { exercise, tier } => {
            let (n, text) = Student::open(&here, catalog)?.hint(&exercise, tier)?;
            say!("{}\n{text}", st.bold(&format!("Hint {n} of 3")));
            Ok(true)
        }
        Cmd::Check { exercise, all } => {
            let mut s = Student::open(&here, catalog)?;
            let ids: Vec<String> = match exercise {
                Some(id) => vec![id],
                None => s
                    .catalog
                    .exercises
                    .iter()
                    .filter(|e| s.dir(&e.id).is_dir() && s.unlocked(&e.id).is_ok())
                    .map(|e| e.id.clone())
                    .collect(),
            };
            if all && ids.is_empty() {
                return Err("no exercise has been started yet; see `lowlvl roadmap`".into());
            }
            let mut good = true;
            for id in &ids {
                let o = s.check(id)?;
                report(&s, id, &o, st);
                good &= o.passed;
            }
            Ok(good)
        }
        Cmd::Watch { exercise } => watch(Student::open(&here, catalog)?, exercise, st),
        Cmd::Reset { exercise } => {
            let mut s = Student::open(&here, catalog)?;
            let backup = s.reset(&exercise)?;
            say!(
                "{} has its starter files again.",
                s.dir(&exercise).display()
            );
            if let Some(b) = backup {
                say!("Your version is in {}", b.display());
            }
            Ok(true)
        }
        Cmd::VerifySolutions { .. } => Ok(true),
    }
}

fn init(here: &Path, catalog: &Catalog, st: Style) -> Result<bool, String> {
    let root = match find_root(here) {
        Some(root) => {
            Progress::load(&root)?;
            say!(
                "Already set up in {}; your progress is unchanged.",
                root.display()
            );
            root
        }
        None => {
            Progress::default().save(here)?;
            say!("Set up {}", here.display());
            here.to_path_buf()
        }
    };
    let t = Toolbox::detect();
    let core = t.arduino_core();
    let core = core.map(|c| c.root.join("cores/arduino/Arduino.h"));
    say!("\n{}", st.bold("Tools"));
    say!("  {} {:<22} built in", st.good("✔"), "circuits, ATmega328P");
    say!("  {} {:<22} built in", st.good("✔"), "RISC-V RV32I");
    let row = |name: &str, found: Option<PathBuf>, need: &str| {
        let missing = found.is_none();
        let (mark, what) = match found {
            Some(p) => (st.good("✔"), p.display().to_string()),
            None => (st.warn("–"), format!("not found; {need}")),
        };
        say!("  {mark} {name:<22} {what}");
        missing
    };
    let mut missing = false;
    missing |= row(SIM, find_known_companion(SIM, None), "needed for level 1");
    missing |= row("C compiler", t.host_cc(), "needed from level 3");
    missing |= row("C++ compiler", t.host_cxx(), "needed from level 4");
    missing |= row("avr-gcc", t.avr_gcc(), "needed from level 5");
    missing |= row("Arduino AVR core", core, "needed for level 5");
    missing |= row("RISC-V gcc", t.riscv_gcc(), "needed for levels 8 and 9");
    say!("\n{}", st.bold("Optional"));
    for (name, what) in [
        ("ngspice", "compare circuits with another simulator"),
        (
            "qemu-system-riscv32",
            "run RISC-V programs on another machine",
        ),
        ("renode", "simulate whole boards"),
        ("wokwi-cli", "simulate boards online"),
    ] {
        row(name, t.which(name), what);
    }
    if missing {
        say!("\n{WIKI}/start/ explains how to install what is missing.");
    }
    let progress = Progress::load(&root)?;
    let s = catalog
        .exercises
        .iter()
        .find(|e| progress.unlocked(catalog, e.level) && progress.status(&e.id) != Status::Passed);
    if let Some(e) = s {
        say!(
            "\nNext:  lowlvl read {}   then   lowlvl start {}",
            e.level,
            e.id
        );
    }
    Ok(true)
}

fn roadmap(cat: &Catalog, p: &Progress, st: Style) {
    for (_, title, levels) in CATEGORIES {
        say!("\n{}", st.bold(title));
        for level in levels {
            let state = p.level_state(cat, level);
            let all: Vec<_> = cat.level(level).filter(|e| e.required).collect();
            let done = all.len() - p.remaining(cat, level).len();
            let badge = match state {
                LevelState::Locked => st.dim("LOCKED     "),
                LevelState::Empty => st.dim("COMING SOON"),
                LevelState::Unlocked => st.warn("UNLOCKED   "),
                LevelState::InProgress => st.warn("IN PROGRESS"),
                LevelState::Passed => st.good("PASSED     "),
            };
            let count = if all.is_empty() {
                String::new()
            } else {
                st.dim(&format!("  {done}/{}", all.len()))
            };
            say!("  {badge}  Level {level:<2} {}{count}", level_title(level));
            if matches!(state, LevelState::Locked | LevelState::Passed) {
                continue;
            }
            for e in cat.level(level) {
                let mark = match p.status(&e.id) {
                    Status::Passed => st.good("✔"),
                    Status::InProgress => st.warn("…"),
                    Status::NotStarted => "·".into(),
                };
                let extra = if e.required { "" } else { " (extra)" };
                say!("               {mark} {:<22} {}{extra}", e.id, e.title);
            }
        }
    }
    let total = cat.exercises.iter().filter(|e| e.required).count();
    let left: usize = (1..=LEVELS).map(|l| p.remaining(cat, l).len()).sum();
    let done = total - left;
    let percent = (done * 100).checked_div(total).unwrap_or(0);
    let bar = percent / 5;
    say!(
        "\n[{}{}] {percent} %  {done} of {total} exercises passed",
        "█".repeat(bar),
        "░".repeat(20 - bar)
    );
}

fn read(cat: &Catalog, lesson: &str, web: bool, st: Style) -> Result<bool, String> {
    let level = match lesson.parse::<u8>() {
        Ok(n) if (1..=LEVELS).contains(&n) => n,
        Ok(_) => return Err(format!("levels go from 1 to {LEVELS}")),
        Err(_) => {
            cat.get(lesson)
                .ok_or_else(|| format!("{lesson:?} is neither a level nor an exercise"))?
                .level
        }
    };
    let url = format!("{WIKI}/level-{level}/");
    if web {
        let (program, args): (&str, &[&str]) = if cfg!(windows) {
            ("explorer", &[])
        } else if cfg!(target_os = "macos") {
            ("open", &[])
        } else {
            ("xdg-open", &[])
        };
        std::process::Command::new(program)
            .args(args)
            .arg(&url)
            .spawn()
            .map_err(|e| format!("{program}: {e}; the page is {url}"))?;
        say!("Opening {url}");
        return Ok(true);
    }
    let bytes = cat
        .file(&format!("lessons/level-{level}.md"))
        .ok_or("this lesson is missing")?;
    say!(
        "{}",
        st.bold(&format!("Level {level}: {}", level_title(level)))
    );
    say!("{}", terminal_text(&String::from_utf8_lossy(bytes), st));
    say!("{}", st.dim(&format!("On the web: {url}")));
    Ok(true)
}

/// The wiki's Markdown, without its front matter and link targets.
fn terminal_text(md: &str, st: Style) -> String {
    let body = md
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---\n"))
        .map_or(md, |s| s.1);
    let mut out = String::new();
    let mut code = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            out.push_str(&format!("    {line}\n"));
            continue;
        }
        // a terminal shows no pictures, but a schematic should not go missing
        if let Some(picture) = line.strip_prefix("![") {
            if let Some((caption, _)) = picture.split_once("](schematics/") {
                out.push_str(&format!("[Schematic on the wiki page] {caption}\n"));
            }
            continue;
        }
        let heading = line.trim_start_matches('#');
        if heading.len() < line.len() && heading.starts_with(' ') {
            out.push_str(&format!("{}\n", st.bold(heading.trim())));
            continue;
        }
        let mut text = String::new();
        let mut rest = line;
        // [label](target) → label
        while let Some(i) = rest.find("](") {
            let Some(end) = rest[i..].find(')') else {
                break;
            };
            let Some(open) = rest[..i].rfind('[') else {
                break;
            };
            text.push_str(&rest[..open]);
            text.push_str(&rest[open + 1..i]);
            rest = &rest[i + end + 1..];
        }
        text.push_str(rest);
        out.push_str(
            &text
                .replace("**", "")
                .replace("[!", "[")
                .replace('`', "")
                .replace("\\|", "|"),
        );
        out.push('\n');
    }
    out
}

fn report(s: &Student, id: &str, o: &Outcome, st: Style) {
    say!("{}", st.bold(id));
    let indent = |t: &str| t.replace('\n', "\n      ");
    match &o.result {
        Ok(checks) => {
            for c in checks {
                let mark = if c.ok { st.good("✔") } else { st.bad("✘") };
                say!("  {mark} {}", c.name);
                if !c.ok && !c.detail.is_empty() {
                    say!("      {}", indent(&c.detail));
                }
            }
        }
        Err(Error::Student(m)) => {
            say!("  {} {}", st.bad("✘"), indent(m));
        }
        Err(Error::MissingTool(m)) => {
            say!("  {} cannot be checked yet: {}", st.warn("–"), indent(m));
        }
        Err(Error::Exercise(m)) => {
            say!(
                "  {} the exercise is broken, not your answer: {}",
                st.bad("!"),
                indent(m)
            );
        }
    }
    if o.passed {
        say!("  {}", st.good("PASSED"));
        if let Some(level) = o.unlocked {
            say!(
                "\n{}",
                st.good(&format!("Level {level} is open: {}", level_title(level)))
            );
        }
        match s.next() {
            Some(e) => say!("\nNext:  lowlvl start {}   {}", e.id, st.dim(&e.title)),
            None => say!("\nEvery exercise that is open is passed."),
        };
    } else if matches!(o.result, Ok(_) | Err(Error::Student(_))) {
        say!("\nStuck? lowlvl hint {id}");
    }
}

/// Newest change and number of files below `dir`.
fn fingerprint(dir: &Path) -> (Option<SystemTime>, usize) {
    let mut state = (None, 0);
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                todo.push(e.path());
            } else {
                state.0 = state.0.max(meta.modified().ok());
                state.1 += 1;
            }
        }
    }
    state
}

fn watch(mut s: Student, wanted: Option<String>, st: Style) -> Result<bool, String> {
    let mut id = match &wanted {
        Some(id) => s.unlocked(id)?.id.clone(),
        None => s
            .next()
            .ok_or("every exercise that is open is passed")?
            .id
            .clone(),
    };
    loop {
        if !s.dir(&id).is_dir() {
            s.start(&id)?;
            say!("Started {id}: {}\n", s.dir(&id).display());
        }
        let seen = fingerprint(&s.dir(&id));
        let o = s.check(&id)?;
        report(&s, &id, &o, st);
        if o.passed {
            if wanted.is_some() {
                return Ok(true);
            }
            match s.next().map(|e| e.id.clone()) {
                Some(next) => id = next,
                None => return Ok(true),
            }
            continue;
        }
        say!("{}", st.dim("\nWatching for changes. Ctrl+C stops."));
        while fingerprint(&s.dir(&id)) == seen {
            std::thread::sleep(Duration::from_millis(400));
        }
        // editors write in several steps
        std::thread::sleep(Duration::from_millis(100));
        say!("");
    }
}

fn verify_solutions(
    here: &Path,
    level: Option<u8>,
    allow_missing: bool,
    st: Style,
) -> Result<bool, String> {
    let root = here
        .ancestors()
        .find(|d| d.join("learn/solutions").is_dir() && d.join("learn/exercises").is_dir())
        .ok_or("run this inside a checkout of lowlvl-cli (learn/solutions was not found)")?;
    let catalog = Catalog::from_checkout(root)?;
    let tools = Toolbox::detect();
    let (mut ok, mut skipped, mut broken) = (0, 0, 0);
    for e in catalog
        .exercises
        .iter()
        .filter(|e| level.is_none_or(|l| l == e.level))
    {
        match verify_solution(&catalog, &tools, e, &root.join("learn/solutions")) {
            Verdict::Ok => {
                ok += 1;
                say!("{} {}", st.good("ok     "), e.id);
            }
            Verdict::Skipped(why) => {
                skipped += 1;
                say!("{} {}: {why}", st.warn("skipped"), e.id);
            }
            Verdict::Broken(why) => {
                broken += 1;
                say!("{} {}: {why}", st.bad("BROKEN "), e.id);
            }
        }
    }
    say!("\n{ok} ok, {skipped} skipped, {broken} broken");
    if ok + skipped + broken == 0 {
        return Err("no exercises were found".into());
    }
    Ok(broken == 0 && (skipped == 0 || allow_missing))
}
