// SPDX-License-Identifier: Apache-2.0
//! Finding compilers and simulators: on `PATH`, and inside the board packages
//! that the Arduino IDE, arduino-cli and lowlvl-cli download.

use lowlvl_core::paths::AppPaths;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct Toolbox {
    path: Vec<PathBuf>,
    /// Arduino data folders (each has `packages/`).
    arduino: Vec<PathBuf>,
    pub cache: PathBuf,
    cc: OnceLock<Option<PathBuf>>,
    cxx: OnceLock<Option<PathBuf>>,
}

/// The Arduino AVR core: `Arduino.h`, `wiring*.c` and the bundled libraries.
#[derive(Debug, Clone, PartialEq)]
pub struct ArduinoCore {
    pub root: PathBuf,
    pub version: String,
}

fn exe(dir: &Path, name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    Some(dir.join(file)).filter(|p| p.is_file())
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    // newest version last: compare the numbers in the name, not the text
    v.sort_by_key(|p| version_key(p));
    v
}

fn version_key(p: &Path) -> Vec<u64> {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    name.split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}

impl Toolbox {
    pub fn detect() -> Self {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let paths = AppPaths::detect();
        let home = var("HOME").or_else(|| var("USERPROFILE"));
        let mut arduino: Vec<PathBuf> = [
            var("ARDUINO_DIRECTORIES_DATA"),
            paths.as_ref().and_then(AppPaths::portable_arduino_data),
            home.as_ref()
                .map(|h| h.join("Developer/lowlvl-cli/arduino-data")),
            var("LOCALAPPDATA").map(|d| d.join("Arduino15")),
            home.as_ref().map(|h| h.join("Library/Arduino15")),
            home.as_ref().map(|h| h.join(".arduino15")),
        ]
        .into_iter()
        .flatten()
        .filter(|p| p.join("packages").is_dir())
        .collect();
        arduino.dedup();
        let mut path: Vec<PathBuf> = var("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        path.extend(paths.as_ref().and_then(AppPaths::portable_bin));
        path.extend(home.map(|h| h.join("Developer/lowlvl-cli/bin")));
        Self {
            path,
            arduino,
            cache: paths
                .map(|p| p.cache_dir)
                .unwrap_or_else(std::env::temp_dir)
                .join("learn"),
            ..Self::default()
        }
    }

    pub fn which(&self, name: &str) -> Option<PathBuf> {
        self.path.iter().find_map(|d| exe(d, name))
    }

    /// `packages/<vendor>/tools/<tool>/<version>/bin/<name>`, newest first.
    fn packaged(&self, name: &str) -> Option<PathBuf> {
        for data in &self.arduino {
            for vendor in subdirs(&data.join("packages")) {
                for tool in subdirs(&vendor.join("tools")) {
                    let found = subdirs(&tool)
                        .iter()
                        .rev()
                        .find_map(|v| exe(&v.join("bin"), name));
                    if found.is_some() {
                        return found;
                    }
                }
            }
        }
        None
    }

    fn compiler(&self, var: &str, names: &[&str]) -> Option<PathBuf> {
        if let Some(p) = chosen(var) {
            return Some(p);
        }
        names
            .iter()
            .find_map(|n| self.which(n))
            .or_else(|| names.iter().find_map(|n| self.packaged(n)))
    }

    /// The first compiler for this computer that works, or else the first.
    fn host(&self, var: &str, names: &[&str], file: &str, source: &str) -> Option<PathBuf> {
        chosen(var).or_else(|| {
            let found: Vec<_> = names.iter().filter_map(|n| self.which(n)).collect();
            // On Windows, clang borrows the headers of Visual Studio. They may
            // be missing, or refuse this version of clang.
            pick(found, |p| !cfg!(windows) || compiles(p, file, source))
        })
    }

    pub fn host_cc(&self) -> Option<PathBuf> {
        let names = ["clang", "gcc", "cc"];
        let find = || self.host("LOWLVL_CC", &names, "try.c", "#include <stdio.h>\n");
        self.cc.get_or_init(find).clone()
    }

    pub fn host_cxx(&self) -> Option<PathBuf> {
        let names = ["clang++", "g++", "c++"];
        let source = "#include <cstdio>\n#include <type_traits>\n";
        let find = || self.host("LOWLVL_CXX", &names, "try.cpp", source);
        self.cxx.get_or_init(find).clone()
    }

    pub fn avr_gcc(&self) -> Option<PathBuf> {
        self.compiler("LOWLVL_AVR_GCC", &["avr-gcc"])
    }

    pub fn riscv_gcc(&self) -> Option<PathBuf> {
        self.compiler(
            "LOWLVL_RISCV_GCC",
            &[
                "riscv32-unknown-elf-gcc",
                "riscv64-unknown-elf-gcc",
                "riscv64-elf-gcc",
                "riscv-none-elf-gcc",
                "riscv32-esp-elf-gcc",
            ],
        )
    }

    pub fn arduino_core(&self) -> Option<ArduinoCore> {
        let has_core = |p: &PathBuf| p.join("cores/arduino/Arduino.h").is_file();
        let named = |root: PathBuf| ArduinoCore {
            version: root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            root,
        };
        self.arduino
            .iter()
            .find_map(|d| {
                subdirs(&d.join("packages/arduino/hardware/avr"))
                    .into_iter()
                    .rfind(has_core)
            })
            .or_else(|| {
                // Debian and Ubuntu: the arduino-core-avr package
                Some(PathBuf::from("/usr/share/arduino/hardware/arduino/avr")).filter(has_core)
            })
            .map(named)
    }
}

/// The compiler named by an environment variable.
fn chosen(var: &str) -> Option<PathBuf> {
    let path = std::env::var_os(var).map(PathBuf::from)?;
    path.is_file().then_some(path)
}

fn pick(found: Vec<PathBuf>, works: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let good = found.iter().position(|p| works(p)).unwrap_or(0);
    found.into_iter().nth(good)
}

fn compiles(compiler: &Path, file: &str, source: &str) -> bool {
    let Ok(dir) = tempfile::tempdir() else {
        return false;
    };
    let path = dir.path().join(file);
    if std::fs::write(&path, source).is_err() {
        return false;
    }
    let mut cmd = Command::new(compiler);
    cmd.arg("-fsyntax-only").arg(&path);
    crate::proc::run(&mut cmd, Duration::from_secs(20)).is_ok_and(|o| o.ok())
}

/// `avr-gcc` → its sibling `avr-ar` or `avr-g++`.
pub fn sibling(gcc: &Path, tool: &str) -> PathBuf {
    let name = gcc.file_name().unwrap_or_default().to_string_lossy();
    match name.rfind("gcc") {
        Some(i) => gcc.with_file_name(format!("{}{tool}{}", &name[..i], &name[i + 3..])),
        None => gcc.with_file_name(tool),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siblings_and_versions() {
        assert_eq!(
            sibling(Path::new("/x/avr-gcc"), "g++"),
            Path::new("/x/avr-g++")
        );
        assert_eq!(
            sibling(Path::new("/x/avr-gcc.exe"), "ar"),
            Path::new("/x/avr-ar.exe")
        );
        assert!(version_key(Path::new("1.8.10")) > version_key(Path::new("1.8.8")));
    }

    #[test]
    fn a_compiler_that_works_comes_first() {
        let found = || vec![PathBuf::from("clang++"), PathBuf::from("g++")];
        let only = |name: &'static str| move |p: &Path| p == Path::new(name);
        assert_eq!(pick(found(), only("g++")), Some("g++".into()));
        assert_eq!(pick(found(), only("clang++")), Some("clang++".into()));
        // none works: its error message is more useful than "not found"
        assert_eq!(pick(found(), |_| false), Some("clang++".into()));
        assert_eq!(pick(Vec::new(), |_| true), None);
        if let Some(cc) = Toolbox::detect().host_cc() {
            assert!(compiles(&cc, "try.c", "int main(void) { return 0; }\n"));
            assert!(!compiles(&cc, "try.c", "#error no\n"));
        }
    }

    #[test]
    fn finds_the_newest_packaged_compiler_and_core() {
        let dir = tempfile::tempdir().unwrap();
        let arduino = dir.path().join("packages/arduino");
        let file = if cfg!(windows) {
            "avr-gcc.exe"
        } else {
            "avr-gcc"
        };
        for v in ["7.3.0-a", "12.1.0-a"] {
            let bin = arduino.join("tools/avr-gcc").join(v).join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join(file), "").unwrap();
        }
        for v in ["1.8.8", "1.8.10"] {
            let core = arduino.join("hardware/avr").join(v).join("cores/arduino");
            std::fs::create_dir_all(&core).unwrap();
            std::fs::write(core.join("Arduino.h"), "").unwrap();
        }
        let t = Toolbox {
            arduino: vec![dir.path().to_path_buf()],
            ..Default::default()
        };
        let gcc = t.packaged("avr-gcc").unwrap();
        assert!(gcc.to_string_lossy().contains("12.1.0"), "{gcc:?}");
        assert_eq!(t.arduino_core().unwrap().version, "1.8.10");
        assert_eq!(t.packaged("nope"), None);
    }
}
