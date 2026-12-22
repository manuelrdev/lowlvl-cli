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
            excerpt(&ctx.shorten(&out.stderr), 12)
        };
        checks.push(Check::new("runs to the end without errors", false, why));
    }
    Ok(checks)
}
