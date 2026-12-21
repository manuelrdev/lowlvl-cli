// SPDX-License-Identifier: Apache-2.0
//! `lowlvl-cli clean`: measure the Arduino folders and remove what My Boards
//! do not need, after a `[y/N]` confirmation (or only report with `--dry-run`).

use clap::Parser;
use lowlvl_core::my_boards::MyBoards;
use lowlvl_core::paths::AppPaths;
use lowlvl_engine::storage::{self, Category, Keep, Report, Root, human};
use std::io::Write as _;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "lowlvl-cli clean",
    about = "Show what fills the Arduino folders and reclaim space. Archives, older versions and caches are selected by default; nothing is deleted before you confirm."
)]
pub struct CleanCli {
    /// Only report; delete nothing
    #[arg(long)]
    pub dry_run: bool,
    /// Do not ask before deleting
    #[arg(long, short = 'y')]
    pub yes: bool,
    /// Also remove platforms none of My Boards use
    #[arg(long)]
    pub unused_platforms: bool,
    /// Also remove ESP32 chip SDKs and compilers none of My Boards use
    #[arg(long)]
    pub unused_chips: bool,
    /// Every category above
    #[arg(long)]
    pub all: bool,
    /// Clean only these categories (staging, old-versions, unused-platforms, unused-chips, caches)
    #[arg(long, value_delimiter = ',', value_name = "LIST")]
    pub only: Vec<String>,
    /// Also clean the Arduino IDE's own folder beyond its installer archives
    #[arg(long)]
    pub arduino_ide: bool,
    /// List every item, not only the 12 biggest
    #[arg(long, short = 'v')]
    pub verbose: bool,
}

fn categories(c: &CleanCli) -> Result<Vec<Category>, String> {
    if !c.only.is_empty() {
        return c
            .only
            .iter()
            .map(|s| Category::from_flag(s.trim()).ok_or_else(|| format!("unknown category '{s}'")))
            .collect();
    }
    Ok(Category::ALL
        .into_iter()
        .filter(|cat| {
            cat.default_on()
                || c.all
                || (c.unused_platforms && *cat == Category::UnusedPlatforms)
                || (c.unused_chips && *cat == Category::UnusedChips)
        })
        .collect())
}

fn short(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s,
    }
}

pub fn run(args: Vec<std::ffi::OsString>) -> ExitCode {
    let c = CleanCli::parse_from(args);
    let cats = match categories(&c) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("lowlvl-cli clean: {e}");
            return ExitCode::FAILURE;
        }
    };
    let paths = AppPaths::detect();
    lowlvl_engine::portable::init(paths.as_ref());
    let root = lowlvl_tui::packages::root_for(paths.as_ref());
    let own = root.join("arduino-data");
    let mut roots = vec![Root {
        path: own.clone(),
        label: "lowlvl-cli data".into(),
        shared: false,
    }];
    if let Some(ide) = storage::arduino15()
        && ide.canonicalize().ok() != own.canonicalize().ok()
    {
        roots.push(Root {
            path: ide,
            label: "Arduino IDE data (shared)".into(),
            shared: true,
        });
    }
    let mut caches = vec![root.join("cache/example-runs")];
    caches.extend(storage::build_caches());
    caches.retain(|p| p.is_dir());
    let mine = MyBoards::load_or_seed(
        &root.join("config/my-boards.toml"),
        &root.join("config/known-boards.toml"),
    );
    let keep = Keep {
        platforms: mine.platforms(),
        chips: mine.chips().into_iter().map(String::from).collect(),
    };
    println!("Measuring Arduino folders…");
    let mut report: Report = storage::scan(&roots, &caches, &keep);
    if let Some(t) = std::env::current_dir()
        .ok()
        .and_then(|d| storage::dev_target(&d))
    {
        report.report_only.push(t);
    }
    print_report(&report, &mine, &keep, &cats, c.arduino_ide, c.verbose);
    let selected: Vec<_> = report.selected(&cats, c.arduino_ide).cloned().collect();
    let total: u64 = selected.iter().map(|e| e.bytes).sum();
    if c.dry_run {
        println!(
            "\nDry run: nothing was deleted. Run without --dry-run to reclaim {}.",
            human(total)
        );
        return ExitCode::SUCCESS;
    }
    if total == 0 {
        println!("\nNothing to clean.");
        return ExitCode::SUCCESS;
    }
    if !c.yes {
        print!(
            "\nDelete {} ({} items)? This cannot be undone. [y/N] ",
            human(total),
            selected.len()
        );
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        if std::io::stdin().read_line(&mut answer).is_err()
            || !answer.trim().eq_ignore_ascii_case("y")
        {
            println!("Cancelled; nothing was deleted.");
            return ExitCode::SUCCESS;
        }
    }
    let restores = report.restores(&cats, c.arduino_ide);
    if !restores.is_empty() {
        let _ = storage::record_pruned(&root.join("config/pruned.toml"), &restores);
    }
    let mut freed = 0;
    let mut failed = 0;
    for e in &selected {
        match storage::delete(&report, e) {
            Ok(n) => freed += n,
            Err(err) => {
                failed += 1;
                eprintln!("  could not remove {}: {err}", short(&e.path));
            }
        }
    }
    println!(
        "✔ Freed {}{}",
        human(freed),
        if failed > 0 {
            format!(" ({failed} items skipped)")
        } else {
            String::new()
        }
    );
    if !restores.is_empty() {
        println!(
            "  Pruned chip SDKs come back automatically: plug in a board that needs one and lowlvl-cli offers to reinstall {}.",
            restores.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    if failed > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn print_report(
    r: &Report,
    mine: &MyBoards,
    keep: &Keep,
    cats: &[Category],
    shared: bool,
    verbose: bool,
) {
    println!();
    for (i, root) in r.roots.iter().enumerate() {
        let (total, parts) = &r.usage[i];
        println!(
            "  {:<28} {:<46} {:>9}",
            root.label,
            short(&root.path),
            human(*total)
        );
        for u in parts {
            println!("      {:<70} {:>9}", u.label, human(u.bytes));
        }
    }
    for p in &r.caches {
        println!(
            "  {:<75} {:>9}",
            format!("Cache {}", short(p)),
            human(storage::dir_size(p))
        );
    }
    for u in &r.report_only {
        println!(
            "  {:<28} {:<46} {:>9}",
            u.label,
            short(&u.path),
            human(u.bytes)
        );
    }
    println!();
    if mine.boards.is_empty() {
        println!(
            "  My Boards: none yet. Plug your boards in once (or add them in Boards Manager) so unused platforms and chips can be found."
        );
    } else {
        println!(
            "  My Boards: {}",
            mine.boards
                .iter()
                .map(|b| b.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!(
            "  Keeps platforms {} and ESP32 chips {}",
            keep.platforms
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            if keep.chips.is_empty() {
                "(none)".into()
            } else {
                keep.chips.iter().cloned().collect::<Vec<_>>().join(", ")
            }
        );
    }
    println!();
    println!(
        "  {:<4}{:<52}{:>12}{:>13}",
        "", "Reclaimable", "lowlvl-cli", "Arduino IDE"
    );
    for cat in Category::ALL {
        let mut own = 0;
        let mut ide = 0;
        for e in r.selected(&[cat], true) {
            if e.root.is_some_and(|i| r.roots[i].shared) {
                ide += e.bytes;
            } else {
                own += e.bytes;
            }
        }
        let on = cats.contains(&cat);
        let ide_note = if ide > 0 && !shared && cat != Category::Staging {
            format!("{} *", human(ide))
        } else {
            human(ide)
        };
        println!(
            "  {:<4}{:<52}{:>12}{:>13}   --{}",
            if on { "[x]" } else { "[ ]" },
            cat.label(),
            human(own),
            ide_note,
            cat.flag()
        );
    }
    let selected: Vec<_> = r.selected(cats, shared).collect();
    let total: u64 = selected.iter().map(|e| e.bytes).sum();
    println!(
        "\n  Selected: {}{}",
        human(total),
        if shared {
            ""
        } else {
            "   (* Arduino IDE folder: only its installer archives unless --arduino-ide)"
        }
    );
    let mut biggest = selected.clone();
    biggest.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    let n = if verbose {
        biggest.len()
    } else {
        biggest.len().min(12)
    };
    if n > 0 {
        println!(
            "\n  {} item(s){}:",
            biggest.len(),
            if verbose { "" } else { ", biggest first" }
        );
        for e in &biggest[..n] {
            let root = e.root.map_or("cache", |i| {
                if r.roots[i].shared {
                    "Arduino IDE"
                } else {
                    "lowlvl-cli"
                }
            });
            println!("    {:>9}  {:<12} {}", human(e.bytes), root, e.what);
        }
    }
}

/// The `clean` word, when it is the first argument.
pub fn wanted(args: &[std::ffi::OsString]) -> bool {
    args.get(1).is_some_and(|a| a == "clean")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_default_flags_and_only() {
        let parse =
            |a: &[&str]| CleanCli::parse_from(std::iter::once("clean").chain(a.iter().copied()));
        assert_eq!(
            categories(&parse(&[])).unwrap(),
            [Category::Staging, Category::OldVersions, Category::Caches]
        );
        assert!(
            categories(&parse(&["--unused-chips"]))
                .unwrap()
                .contains(&Category::UnusedChips)
        );
        assert_eq!(categories(&parse(&["--all"])).unwrap().len(), 5);
        assert_eq!(
            categories(&parse(&["--only", "staging,unused-chips"])).unwrap(),
            [Category::Staging, Category::UnusedChips]
        );
        assert!(categories(&parse(&["--only", "everything"])).is_err());
        assert!(parse(&["--dry-run", "-y"]).dry_run);
        assert!(wanted(&["lowlvl-cli".into(), "clean".into()]));
        assert!(!wanted(&["lowlvl-cli".into(), "./clean.ino".into()]));
    }
}
