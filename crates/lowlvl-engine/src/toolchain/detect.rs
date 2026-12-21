// SPDX-License-Identifier: Apache-2.0
//! Locate external tools: PATH (absolute entries only), well-known install
//! locations, and the arduino-cli data directory for embedded GCCs.

use crate::proc::ToolCommand;
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tools we look for, with the binary names to try and how to ask for a version.
#[derive(Debug, Clone, Copy)]
pub struct ToolSpec {
    pub id: &'static str,
    pub bins: &'static [&'static str],
    pub version_args: &'static [&'static str],
    pub purpose: &'static str,
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        id: "arduino-cli",
        bins: &["arduino-cli"],
        version_args: &["version"],
        purpose: "Arduino boards, libraries, compile & upload",
    },
    ToolSpec {
        id: "clang",
        bins: &["clang"],
        version_args: &["--version"],
        purpose: "host C compiler",
    },
    ToolSpec {
        id: "clang++",
        bins: &["clang++"],
        version_args: &["--version"],
        purpose: "host C++ compiler",
    },
    ToolSpec {
        id: "gcc",
        bins: &["gcc"],
        version_args: &["--version"],
        purpose: "host C compiler",
    },
    ToolSpec {
        id: "g++",
        bins: &["g++"],
        version_args: &["--version"],
        purpose: "host C++ compiler",
    },
    ToolSpec {
        id: "zig",
        bins: &["zig"],
        version_args: &["version"],
        purpose: "host C/C++ compiler (zig cc)",
    },
    ToolSpec {
        id: "clangd",
        bins: &["clangd"],
        version_args: &["--version"],
        purpose: "live diagnostics, completion (LSP)",
    },
    ToolSpec {
        id: "clang-format",
        bins: &["clang-format"],
        version_args: &["--version"],
        purpose: "Auto Format (Ctrl+T)",
    },
    ToolSpec {
        id: "clang-tidy",
        bins: &["clang-tidy"],
        version_args: &["--version"],
        purpose: "Static Code Check",
    },
    ToolSpec {
        id: "cppcheck",
        bins: &["cppcheck"],
        version_args: &["--version"],
        purpose: "Static Code Check (alternative)",
    },
    ToolSpec {
        id: "pio",
        bins: &["pio", "platformio"],
        version_args: &["--version"],
        purpose: "optional PlatformIO Core delegation",
    },
    ToolSpec {
        id: "arduino-fwuploader",
        bins: &["arduino-fwuploader"],
        version_args: &["version"],
        purpose: "Wi-Fi/BLE module firmware updates (Uno R4 WiFi, MKR, Nano 33 IoT…)",
    },
    ToolSpec {
        id: "gdb",
        bins: &["gdb", "arm-none-eabi-gdb", "gdb-multiarch"],
        version_args: &["--version"],
        purpose: "debugger",
    },
    ToolSpec {
        id: "lldb",
        bins: &["lldb"],
        version_args: &["--version"],
        purpose: "debugger (LLVM)",
    },
    ToolSpec {
        id: "lldb-dap",
        bins: &["lldb-dap", "lldb-vscode"],
        version_args: &["--version"],
        purpose: "LLDB debug adapter for the integrated debugger",
    },
    ToolSpec {
        id: "cmake",
        bins: &["cmake"],
        version_args: &["--version"],
        purpose: "CMake projects",
    },
    ToolSpec {
        id: "ninja",
        bins: &["ninja"],
        version_args: &["--version"],
        purpose: "fast CMake builds",
    },
    ToolSpec {
        id: "make",
        bins: &["make", "mingw32-make", "gmake"],
        version_args: &["--version"],
        purpose: "Makefile builds",
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedTool {
    pub id: String,
    pub path: PathBuf,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmbeddedToolchain {
    /// e.g. `avr-`, `xtensa-esp32s3-elf-`, `arm-none-eabi-`
    pub prefix: String,
    /// arduino-cli package vendor (`arduino`, `esp32`, `rp2040` …)
    pub package: String,
    /// Tool directory name and version, e.g. `avr-gcc 7.3.0-atmel3.6.1-arduino7`
    pub tool: String,
    pub version: String,
    pub bin_dir: PathBuf,
}

impl EmbeddedToolchain {
    pub fn binary(&self, suffix: &str) -> PathBuf {
        self.bin_dir.join(format!(
            "{}{suffix}{}",
            self.prefix,
            std::env::consts::EXE_SUFFIX
        ))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Toolchains {
    pub tools: BTreeMap<String, DetectedTool>,
    pub embedded: Vec<EmbeddedToolchain>,
    /// Visual Studio installation with the C++ workload (Windows only).
    pub msvc: Option<PathBuf>,
}

impl Toolchains {
    pub fn get(&self, id: &str) -> Option<&DetectedTool> {
        self.tools.get(id)
    }

    pub fn path(&self, id: &str) -> Option<&Path> {
        self.tools.get(id).map(|t| t.path.as_path())
    }
}

/// Search `name` in the PATH-style list `path_var` plus `extra_dirs`.
/// Relative PATH entries (including `.` and empty) are ignored on purpose.
pub fn which_in(name: &str, path_var: Option<&OsStr>, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    let dirs = path_var
        .map(|p| std::env::split_paths(p).collect::<Vec<_>>())
        .unwrap_or_default();
    dirs.iter()
        .chain(extra_dirs.iter())
        .filter(|d| d.is_absolute())
        .find_map(|dir| {
            exe_names(name)
                .into_iter()
                .map(|n| dir.join(n))
                .find(|p| is_executable(p))
        })
}

fn exe_names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        // Only real executables: never .bat/.cmd (they would run via cmd.exe).
        vec![format!("{name}.exe"), format!("{name}.com")]
    } else {
        vec![name.to_string()]
    }
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    std::fs::metadata(p).map(|m| m.is_file()).unwrap_or(false)
}

/// Well-known install directories not always on PATH.
pub fn extra_search_dirs(
    home: Option<&Path>,
    env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(h) = home {
        v.push(h.join("Developer/lowlvl-cli/bin"));
    }
    if cfg!(windows) {
        if let Some(local) = env("LOCALAPPDATA") {
            v.push(local.join("Microsoft/WindowsApps"));
        }
        let pf = env("ProgramFiles").unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        v.push(pf.join("Arduino CLI"));
        v.push(pf.join("LLVM").join("bin"));
        v.push(pf.join("CMake").join("bin"));
        v.push(pf.join("Cppcheck"));
        if let Some(local) = env("LOCALAPPDATA") {
            v.push(local.join("Programs").join("Arduino CLI"));
            v.push(local.join("Microsoft").join("WinGet").join("Links"));
        }
        for sub in ["ucrt64", "clang64", "mingw64"] {
            v.push(PathBuf::from(r"C:\msys64").join(sub).join("bin"));
        }
        if let Some(h) = home {
            v.push(h.join(".platformio").join("penv").join("Scripts"));
        }
    } else {
        for d in [
            "/opt/homebrew/bin",
            "/usr/bin",
            "/bin",
            "/usr/local/bin",
            "/opt/homebrew/opt/llvm/bin",
            "/usr/local/opt/llvm/bin",
            // lldb-dap ships with Xcode / the Command Line Tools, off PATH.
            "/Library/Developer/CommandLineTools/usr/bin",
            "/Applications/Xcode.app/Contents/Developer/usr/bin",
        ] {
            v.push(PathBuf::from(d));
        }
        if let Some(h) = home {
            v.push(h.join(".local").join("bin"));
            v.push(h.join("bin"));
            v.push(h.join(".platformio").join("penv").join("bin"));
        }
        // Debian/Ubuntu versioned LLVM installs: newest first.
        if let Ok(rd) = std::fs::read_dir("/usr/lib") {
            let mut llvm: Vec<PathBuf> = rd
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|f| f.to_str())
                        .is_some_and(|f| f.starts_with("llvm-"))
                })
                .map(|p| p.join("bin"))
                .collect();
            llvm.sort_by_key(|p| std::cmp::Reverse(llvm_version(p)));
            v.extend(llvm);
        }
    }
    v
}

fn llvm_version(p: &Path) -> u32 {
    p.parent()
        .and_then(|d| d.file_name())
        .and_then(|f| f.to_str())
        .and_then(|f| f.strip_prefix("llvm-"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// arduino-cli's default data directory (`directories.data`).
pub fn arduino_data_dir(
    home: Option<&Path>,
    env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(d) = env("ARDUINO_DIRECTORIES_DATA").filter(|p| p.is_absolute()) {
        return Some(d);
    }
    if let Some(p) = crate::portable::get() {
        return Some(p.arduino_data.clone());
    }
    if cfg!(windows) {
        env("LOCALAPPDATA").map(|l| l.join("Arduino15"))
    } else if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Arduino15"))
    } else {
        home.map(|h| h.join(".arduino15"))
    }
}

const EMBEDDED_PREFIXES: &[&str] = &[
    "avr-",
    "arm-none-eabi-",
    "xtensa-esp32-elf-",
    "xtensa-esp32s2-elf-",
    "xtensa-esp32s3-elf-",
    "xtensa-esp-elf-",
    "xtensa-lx106-elf-",
    "riscv32-esp-elf-",
];

/// Scan `<data>/packages/<pkg>/tools/<tool>/<version>/bin/*-gcc`.
pub fn scan_embedded(data_dir: &Path) -> Vec<EmbeddedToolchain> {
    let mut out = Vec::new();
    let list = |p: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .take(256)
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let name = |p: &Path| {
        p.file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    for pkg in list(&data_dir.join("packages")) {
        for tool in list(&pkg.join("tools")) {
            for ver in list(&tool) {
                let bin = ver.join("bin");
                for prefix in EMBEDDED_PREFIXES {
                    let gcc = bin.join(format!("{prefix}gcc{}", std::env::consts::EXE_SUFFIX));
                    if gcc.is_file() {
                        out.push(EmbeddedToolchain {
                            prefix: (*prefix).to_string(),
                            package: name(&pkg),
                            tool: name(&tool),
                            version: name(&ver),
                            bin_dir: bin.clone(),
                        });
                    }
                }
            }
        }
    }
    out
}

/// First meaningful line of `--version` output, trimmed.
pub fn first_version_line(stdout: &str, stderr: &str) -> Option<String> {
    let lines = || stdout.lines().chain(stderr.lines()).map(str::trim);
    // Prefer the first line with a number in it: clang-tidy, for one, starts
    // with "LLVM (http://llvm.org/):" and puts its version on the next line.
    lines()
        .find(|l| l.chars().any(|c| c.is_ascii_digit()))
        .or_else(|| lines().find(|l| !l.is_empty()))
        .map(|l| l.chars().take(120).collect())
}

/// Find `vswhere.exe` and ask it for the newest VS with the C++ toolset.
async fn detect_msvc(pf86: Option<PathBuf>) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let pf86 = pf86.unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    let vswhere = pf86
        .join("Microsoft Visual Studio")
        .join("Installer")
        .join("vswhere.exe");
    if !vswhere.is_file() {
        return None;
    }
    let out = ToolCommand::new(vswhere)
        .args([
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property",
            "installationPath",
        ])
        .timeout(Duration::from_secs(5))
        .run()
        .await
        .ok()?;
    let p = out.stdout_lossy().lines().next()?.trim().to_string();
    (!p.is_empty()).then(|| PathBuf::from(p))
}

/// Options for [`detect`]; `overrides` maps tool id → absolute path from config.
#[derive(Debug, Clone, Default)]
pub struct DetectOptions {
    pub overrides: BTreeMap<String, PathBuf>,
    pub probe_versions: bool,
    /// Searched before `PATH` (portable C/C++ tools in `<LOWLVL_HOME>/toolchains/cpp`).
    pub extra_dirs: Vec<PathBuf>,
}

/// Detect everything. Runs version probes concurrently with short timeouts.
pub async fn detect(opts: &DetectOptions) -> Toolchains {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = env(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let path_var = std::env::var_os("PATH");
    let extra = extra_search_dirs(home.as_deref(), &env);
    // A portable install's own bin/ (arduino-cli, arduino-fwuploader) wins over PATH.
    let mut own_bin: Vec<PathBuf> = crate::portable::get()
        .map(crate::portable::Portable::search_dirs)
        .unwrap_or_default();
    own_bin.extend(opts.extra_dirs.iter().cloned());

    let mut found: Vec<(String, PathBuf, &'static [&'static str])> = Vec::new();
    for spec in TOOLS {
        let path = opts
            .overrides
            .get(spec.id)
            .filter(|p| p.is_absolute() && is_executable(p))
            .cloned()
            .or_else(|| {
                spec.bins.iter().find_map(|b| {
                    which_in(b, None, &own_bin).or_else(|| which_in(b, path_var.as_deref(), &extra))
                })
            });
        if let Some(p) = path {
            found.push((spec.id.to_string(), p, spec.version_args));
        }
    }

    let mut set = tokio::task::JoinSet::new();
    for (id, path, vargs) in found {
        let probe = opts.probe_versions;
        set.spawn(async move {
            let version = if probe {
                match ToolCommand::new(&path)
                    .args(vargs)
                    .timeout(Duration::from_secs(4))
                    .run()
                    .await
                {
                    Ok(o) => first_version_line(&o.stdout_lossy(), &o.stderr_lossy()),
                    Err(_) => None,
                }
            } else {
                None
            };
            DetectedTool { id, path, version }
        });
    }
    let mut tools = BTreeMap::new();
    while let Some(res) = set.join_next().await {
        if let Ok(t) = res {
            tools.insert(t.id.clone(), t);
        }
    }

    let embedded = arduino_data_dir(home.as_deref(), &env)
        .map(|d| scan_embedded(&d))
        .unwrap_or_default();
    let pf86 = env("ProgramFiles(x86)");
    let msvc = detect_msvc(pf86).await;
    Toolchains {
        tools,
        embedded,
        msvc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_line() {
        assert_eq!(
            first_version_line("\n  clangd version 18.1.3\nmore", ""),
            Some("clangd version 18.1.3".into())
        );
        assert_eq!(first_version_line("", "gcc 13\n"), Some("gcc 13".into()));
        assert_eq!(first_version_line("", ""), None);
        assert_eq!(
            first_version_line(
                "LLVM (http://llvm.org/):\n  LLVM version 23.1.7\n  Optimized build.",
                ""
            ),
            Some("LLVM version 23.1.7".into())
        );
        assert_eq!(
            first_version_line("no digits here", ""),
            Some("no digits here".into())
        );
    }

    #[cfg(unix)]
    #[test]
    fn which_ignores_relative_and_non_executable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("mytool");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o644)).unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(which_in("mytool", Some(&path), &[]), None);
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(which_in("mytool", Some(&path), &[]), Some(exe.clone()));
        // relative entries are never searched
        let rel = std::env::join_paths([".", "relative/dir"]).unwrap();
        assert_eq!(which_in("mytool", Some(&rel), &[]), None);
        // extra dirs work
        assert_eq!(
            which_in("mytool", None, &[dir.path().to_path_buf()]),
            Some(exe)
        );
    }

    #[test]
    fn embedded_scan() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir
            .path()
            .join("packages/arduino/tools/avr-gcc/7.3.0-atmel3.6.1-arduino7/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(
            bin.join(format!("avr-gcc{}", std::env::consts::EXE_SUFFIX)),
            "",
        )
        .unwrap();
        let esp = dir.path().join("packages/esp32/tools/esp-x32/2405/bin");
        std::fs::create_dir_all(&esp).unwrap();
        std::fs::write(
            esp.join(format!(
                "xtensa-esp-elf-gcc{}",
                std::env::consts::EXE_SUFFIX
            )),
            "",
        )
        .unwrap();
        let found = scan_embedded(dir.path());
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].prefix, "avr-");
        assert_eq!(found[0].version, "7.3.0-atmel3.6.1-arduino7");
        assert!(
            found[0]
                .binary("addr2line")
                .ends_with(format!("avr-addr2line{}", std::env::consts::EXE_SUFFIX))
        );
        assert_eq!(found[1].package, "esp32");
        assert!(scan_embedded(&dir.path().join("missing")).is_empty());
    }

    #[test]
    fn data_dir_override() {
        let env = |k: &str| {
            (k == "ARDUINO_DIRECTORIES_DATA")
                .then(|| PathBuf::from(if cfg!(windows) { r"C:\a15" } else { "/a15" }))
        };
        assert!(arduino_data_dir(None, &env).is_some());
    }
}
