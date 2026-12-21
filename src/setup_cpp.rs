// SPDX-License-Identifier: Apache-2.0
//! `lowlvl-cli setup-cpp`: check the C/C++ toolchain (compilers, CMake,
//! Ninja, Make, debuggers, clangd, clang-format) and install what is
//! missing, asking `[Y]/[N]` before every command or download.

use clap::Parser;
use lowlvl_core::paths::AppPaths;
use lowlvl_engine::cpp;
use lowlvl_engine::doctor::Os;
use lowlvl_engine::toolchain::{DetectOptions, detect};
use std::io::{BufRead, Write};
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "lowlvl-cli setup-cpp",
    about = "Check and install the C/C++ toolchain"
)]
struct SetupCli {
    /// Only print the checklist; exit 1 when something is missing
    #[arg(long)]
    check: bool,
    /// Offer the portable CMake + Ninja download first (no admin rights)
    #[arg(long)]
    portable: bool,
}

pub fn wanted(args: &[std::ffi::OsString]) -> bool {
    args.get(1).is_some_and(|a| a == "setup-cpp")
}

fn ask(question: &str, input: &mut impl BufRead) -> bool {
    print!("{question} [Y] Yes / [N] No: ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    input.read_line(&mut answer).is_ok() && matches!(answer.trim(), "y" | "Y" | "yes" | "Yes")
}

/// The checklist as text (one tool per line).
pub fn checklist(status: &[cpp::Status]) -> String {
    let mut out = String::new();
    let mut group = "";
    for s in status {
        if s.tool.group != group {
            group = s.tool.group;
            out.push_str(&format!("\n{group}\n"));
        }
        let (mark, detail) = match (&s.path, &s.version) {
            (Some(p), Some(v)) => ("✔", format!("{v} · {}", p.display())),
            (Some(p), None) => ("✔", p.display().to_string()),
            _ => ("✕", "not found".to_string()),
        };
        out.push_str(&format!(
            "  {mark} {:<13} {:<42} {detail}\n",
            s.tool.id, s.tool.purpose
        ));
    }
    out
}

pub fn run(args: Vec<std::ffi::OsString>) -> ExitCode {
    let c = SetupCli::parse_from(args);
    let paths = AppPaths::detect();
    lowlvl_engine::portable::init(paths.as_ref());
    let home = lowlvl_tui::packages::root_for(paths.as_ref());
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("lowlvl-cli setup-cpp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let probe = || {
        rt.block_on(detect(&DetectOptions {
            probe_versions: true,
            extra_dirs: cpp::portable_bins(&home),
            ..Default::default()
        }))
    };
    let tc = probe();
    let os = Os::detect();
    println!("C/C++ toolchain on {}:", os.label());
    print!("{}", checklist(&cpp::status(&tc)));
    let missing = cpp::missing(&tc, os);
    if missing.is_empty() {
        println!("\n✔ Everything for C/C++ projects is installed.");
        return ExitCode::SUCCESS;
    }
    println!("\nMissing: {}", missing.join(", "));
    if c.check {
        return ExitCode::FAILURE;
    }
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let portable = cpp::portable_tools(std::env::consts::OS, std::env::consts::ARCH);
    let offer_portable = |input: &mut std::io::StdinLock<'_>| {
        if portable.is_empty() {
            return true;
        }
        println!(
            "\nPortable build tools (verified downloads, no admin rights) into {}:",
            cpp::toolchains_dir(&home).display()
        );
        for t in &portable {
            println!(
                "  {} {} · {:.1} MB · {}\n    {}",
                t.id,
                t.version,
                t.size as f64 / 1e6,
                t.provides,
                t.url()
            );
        }
        if !ask("Download them?", input) {
            return true;
        }
        for t in &portable {
            print!("Downloading {} {}… ", t.id, t.version);
            let _ = std::io::stdout().flush();
            match rt.block_on(cpp::install_portable(t, &home, |_, _| {})) {
                Ok(dir) => println!("✔ {}", dir.display()),
                Err(e) => {
                    println!("✖ {e}");
                    return false;
                }
            }
        }
        true
    };
    let mut ok = true;
    if c.portable {
        ok &= offer_portable(&mut input);
    }
    let path = std::env::var_os("PATH");
    let dirs = cpp::portable_bins(&home);
    for plan in cpp::install_plans(os, &missing) {
        println!("\n{}:\n  {}", plan.tool, plan.display_command());
        if plan.steps.iter().any(|s| s.program == "sudo") {
            println!(
                "  (uses `sudo -n`: it never asks for a password; if sudo needs one, run the command yourself)"
            );
        }
        if !ask("Run it?", &mut input) {
            println!("Skipped.");
            continue;
        }
        for step in &plan.steps {
            let (program, args) = match step.resolve(path.as_deref(), &dirs) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("✖ {e}");
                    ok = false;
                    break;
                }
            };
            // Argument array, no shell; output goes straight to this terminal.
            match std::process::Command::new(&program).args(&args).status() {
                Ok(s) if s.success() => {}
                Ok(s) => {
                    eprintln!("✖ {} exited with {s}", program.display());
                    ok = false;
                    break;
                }
                Err(e) => {
                    eprintln!("✖ {}: {e}", program.display());
                    ok = false;
                    break;
                }
            }
        }
    }
    if !c.portable
        && cpp::missing(&probe(), os)
            .iter()
            .any(|m| matches!(*m, "cmake" | "ninja"))
    {
        ok &= offer_portable(&mut input);
    }
    let after = probe();
    let still = cpp::missing(&after, os);
    if still.is_empty() {
        println!("\n✔ The C/C++ toolchain is complete.");
    } else {
        println!(
            "\nStill missing: {} (lowlvl-cli --doctor shows more)",
            still.join(", ")
        );
    }
    if ok && still.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_groups_tools() {
        let status: Vec<cpp::Status> = cpp::DEVTOOLS
            .iter()
            .map(|t| cpp::Status {
                tool: *t,
                path: (t.id == "cmake").then(|| "/usr/bin/cmake".into()),
                version: (t.id == "cmake").then(|| "4.5.2".into()),
            })
            .collect();
        let text = checklist(&status);
        assert!(text.contains("\nCompiler\n") && text.contains("\nDebugger\n"));
        assert!(text.contains("✔ cmake") && text.contains("4.5.2 · /usr/bin/cmake"));
        assert!(text.contains("✕ gdb"));
        assert!(wanted(&["lowlvl-cli".into(), "setup-cpp".into()]));
        assert!(!wanted(&["lowlvl-cli".into(), "setup".into()]));
        let mut yes = std::io::Cursor::new(b"y\n".to_vec());
        assert!(ask("q", &mut yes));
        let mut no = std::io::Cursor::new(b"\n".to_vec());
        assert!(!ask("q", &mut no));
    }
}
