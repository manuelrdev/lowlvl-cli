// SPDX-License-Identifier: Apache-2.0
//! Embeds learn/exercises, learn/support and the roadmap lessons, so the
//! `lowlvl` program works without a checkout. Reference solutions are left out.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        let hidden = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if p.is_dir() {
            walk(&p, out);
        } else if !hidden {
            out.push(p);
        }
    }
}

fn main() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let root = here.join("../..").canonicalize().expect("workspace root");
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for (dir, prefix) in [
        ("learn/exercises", "exercises"),
        ("learn/support", "support"),
        ("docs/wiki/roadmap", "lessons"),
    ] {
        let base = root.join(dir);
        let mut files = Vec::new();
        walk(&base, &mut files);
        for f in files {
            let rel = f.strip_prefix(&base).expect("inside base");
            let rel = rel.to_string_lossy().replace('\\', "/");
            let _ = writeln!(
                code,
                "    ({:?}, include_bytes!({:?})),",
                format!("{prefix}/{rel}"),
                f.display().to_string()
            );
        }
    }
    code.push_str("];\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));
    std::fs::write(out.join("content.rs"), code).expect("write content.rs");
}
