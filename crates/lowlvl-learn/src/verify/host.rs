// SPDX-License-Identifier: Apache-2.0
//! C and C++ compiled for this computer, with strict warnings and sanitizers,
//! and linked with a small test program (`support/lowlvl_test.h`).

use super::{Check, Context, Error};
use crate::proc;
use serde::Deserialize;
use std::process::Command;
use std::time::Duration;

const BUILD_LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harness {
    /// The student's files to compile.
    sources: Vec<String>,
    /// Test programs in `tests/`.
    tests: Vec<String>,
    #[serde(default)]
    cflags: Vec<String>,
    #[serde(default = "ten")]
    timeout_s: u64,
}

fn ten() -> u64 {
    10
}

pub fn validate(h: &Harness) -> Result<(), String> {
    if h.tests.is_empty() {
        return Err("tests is empty".into());
    }
    match h
        .sources
        .iter()
        .chain(&h.tests)
        .find(|p| !crate::manifest::safe_path(p))
    {
        Some(p) => Err(format!("unsafe path {p:?}")),
        None => Ok(()),
    }
}

/// The first lines of a compiler or sanitizer message.
pub fn excerpt(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut s = all[..all.len().min(lines)].join("\n");
    if all.len() > lines {
        s.push_str(&format!("\n… {} more lines", all.len() - lines));
    }
    s
}

/// AddressSanitizer's report in two lines: what went wrong, and where. The
/// full report is mostly addresses, and the useful line is easy to miss.
fn memory_error(report: &str) -> Option<String> {
    let kind = report
        .split_once("ERROR: AddressSanitizer: ")?
        .1
        .split_whitespace()
        .next()?;
    let what = match kind {
        "heap-buffer-overflow" | "stack-buffer-overflow" | "global-buffer-overflow" => {
            "outside its array or block"
        }
        "stack-buffer-underflow" => "before the start of its array",
        "stack-use-after-return" | "stack-use-after-scope" => {
            "in a local variable that no longer exists"
        }
        "heap-use-after-free" => "in memory that was already freed",
        "SEGV" => "through a pointer that points nowhere valid",
        _ => return None,
    };
    let access = report.lines().map(str::trim).find_map(|l| {
        let (verb, rest) = l
            .strip_prefix("READ of size ")
            .map(|r| ("reads", r))
            .or_else(|| l.strip_prefix("WRITE of size ").map(|r| ("writes", r)))?;
        let n = rest.split_whitespace().next()?;
        let unit = if n == "1" { "byte" } else { "bytes" };
        Some(format!("{verb} {n} {unit}"))
    });
    // the calls, innermost first: "#0 0x1046 in last memory.c:23"; library
    // functions come without a source line
    let place = report.lines().map(str::trim).find_map(|l| {
        let (function, file) = l
            .strip_prefix('#')?
            .split_once(" in ")?
            .1
            .rsplit_once(' ')?;
        let mut parts = file.split(':');
        let (name, line) = (parts.next()?, parts.next()?);
        (matches!(name.rsplit_once('.')?.1, "c" | "h" | "cpp" | "hpp")
            && !name.starts_with('/')
            && line.parse::<u32>().is_ok())
        .then(|| format!("{name}:{line}, in {function}"))
    })?;
    Some(format!(
        "{place}\nthe program {} {what} ({kind})",
        access.unwrap_or_else(|| "accesses memory".into())
    ))
}

/// Compilers for Windows often come without the sanitizer runtime, so there
/// undefined behaviour traps instead.
fn sanitizers() -> &'static [&'static str] {
    if cfg!(windows) {
        &["-fsanitize=undefined", "-fsanitize-undefined-trap-on-error"]
    } else {
        &["-fsanitize=address,undefined", "-fno-sanitize-recover=all"]
    }
}

pub fn run(ctx: &Context, h: &Harness, cpp: bool) -> Result<Vec<Check>, Error> {
    let cc = if cpp {
        ctx.tools.host_cxx()
    } else {
        ctx.tools.host_cc()
    };
    let cc = cc.ok_or_else(|| {
        Error::MissingTool(
            "no C/C++ compiler for this computer; `lowlvl-cli setup-cpp` installs one".into(),
        )
    })?;
    for f in &h.sources {
        ctx.read(f)?;
    }
    let exe = ctx
        .scratch
        .join(if cfg!(windows) { "test.exe" } else { "test" });
    let mut cmd = Command::new(&cc);
    cmd.current_dir(ctx.dir)
        .args([
            "-Wall",
            "-Wextra",
            "-Werror",
            "-g",
            "-O1",
            "-fno-omit-frame-pointer",
        ])
        .args(sanitizers());
    if cpp {
        cmd.args(["-std=c++17", "-fno-exceptions", "-fno-rtti"]);
    } else {
        cmd.arg("-std=c11");
    }
    if cfg!(windows) {
        // Microsoft's headers call standard functions such as strcpy deprecated
        cmd.arg("-D_CRT_SECURE_NO_WARNINGS");
    }
    cmd.args(&h.cflags).arg("-I").arg(".");
    for d in ["tests", "support", "support/mock"] {
        cmd.arg("-I").arg(ctx.scratch.join(d));
    }
    cmd.args(&h.sources);
    cmd.args(h.tests.iter().map(|t| ctx.scratch.join("tests").join(t)));
    cmd.arg("-o").arg(&exe);
    let built = proc::run(&mut cmd, BUILD_LIMIT).map_err(Error::Exercise)?;
    if !built.ok() {
        let text = ctx.shorten(&format!("{}{}", built.stderr, built.stdout));
        return Err(Error::Student(format!(
            "it does not compile:\n{}",
            excerpt(&text, 30)
        )));
    }
    let out = proc::run(
        Command::new(&exe).current_dir(ctx.dir),
        Duration::from_secs(h.timeout_s),
    )
    .map_err(Error::Exercise)?;

    let mut checks = Vec::new();
    let mut announced = None;
    for line in out.stdout.lines() {
        if let Some(name) = line.strip_prefix("@@ok ") {
            checks.push(Check::new(name, true, ""));
        } else if let Some(rest) = line.strip_prefix("@@fail ") {
            let (name, detail) = rest.split_once(" @@ ").unwrap_or((rest, ""));
            checks.push(Check::new(name, false, detail));
        } else if let Some(n) = line.strip_prefix("@@done ") {
            announced = n.trim().parse::<usize>().ok();
        }
    }
    let finished = announced == Some(checks.len()) && !checks.is_empty();
    let failed = checks.iter().any(|c| !c.ok);
    if !finished || (!failed && !out.ok()) {
        let why = if out.timed_out {
            format!("stopped after {} s: is there an endless loop?", h.timeout_s)
        } else if out.stderr.trim().is_empty() {
            "the program ended in the middle of the tests".to_string()
        } else {
            let text = ctx.shorten(&out.stderr);
            memory_error(&text).unwrap_or_else(|| excerpt(&text, 12))
        };
        checks.push(Check::new("runs to the end without errors", false, why));
    }
    Ok(checks)
}

#[cfg(test)]
mod tests {
    use super::memory_error;

    #[test]
    fn memory_errors_name_the_line_first() {
        let macos = "==1==ERROR: AddressSanitizer: heap-buffer-overflow on address 0x6 at pc 0x1\n\
            READ of size 4 at 0x6 thread T0\n    #0 0x1046 in last memory.c:23\n    #1 0x1 in main test_memory.c:33";
        assert_eq!(
            memory_error(macos).unwrap(),
            "memory.c:23, in last\nthe program reads 4 bytes outside its array or block (heap-buffer-overflow)"
        );
        // a library function is skipped, and Linux adds a column
        let linux = "==1==ERROR: AddressSanitizer: stack-buffer-overflow on address 0x6\n\
            WRITE of size 1 at 0x6 thread T0\n    #0 0x1 in strcpy (/lib/libasan.so.8+0x5)\n    #1 0x2 in copy_name memory.c:8:5";
        assert!(
            memory_error(linux)
                .unwrap()
                .starts_with("memory.c:8, in copy_name\nthe program writes 1 byte ")
        );
        assert!(memory_error("bugs.c:3:5: runtime error: signed overflow").is_none());
    }
}
