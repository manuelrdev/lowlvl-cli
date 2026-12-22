// SPDX-License-Identifier: Apache-2.0
//! Projects: detection (sketch, `lowlvl.toml`, `platformio.ini`, plain
//! files), creation from templates, source listing and `.zip` archiving.

use lowlvl_core::manifest::{Env, EnvKind, MANIFEST_FILE, Manifest};
use std::io::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectKind {
    /// Arduino sketch folder (`name/name.ino`) without a manifest.
    Sketch,
    /// Folder with `lowlvl.toml`.
    Manifest,
    /// Folder with `platformio.ini` but no `lowlvl.toml` yet.
    PlatformIo,
    /// Loose C/C++ files.
    Plain,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub kind: ProjectKind,
    pub name: String,
    pub manifest: Option<Manifest>,
    pub main_file: Option<PathBuf>,
}

const SKIP_DIRS: &[&str] = &[
    ".lowlvl",
    ".git",
    ".pio",
    "build",
    "node_modules",
    ".vscode",
    "target",
];
const SOURCE_EXTS: &[&str] = &["c", "cc", "cpp", "cxx", "ino"];

fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

impl Project {
    /// Work out what `path` (file or folder) belongs to. Returns the project
    /// and the file that should open first.
    pub fn detect(path: &Path) -> Result<(Project, Option<PathBuf>), String> {
        let path = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (dir, file) = if path.is_dir() {
            (path.clone(), None)
        } else {
            (
                path.parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| path.clone()),
                Some(path.clone()),
            )
        };
        // Walk up at most 3 levels looking for a manifest (src/main.cpp case).
        let mut root = None;
        for anc in dir.ancestors().take(4) {
            if anc.join(MANIFEST_FILE).is_file() || anc.join("platformio.ini").is_file() {
                root = Some(anc.to_path_buf());
                break;
            }
        }
        let root = root.unwrap_or_else(|| dir.clone());
        let name = root
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into());
        let manifest = Manifest::load(&root)?;
        let sketch_ino = root.join(format!("{name}.ino"));
        let kind = if manifest.is_some() {
            ProjectKind::Manifest
        } else if root.join("platformio.ini").is_file() {
            ProjectKind::PlatformIo
        } else if sketch_ino.is_file() || file.as_ref().is_some_and(|f| ext_of(f) == "ino") {
            ProjectKind::Sketch
        } else {
            ProjectKind::Plain
        };
        let main_file = if sketch_ino.is_file() {
            Some(sketch_ino)
        } else {
            [
                "src/main.cpp",
                "src/main.c",
                "main.cpp",
                "main.c",
                "src/main.ino",
            ]
            .iter()
            .map(|r| root.join(r))
            .find(|p| p.is_file())
            .or_else(|| list_sources(&root).into_iter().next())
        };
        let open = file.or_else(|| main_file.clone());
        Ok((
            Project {
                root,
                kind,
                name,
                manifest,
                main_file,
            },
            open,
        ))
    }

    /// Environment to use: named, else the manifest default, else a
    /// synthesized one (`host` for plain C/C++, `arduino` for sketches).
    pub fn env(&self, name: Option<&str>) -> Option<(String, Env)> {
        if let Some(m) = &self.manifest {
            if let Some(n) = name
                && let Some(e) = m.env.get(n)
            {
                return Some((n.to_string(), e.clone()));
            }
            return m.default_env().map(|(n, e)| (n.to_string(), e.clone()));
        }
        match self.kind {
            ProjectKind::Sketch => Some((
                "default".into(),
                Env {
                    kind: EnvKind::Arduino,
                    ..Default::default()
                },
            )),
            ProjectKind::Plain => Some((
                "native".into(),
                Env {
                    kind: EnvKind::Host,
                    compiler: Some("auto".into()),
                    ..Default::default()
                },
            )),
            _ => None,
        }
    }

    pub fn build_dir(&self, env: &str) -> PathBuf {
        self.root
            .join(".lowlvl")
            .join("build")
            .join(sanitize_name(env))
    }

    /// Sources for a host build: the env's globs, or every C/C++ file.
    pub fn host_sources(&self, env: &Env) -> Vec<PathBuf> {
        let all = list_sources(&self.root);
        let all: Vec<PathBuf> = all
            .into_iter()
            .filter(|p| ext_of(p) != "ino" || self.kind == ProjectKind::Plain)
            .collect();
        if env.sources.is_empty() {
            return all
                .into_iter()
                .filter(|p| !is_under(p, &self.root.join("test")))
                .collect();
        }
        all.into_iter()
            .filter(|p| {
                let rel = p
                    .strip_prefix(&self.root)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/");
                env.sources.iter().any(|g| glob_match(g, &rel))
            })
            .collect()
    }

    /// Host unit tests: `test/**/test_*.c|cpp`.
    pub fn host_tests(&self) -> Vec<PathBuf> {
        list_sources(&self.root.join("test"))
            .into_iter()
            .filter(|p| {
                p.file_name()
                    .and_then(|f| f.to_str())
                    .is_some_and(|f| f.starts_with("test"))
            })
            .collect()
    }

    pub fn include_dirs(&self) -> Vec<PathBuf> {
        ["include", "src", "lib"]
            .iter()
            .map(|d| self.root.join(d))
            .filter(|p| p.is_dir())
            .collect()
    }

    /// Save (or create) `lowlvl.toml` with `fqbn` set on `env_name`.
    pub fn set_board(&mut self, env_name: &str, fqbn: &str) -> Result<PathBuf, String> {
        let mut m = self.manifest.clone().unwrap_or_default();
        if m.project.name.is_empty() {
            m.project.name = self.name.clone();
        }
        let e = m.env.entry(env_name.to_string()).or_default();
        e.kind = EnvKind::Arduino;
        e.fqbn = Some(fqbn.to_string());
        if m.project.default_env.is_none() {
            m.project.default_env = Some(env_name.to_string());
        }
        m.validate()?;
        let text = m.to_toml()?;
        let path = self.root.join(MANIFEST_FILE);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        self.manifest = Some(m);
        if self.kind == ProjectKind::Sketch {
            self.kind = ProjectKind::Manifest;
        }
        Ok(path)
    }
}

fn is_under(p: &Path, dir: &Path) -> bool {
    p.starts_with(dir)
}

/// Letters, digits, `-` and `_`; anything else becomes `_`.
pub fn sanitize_name(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// All C/C++/sketch sources below `root` (bounded depth and count).
pub fn list_sources(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let name = p
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            if p.is_dir() {
                if depth < 8 && !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    stack.push((p, depth + 1));
                }
            } else if SOURCE_EXTS.contains(&ext_of(&p).as_str()) {
                out.push(p);
                if out.len() >= 5000 {
                    return out;
                }
            }
        }
    }
    out.sort();
    out
}

/// Minimal glob: `*` (no `/`), `**` (any depth), `?`.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    fn m(p: &[u8], s: &[u8]) -> bool {
        match (p.first(), s.first()) {
            (None, None) => true,
            (None, Some(_)) => false,
            (Some(b'*'), _) if p.get(1) == Some(&b'*') => {
                let rest = if p.get(2) == Some(&b'/') {
                    &p[3..]
                } else {
                    &p[2..]
                };
                if rest.is_empty() {
                    return true;
                }
                (0..=s.len()).any(|i| (i == 0 || s[i - 1] == b'/') && m(rest, &s[i..]))
                    || m(rest, s)
            }
            (Some(b'*'), _) => (0..=s.len())
                .take_while(|&i| i == 0 || s[i - 1] != b'/')
                .any(|i| m(&p[1..], &s[i..])),
            (Some(b'?'), Some(c)) if *c != b'/' => m(&p[1..], &s[1..]),
            (Some(a), Some(b)) if a == b => m(&p[1..], &s[1..]),
            _ => false,
        }
    }
    m(pattern.as_bytes(), path.as_bytes())
}

/// Default sketchbook: `<root>/sketches` for a portable (Developer folder)
/// install, else `~/Documents/Arduino` (Windows/macOS) or `~/Arduino`.
pub fn sketchbook_dir() -> PathBuf {
    if let Some(p) = crate::portable::get() {
        return p.sketches.clone();
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "linux") {
        home.join("Arduino")
    } else {
        home.join("Documents").join("Arduino")
    }
}

/// Arduino's sketch-name rule: start alphanumeric, then `[A-Za-z0-9_.-]`, max 63.
pub fn valid_sketch_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.len() <= 63
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

const SKETCH_TEMPLATE: &str = "void setup() {\n  // put your setup code here, to run once:\n  Serial.begin(115200);\n  pinMode(LED_BUILTIN, OUTPUT);\n}\n\nvoid loop() {\n  // put your main code here, to run repeatedly:\n  digitalWrite(LED_BUILTIN, HIGH);\n  delay(500);\n  digitalWrite(LED_BUILTIN, LOW);\n  delay(500);\n}\n";

const CPP_TEMPLATE: &str = "#include <iostream>\n\nint main() {\n    std::cout << \"Hello from lowlvl-cli!\" << std::endl;\n    return 0;\n}\n";

pub fn create_sketch(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_sketch_name(name) {
        return Err(format!(
            "'{name}' is not a valid sketch name (letters, digits, _ - . ; must start with a letter or digit)"
        ));
    }
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let ino = dir.join(format!("{name}.ino"));
    write_new(&ino, SKETCH_TEMPLATE)?;
    Ok(ino)
}

pub fn create_cpp_project(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_sketch_name(name) {
        return Err(format!("'{name}' is not a valid project name"));
    }
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    for d in ["src", "include", "test"] {
        std::fs::create_dir_all(dir.join(d)).map_err(|e| e.to_string())?;
    }
    write_new(
        &dir.join(MANIFEST_FILE),
        &format!(
            "[project]\nname = \"{name}\"\ndefault_env = \"native\"\n\n[env.native]\nkind = \"host\"\ncompiler = \"auto\"\nstd = \"c++17\"\nsources = [\"src/**/*.cpp\", \"src/**/*.c\"]\n"
        ),
    )?;
    write_new(&dir.join(".gitignore"), ".lowlvl/\n")?;
    let main = dir.join("src").join("main.cpp");
    write_new(&main, CPP_TEMPLATE)?;
    write_new(
        &dir.join("test").join("test_basic.cpp"),
        "#include <cassert>\n\nint main() {\n    assert(1 + 1 == 2);\n    return 0;\n}\n",
    )?;
    Ok(main)
}

/// Create one file with a template chosen by extension. Never overwrites.
pub fn create_file(path: &Path) -> Result<(), String> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let guard: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let text = match ext_of(path).as_str() {
        "h" | "hpp" | "hh" => format!("#pragma once\n\n// {stem}.h — declarations\n\n// #define {guard}_VERSION 1\n"),
        "c" => "#include <stdio.h>\n\nint main(void) {\n    printf(\"Hello from lowlvl-cli!\\n\");\n    return 0;\n}\n".to_string(),
        "cpp" | "cc" | "cxx" => CPP_TEMPLATE.to_string(),
        "ino" => SKETCH_TEMPLATE.to_string(),
        _ => String::new(),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_new(path, &text)
}

fn write_new(path: &Path, text: &str) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

/// Year, month and day (UTC) of a Unix time, without a date library.
fn civil(secs: u64) -> (i64, i64, i64) {
    // civil_from_days (Howard Hinnant)
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `YYMMDD` for today (UTC).
fn yymmdd() -> String {
    let (y, m, d) = civil(crate::updater::now_secs());
    format!("{:02}{m:02}{d:02}", y % 100)
}

/// `YYYYMMDD-HHMMSS` (UTC) of a Unix time: safe in a file name on every system.
pub fn utc_stamp(secs: u64) -> String {
    let (y, m, d) = civil(secs);
    let t = secs % 86_400;
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        t / 3600,
        t / 60 % 60,
        t % 60
    )
}

/// Zip the project next to itself as `name-YYMMDDa.zip` (skipping build output).
pub fn archive(project: &Project) -> Result<PathBuf, String> {
    let parent = project
        .root
        .parent()
        .ok_or("project has no parent folder")?;
    let base = format!("{}-{}", project.name, yymmdd());
    let out = ('a'..='z')
        .map(|c| parent.join(format!("{base}{c}.zip")))
        .find(|p| !p.exists())
        .ok_or("too many archives for today")?;
    let file = std::fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut stack = vec![project.root.clone()];
    let mut count = 0usize;
    while let Some(dir) = stack.pop() {
        let rd = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
        for entry in rd.filter_map(Result::ok) {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let ft = entry.file_type().map_err(|e| e.to_string())?;
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push(p);
                }
                continue;
            }
            let rel = p
                .strip_prefix(parent)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let data = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            zip.start_file(rel, opts).map_err(|e| e.to_string())?;
            zip.write_all(&data).map_err(|e| e.to_string())?;
            count += 1;
            if count > 20_000 {
                return Err("project has too many files to archive".into());
            }
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_stamps() {
        assert_eq!(utc_stamp(0), "19700101-000000");
        assert_eq!(utc_stamp(951_782_399), "20000228-235959");
        assert_eq!(utc_stamp(951_782_400), "20000229-000000");
        assert_eq!(utc_stamp(1_798_761_599), "20261231-235959");
        assert_eq!(utc_stamp(1_798_761_600), "20270101-000000");
    }

    #[test]
    fn globbing() {
        assert!(glob_match("src/**/*.cpp", "src/main.cpp"));
        assert!(glob_match("src/**/*.cpp", "src/a/b/x.cpp"));
        assert!(!glob_match("src/**/*.cpp", "lib/x.cpp"));
        assert!(glob_match("*.c", "a.c"));
        assert!(!glob_match("*.c", "d/a.c"));
        assert!(glob_match("src/?.c", "src/a.c"));
        assert!(glob_match("**", "anything/at/all"));
    }

    #[test]
    fn names() {
        assert!(valid_sketch_name("Blink_2"));
        assert!(!valid_sketch_name("_x"));
        assert!(!valid_sketch_name("a b"));
        assert!(!valid_sketch_name("../evil"));
        assert!(!valid_sketch_name(""));
    }

    #[test]
    fn create_detect_and_archive() {
        let dir = tempfile::tempdir().unwrap();
        let ino = create_sketch(dir.path(), "Blink").unwrap();
        assert!(create_sketch(dir.path(), "Blink").is_err());
        let (p, open) = Project::detect(&ino).unwrap();
        assert_eq!(p.kind, ProjectKind::Sketch);
        assert_eq!(p.name, "Blink");
        assert_eq!(open.unwrap().file_name().unwrap(), "Blink.ino");
        assert_eq!(p.env(None).unwrap().1.kind, EnvKind::Arduino);

        let main = create_cpp_project(dir.path(), "tool").unwrap();
        let (p, _) = Project::detect(&main).unwrap();
        assert_eq!(p.kind, ProjectKind::Manifest);
        let (name, env) = p.env(None).unwrap();
        assert_eq!(name, "native");
        let srcs = p.host_sources(&env);
        assert_eq!(srcs.len(), 1);
        assert!(srcs[0].ends_with("src/main.cpp"));
        assert_eq!(p.host_tests().len(), 1);
        std::fs::create_dir_all(p.root.join(".lowlvl/build")).unwrap();
        std::fs::write(p.root.join(".lowlvl/build/junk.o"), "x").unwrap();
        let zip = archive(&p).unwrap();
        let names: Vec<String> = {
            let f = std::fs::File::open(&zip).unwrap();
            let mut z = zip::ZipArchive::new(f).unwrap();
            (0..z.len())
                .map(|i| z.by_index(i).unwrap().name().unwrap().to_string())
                .collect()
        };
        assert!(names.iter().any(|n| n == "tool/src/main.cpp"));
        assert!(!names.iter().any(|n| n.contains(".lowlvl")));
    }

    #[test]
    fn set_board_writes_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let ino = create_sketch(dir.path(), "S").unwrap();
        let (mut p, _) = Project::detect(&ino).unwrap();
        p.set_board("uno", "arduino:avr:uno").unwrap();
        let (p2, _) = Project::detect(&ino).unwrap();
        assert_eq!(p2.kind, ProjectKind::Manifest);
        assert_eq!(
            p2.env(None).unwrap().1.fqbn.as_deref(),
            Some("arduino:avr:uno")
        );
    }

    #[test]
    fn plain_file_and_templates() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("hello.c");
        create_file(&f).unwrap();
        assert!(create_file(&f).is_err(), "never overwrites");
        let (p, open) = Project::detect(&f).unwrap();
        assert_eq!(p.kind, ProjectKind::Plain);
        assert_eq!(open.unwrap(), std::fs::canonicalize(&f).unwrap());
        assert_eq!(yymmdd().len(), 6);
    }
}
