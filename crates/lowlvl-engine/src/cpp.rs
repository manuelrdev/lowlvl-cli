// SPDX-License-Identifier: Apache-2.0
//! Native C/C++ mode: the dev-tools checklist and guided installer
//! (`lowlvl-cli setup-cpp`, Preferences → C/C++ Toolchain), single-file
//! builds into `<LOWLVL_HOME>/cache/cpp-runs/`, and CMake projects with
//! presets that export `compile_commands.json` for clangd.

use crate::doctor::{InstallCommand, InstallPlan, Os};
use crate::toolchain::Toolchains;
use std::path::{Path, PathBuf};

/// One row of the C/C++ checklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DevTool {
    pub id: &'static str,
    pub group: &'static str,
    pub purpose: &'static str,
}

pub const DEVTOOLS: &[DevTool] = &[
    DevTool {
        id: "clang",
        group: "Compiler",
        purpose: "C compiler (LLVM)",
    },
    DevTool {
        id: "clang++",
        group: "Compiler",
        purpose: "C++ compiler (LLVM)",
    },
    DevTool {
        id: "gcc",
        group: "Compiler",
        purpose: "C compiler (GNU / MinGW-w64)",
    },
    DevTool {
        id: "g++",
        group: "Compiler",
        purpose: "C++ compiler (GNU / MinGW-w64)",
    },
    DevTool {
        id: "cmake",
        group: "Build",
        purpose: "CMake projects and presets",
    },
    DevTool {
        id: "ninja",
        group: "Build",
        purpose: "fast CMake generator",
    },
    DevTool {
        id: "make",
        group: "Build",
        purpose: "Makefiles",
    },
    DevTool {
        id: "lldb",
        group: "Debugger",
        purpose: "LLVM debugger",
    },
    DevTool {
        id: "lldb-dap",
        group: "Debugger",
        purpose: "LLDB adapter for the integrated debugger",
    },
    DevTool {
        id: "gdb",
        group: "Debugger",
        purpose: "GNU debugger (GDB/MI)",
    },
    DevTool {
        id: "clangd",
        group: "Intelligence",
        purpose: "diagnostics, hover, Go to Definition",
    },
    DevTool {
        id: "clang-format",
        group: "Intelligence",
        purpose: "format (Opt/Alt+Shift+F)",
    },
];

/// What is installed, as the checklist shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub tool: DevTool,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
}

pub fn status(tc: &Toolchains) -> Vec<Status> {
    DEVTOOLS
        .iter()
        .map(|t| {
            let d = tc.get(t.id);
            Status {
                tool: *t,
                path: d.map(|d| d.path.clone()),
                version: d.and_then(|d| d.version.clone()),
            }
        })
        .collect()
}

/// The groups that still need something: a compiler pair, CMake, a build
/// tool, a debugger, clangd, clang-format.
pub fn missing(tc: &Toolchains, os: Os) -> Vec<&'static str> {
    let has = |id: &str| tc.get(id).is_some();
    let mut v = Vec::new();
    let msvc = tc.msvc.is_some();
    if !(has("clang") && has("clang++")) && !(has("gcc") && has("g++")) && !msvc {
        v.push("compiler");
    }
    if !has("cmake") {
        v.push("cmake");
    }
    if !has("ninja") {
        v.push("ninja");
    }
    let debugger = if os == Os::MacOs {
        has("lldb-dap") || has("lldb")
    } else {
        has("gdb") || has("lldb-dap")
    };
    if !debugger {
        v.push("debugger");
    }
    if !has("clangd") {
        v.push("clangd");
    }
    if !has("clang-format") {
        v.push("clang-format");
    }
    v
}

fn step(program: &str, args: &[&str]) -> InstallCommand {
    InstallCommand {
        program: program.into(),
        args: args.iter().map(|a| (*a).to_string()).collect(),
    }
}

/// Package-manager plan for the missing groups (`missing()`), one command
/// per manager so the user confirms exactly what runs. Empty when nothing
/// is missing or the OS has no known manager.
pub fn install_plans(os: Os, missing: &[&str]) -> Vec<InstallPlan> {
    if missing.is_empty() {
        return Vec::new();
    }
    let want = |g: &str| missing.contains(&g);
    let mut plans = Vec::new();
    let mut pkgs: Vec<&str> = Vec::new();
    let mut add = |cond: bool, list: &[&'static str]| {
        if cond {
            for p in list {
                if !pkgs.contains(p) {
                    pkgs.push(p);
                }
            }
        }
    };
    match os {
        Os::MacOs => {
            if want("compiler") || want("debugger") {
                plans.push(InstallPlan {
                    tool: "Xcode Command Line Tools (clang, clang++, lldb, lldb-dap)".into(),
                    steps: vec![step("xcode-select", &["--install"])],
                });
            }
            add(want("cmake"), &["cmake"]);
            add(want("ninja"), &["ninja"]);
            add(want("clangd"), &["llvm"]);
            add(want("clang-format"), &["clang-format"]);
            if !pkgs.is_empty() {
                let mut args = vec!["install"];
                args.extend(pkgs.iter().copied());
                plans.push(InstallPlan {
                    tool: format!("Homebrew: {}", pkgs.join(", ")),
                    steps: vec![step("brew", &args)],
                });
            }
        }
        Os::Windows => {
            let mut ids: Vec<&str> = Vec::new();
            if want("compiler") || want("clangd") || want("clang-format") || want("debugger") {
                ids.push("LLVM.LLVM");
            }
            if want("cmake") {
                ids.push("Kitware.CMake");
            }
            if want("ninja") {
                ids.push("Ninja-build.Ninja");
            }
            if want("compiler") || want("debugger") {
                ids.push("BrechtSanders.WinLibs.POSIX.UCRT");
            }
            for id in ids {
                plans.push(InstallPlan {
                    tool: format!("winget: {id}"),
                    steps: vec![step(
                        "winget",
                        &[
                            "install",
                            "--exact",
                            "--id",
                            id,
                            "--accept-source-agreements",
                            "--accept-package-agreements",
                        ],
                    )],
                });
            }
        }
        Os::Debian | Os::Fedora | Os::Arch | Os::Suse => {
            type Pkgs = &'static [&'static str];
            let (compiler, debugger, clangd, fmt, ninja): (Pkgs, Pkgs, Pkgs, Pkgs, Pkgs) = match os
            {
                Os::Debian => (
                    &["build-essential", "clang"],
                    &["gdb", "lldb"],
                    &["clangd"],
                    &["clang-format"],
                    &["ninja-build"],
                ),
                Os::Fedora => (
                    &["gcc", "gcc-c++", "make", "clang"],
                    &["gdb", "lldb"],
                    &["clang-tools-extra"],
                    &["clang-tools-extra"],
                    &["ninja-build"],
                ),
                Os::Arch => (
                    &["base-devel", "clang"],
                    &["gdb", "lldb"],
                    &["clang"],
                    &["clang"],
                    &["ninja"],
                ),
                _ => (
                    &["gcc", "gcc-c++", "make", "clang"],
                    &["gdb", "lldb"],
                    &["clang-tools"],
                    &["clang-tools"],
                    &["ninja"],
                ),
            };
            add(want("compiler"), compiler);
            add(want("cmake"), &["cmake"]);
            add(want("ninja"), ninja);
            add(want("debugger"), debugger);
            add(want("clangd"), clangd);
            add(want("clang-format"), fmt);
            let manager: &[&str] = match os {
                Os::Debian => &["-n", "apt-get", "install", "-y"],
                Os::Fedora => &["-n", "dnf", "install", "-y"],
                Os::Arch => &["-n", "pacman", "-S", "--needed", "--noconfirm"],
                _ => &["-n", "zypper", "--non-interactive", "install"],
            };
            let mut args: Vec<&str> = manager.to_vec();
            args.extend(pkgs.iter().copied());
            plans.push(InstallPlan {
                tool: format!("{}: {}", manager[1], pkgs.join(" ")),
                steps: vec![step("sudo", &args)],
            });
        }
        Os::OtherLinux | Os::Other => {}
    }
    plans
}

/// A verified portable download into `<LOWLVL_HOME>/toolchains/cpp/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortableTool {
    pub id: &'static str,
    pub version: &'static str,
    /// Release folder URL and archive name.
    pub base: &'static str,
    pub file: &'static str,
    /// SHA-256 published with the official GitHub release.
    pub sha256: &'static str,
    pub size: u64,
    pub provides: &'static str,
}

const NINJA: &str = "https://github.com/ninja-build/ninja/releases/download/v1.13.2/";
const CMAKE: &str = "https://github.com/Kitware/CMake/releases/download/v4.5.2/";

/// Portable archives for this OS/CPU (`os`/`arch` as in `std::env::consts`).
pub fn portable_tools(os: &str, arch: &str) -> Vec<PortableTool> {
    // (file, sha256, size) for ninja, then CMake
    let (ninja, cmake): (
        (&'static str, &'static str, u64),
        (&'static str, &'static str, u64),
    ) = match (os, arch) {
        ("windows", "x86_64") => (
            (
                "ninja-win.zip",
                "07fc8261b42b20e71d1720b39068c2e14ffcee6396b76fb7a795fb460b78dc65",
                291_570,
            ),
            (
                "cmake-4.5.2-windows-x86_64.zip",
                "146cb18047db605762c0ac1297fc52236d6d03ac0b866a40bbd680534d96d01d",
                56_586_402,
            ),
        ),
        ("windows", "aarch64") => (
            (
                "ninja-winarm64.zip",
                "e52f0bdef9dfb1003229dbd6508a508c4073fd017247002adc66e5e806cb0391",
                270_354,
            ),
            (
                "cmake-4.5.2-windows-arm64.zip",
                "696fd67ef8458fa2884e2f04062045d042be4cd6eff7340bb1103dda5cdeca81",
                54_265_917,
            ),
        ),
        ("macos", _) => (
            (
                "ninja-mac.zip",
                "c99048673aa765960a99cf10c6ddb9f1fad506099ff0a0e137ad8960a88f321b",
                314_051,
            ),
            (
                "cmake-4.5.2-macos-universal.tar.gz",
                "55d0cc30ab949dfa074a84cce5b90b45554ed035e032cd6470bc8dae09e86778",
                92_800_526,
            ),
        ),
        ("linux", "x86_64") => (
            (
                "ninja-linux.zip",
                "5749cbc4e668273514150a80e387a957f933c6ed3f5f11e03fb30955e2bbead6",
                134_040,
            ),
            (
                "cmake-4.5.2-linux-x86_64.tar.gz",
                "0a00a79ae6bf9f829d9b88a9b1a770db7a5d6fc188cc18cdec698916ec9c257a",
                66_999_551,
            ),
        ),
        ("linux", "aarch64") => (
            (
                "ninja-linux-aarch64.zip",
                "fd2cacc8050a7f12a16a2e48f9e06fca5c14fc4c2bee2babb67b58be17a607fc",
                126_256,
            ),
            (
                "cmake-4.5.2-linux-aarch64.tar.gz",
                "293b43e1be5c99147cdbe5eac3b217991df9da70657f45f04bf017d809faf553",
                53_727_815,
            ),
        ),
        _ => return Vec::new(),
    };
    let mut v = vec![
        PortableTool {
            id: "ninja",
            version: "1.13.2",
            base: NINJA,
            file: ninja.0,
            sha256: ninja.1,
            size: ninja.2,
            provides: "ninja",
        },
        PortableTool {
            id: "cmake",
            version: "4.5.2",
            base: CMAKE,
            file: cmake.0,
            sha256: cmake.1,
            size: cmake.2,
            provides: "cmake, ctest, cpack",
        },
    ];
    if (os, arch) == ("windows", "x86_64") {
        v.push(PortableTool {
            id: "winlibs",
            version: "gcc 16.2.0",
            base: "https://github.com/brechtsanders/winlibs_mingw/releases/download/16.2.0posix-23.1.3-14.0.0-ucrt-r3/",
            file: "winlibs-x86_64-posix-seh-gcc-16.2.0-mingw-w64ucrt-14.0.0-r3.zip",
            sha256: "3c69305081e4a647144339a936244fcf7d3d9e558319e1ad7be2cd2886d4b6a1",
            size: 276_414_382,
            provides: "gcc, g++, gdb, mingw32-make (MinGW-w64 UCRT)",
        });
    }
    v
}

impl PortableTool {
    pub fn url(&self) -> String {
        format!("{}{}", self.base, self.file)
    }
}

pub fn toolchains_dir(lowlvl_home: &Path) -> PathBuf {
    lowlvl_home.join("toolchains").join("cpp")
}

/// `bin` folders of portable tools, searched before `PATH`.
pub fn portable_bins(lowlvl_home: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let Ok(rd) = std::fs::read_dir(toolchains_dir(lowlvl_home)) else {
        return v;
    };
    let mut tools: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    tools.sort();
    for t in tools {
        // `ninja` unpacks flat; CMake and WinLibs keep one top folder; the
        // macOS CMake bundle keeps `CMake.app/Contents/bin`.
        let mut cands = vec![t.clone(), t.join("bin")];
        if let Ok(inner) = std::fs::read_dir(&t) {
            for e in inner.flatten() {
                let p = e.path();
                cands.push(p.join("bin"));
                cands.push(p.join("CMake.app/Contents/bin"));
            }
        }
        for c in cands {
            let has_exe = std::fs::read_dir(&c).ok().is_some_and(|d| {
                d.flatten().any(|e| {
                    let n = e.file_name();
                    let n = n.to_string_lossy();
                    ["ninja", "cmake", "gcc", "g++", "gdb"]
                        .iter()
                        .any(|t| n == *t || n == format!("{t}.exe"))
                })
            });
            if has_exe && !v.contains(&c) {
                v.push(c);
            }
        }
    }
    v
}

/// Download a portable archive, check its SHA-256, unpack it into
/// `<LOWLVL_HOME>/toolchains/cpp/<id>/` and delete the archive.
pub async fn install_portable(
    tool: &PortableTool,
    lowlvl_home: &Path,
    progress: impl Fn(u64, u64) + Send,
) -> Result<PathBuf, String> {
    install_portable_to(tool, &toolchains_dir(lowlvl_home).join(tool.id), progress).await
}

/// Download `tool`, verify it and unpack it into `dest` (replaced).
pub async fn install_portable_to(
    tool: &PortableTool,
    dest: &Path,
    progress: impl Fn(u64, u64) + Send,
) -> Result<PathBuf, String> {
    use sha2::Digest as _;
    let url = tool.url();
    if !url.starts_with("https://github.com/") || tool.file.contains(['/', '\\']) {
        return Err("refusing a download outside github.com".into());
    }
    let dir = dest.parent().ok_or("no parent folder")?.to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = tool.file;
    let archive = dir.join(format!(".{file}.part"));
    let client = crate::net::client()?;
    let mut resp = client
        .get(&url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("download {file}: {e}"))?;
    let mut hasher = sha2::Sha256::new();
    let mut out = std::fs::File::create(&archive).map_err(|e| e.to_string())?;
    let mut got = 0u64;
    let cleanup = |e: String| {
        let _ = std::fs::remove_file(&archive);
        e
    };
    loop {
        let chunk = resp
            .chunk()
            .await
            .map_err(|e| cleanup(format!("download {file}: {e}")))?;
        let Some(chunk) = chunk else { break };
        got += chunk.len() as u64;
        if got > tool.size.saturating_mul(2) {
            return Err(cleanup(format!("{file} is larger than expected")));
        }
        hasher.update(&chunk);
        std::io::Write::write_all(&mut out, &chunk).map_err(|e| cleanup(e.to_string()))?;
        progress(got, tool.size);
    }
    drop(out);
    let digest = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if digest != tool.sha256 {
        return Err(cleanup(format!(
            "{file}: SHA-256 mismatch, archive deleted"
        )));
    }
    let dest = dest.to_path_buf();
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| cleanup(e.to_string()))?;
    }
    let unpacked = if file.ends_with(".zip") {
        unzip(&archive, &dest)
    } else {
        untar_gz(&archive, &dest)
    };
    let _ = std::fs::remove_file(&archive);
    unpacked.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dest);
    })?;
    Ok(dest)
}

fn unzip(archive: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut entry = z.by_index(i).map_err(|e| e.to_string())?;
        // `enclosed_name` rejects `..` and absolute paths (zip slip).
        let Some(rel) = entry.enclosed_name() else {
            return Err("unsafe path in archive".into());
        };
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut w).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o755));
        }
    }
    Ok(())
}

fn untar_gz(archive: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut t = tar::Archive::new(flate2::read::GzDecoder::new(f));
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    // `unpack_in` refuses entries that would land outside `dest`.
    for entry in t.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        if !entry.unpack_in(dest).map_err(|e| e.to_string())? {
            return Err("unsafe path in archive".into());
        }
    }
    Ok(())
}

// ---- single-file builds ---------------------------------------------------

/// `<LOWLVL_HOME>/cache/cpp-runs/<stem>[.exe]`.
pub fn single_file_output(lowlvl_home: &Path, source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|s| crate::project::sanitize_name(&s.to_string_lossy()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "a".into());
    lowlvl_home
        .join("cache")
        .join("cpp-runs")
        .join(format!("{stem}{}", std::env::consts::EXE_SUFFIX))
}

/// Warnings and debug info for one-file programs, plus the chosen `-O`.
pub fn single_file_flags(optimization: &str) -> Vec<String> {
    let mut v = vec!["-Wall".to_string(), "-Wextra".to_string(), "-g".to_string()];
    if matches!(
        optimization,
        "-O0" | "-O1" | "-O2" | "-O3" | "-Og" | "-Os" | "-Oz"
    ) {
        v.push(optimization.to_string());
    } else {
        v.push("-O0".to_string());
    }
    v
}

// ---- CMake projects ---------------------------------------------------------

/// `c++20` → (`CXX`, `20`), `c17` → (`C`, `17`).
pub fn cmake_language(std: &str) -> (&'static str, String) {
    let s = std.to_ascii_lowercase();
    match s.strip_prefix("c++").or_else(|| s.strip_prefix("gnu++")) {
        Some(n) => ("CXX", n.to_string()),
        None => (
            "C",
            s.trim_start_matches("gnu")
                .trim_start_matches('c')
                .to_string(),
        ),
    }
}

/// `CMakeLists.txt` for a new project.
pub fn cmake_lists(name: &str, std: &str) -> String {
    let (lang, n) = cmake_language(std);
    let (src, std_var) = if lang == "CXX" {
        ("src/main.cpp", "CMAKE_CXX_STANDARD")
    } else {
        ("src/main.c", "CMAKE_C_STANDARD")
    };
    format!(
        "cmake_minimum_required(VERSION 3.21)\nproject({name} LANGUAGES {lang})\n\nset({std_var} {n})\nset({std_var}_REQUIRED ON)\nset(CMAKE_EXPORT_COMPILE_COMMANDS ON)\n\nadd_executable({name} {src})\ntarget_include_directories({name} PRIVATE include)\nif(MSVC)\n  target_compile_options({name} PRIVATE /W4)\nelse()\n  target_compile_options({name} PRIVATE -Wall -Wextra)\nendif()\n"
    )
}

/// `CMakePresets.json` with Debug, Release and RelWithDebInfo; every
/// preset exports `compile_commands.json` so clangd works at once.
pub fn cmake_presets(ninja: bool) -> String {
    let presets: Vec<serde_json::Value> = [
        ("debug", "Debug"),
        ("release", "Release"),
        ("relwithdebinfo", "RelWithDebInfo"),
    ]
    .iter()
    .map(|(name, ty)| {
        let mut p = serde_json::json!({
            "name": name,
            "displayName": ty,
            "binaryDir": "${sourceDir}/build/${presetName}",
            "cacheVariables": {
                "CMAKE_BUILD_TYPE": ty,
                "CMAKE_EXPORT_COMPILE_COMMANDS": "ON"
            }
        });
        if ninja {
            p["generator"] = "Ninja".into();
        }
        p
    })
    .collect();
    let build: Vec<serde_json::Value> = ["debug", "release", "relwithdebinfo"]
        .iter()
        .map(|n| serde_json::json!({"name": n, "configurePreset": n}))
        .collect();
    let doc = serde_json::json!({
        "version": 3,
        "cmakeMinimumRequired": {"major": 3, "minor": 21, "patch": 0},
        "configurePresets": presets,
        "buildPresets": build,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n"
}

/// Executable targets declared with `add_executable(name …)`.
pub fn cmake_targets(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("add_executable(") {
        let start = from + i + "add_executable(".len();
        let name: String = text[start..]
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
            .collect();
        if !name.is_empty() && !name.starts_with("${") && !v.contains(&name) {
            v.push(name);
        }
        from = start;
    }
    v
}

/// Binary directory of a preset (`build/<preset>`).
pub fn cmake_build_dir(root: &Path, preset: &str) -> PathBuf {
    root.join("build").join(preset)
}

/// `cmake --preset <p>` when the project has presets, else `-S . -B build/<p>`.
pub fn cmake_configure_args(root: &Path, preset: &str, ninja: bool) -> Vec<String> {
    if root.join("CMakePresets.json").is_file() {
        return vec!["--preset".into(), preset.into()];
    }
    let ty = match preset {
        "release" => "Release",
        "relwithdebinfo" => "RelWithDebInfo",
        _ => "Debug",
    };
    let mut v = vec![
        "-S".to_string(),
        ".".into(),
        "-B".into(),
        format!("build/{preset}"),
        format!("-DCMAKE_BUILD_TYPE={ty}"),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into(),
    ];
    if ninja {
        v.push("-G".into());
        v.push("Ninja".into());
    }
    v
}

pub fn cmake_build_args(preset: &str, target: Option<&str>) -> Vec<String> {
    let mut v = vec![
        "--build".to_string(),
        format!("build/{preset}"),
        "--parallel".into(),
    ];
    if let Some(t) = target {
        v.push("--target".into());
        v.push(t.to_string());
    }
    v
}

/// The built executable: `build/<preset>/<target>[.exe]`, or the
/// multi-config `build/<preset>/<Config>/<target>.exe` (MSVC).
pub fn cmake_executable(root: &Path, preset: &str, target: &str) -> Option<PathBuf> {
    let dir = cmake_build_dir(root, preset);
    let exe = format!("{target}{}", std::env::consts::EXE_SUFFIX);
    let config = match preset {
        "release" => "Release",
        "relwithdebinfo" => "RelWithDebInfo",
        _ => "Debug",
    };
    [dir.join(&exe), dir.join(config).join(&exe)]
        .into_iter()
        .find(|p| p.is_file())
}

/// Write a CMake C/C++ project into `parent/name` and return `src/main.*`.
pub fn create_cmake_project(
    parent: &Path,
    name: &str,
    std: &str,
    ninja: bool,
) -> Result<PathBuf, String> {
    if !crate::project::valid_sketch_name(name) {
        return Err(format!("'{name}' is not a valid project name"));
    }
    if !lowlvl_core::project_mode::STANDARDS.contains(&std) {
        return Err(format!("unknown language standard '{std}'"));
    }
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    for d in ["src", "include"] {
        std::fs::create_dir_all(dir.join(d)).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let (lang, _) = cmake_language(std);
    let main = dir.join(if lang == "CXX" {
        "src/main.cpp"
    } else {
        "src/main.c"
    });
    let body = if lang == "CXX" {
        "#include <iostream>\n#include <string>\n\nint main() {\n    std::string name;\n    std::cout << \"What is your name? \" << std::flush;\n    std::getline(std::cin, name);\n    std::cout << \"Hello, \" << (name.empty() ? \"world\" : name) << \"!\\n\";\n    return 0;\n}\n"
    } else {
        "#include <stdio.h>\n\nint main(void) {\n    char name[64] = \"world\";\n    printf(\"What is your name? \");\n    fflush(stdout);\n    if (scanf(\"%63s\", name) != 1) {\n        /* keep the default */\n    }\n    printf(\"Hello, %s!\\n\", name);\n    return 0;\n}\n"
    };
    let manifest = format!(
        "[project]\nname = \"{name}\"\nmode = \"cpp\"\ndefault_env = \"native\"\n\n[env.native]\nkind = \"cmake\"\npreset = \"debug\"\ntarget = \"{name}\"\nstd = \"{std}\"\n"
    );
    let files: [(PathBuf, String); 6] = [
        (dir.join("CMakeLists.txt"), cmake_lists(name, std)),
        (dir.join("CMakePresets.json"), cmake_presets(ninja)),
        (
            dir.join(".clangd"),
            "CompileFlags:\n  CompilationDatabase: build/debug\n".into(),
        ),
        (dir.join(".gitignore"), "build/\n.lowlvl/\n".into()),
        (dir.join("lowlvl.toml"), manifest),
        (main.clone(), body.into()),
    ];
    for (path, text) in files {
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(main)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolchain::DetectedTool;

    fn tc(ids: &[&str]) -> Toolchains {
        let mut t = Toolchains::default();
        for id in ids {
            t.tools.insert(
                (*id).into(),
                DetectedTool {
                    id: (*id).into(),
                    path: PathBuf::from(format!("/usr/bin/{id}")),
                    version: None,
                },
            );
        }
        t
    }

    #[test]
    fn missing_groups_and_plans() {
        let all = tc(&[
            "clang",
            "clang++",
            "cmake",
            "ninja",
            "lldb-dap",
            "clangd",
            "clang-format",
        ]);
        assert!(missing(&all, Os::MacOs).is_empty());
        let none = tc(&[]);
        let m = missing(&none, Os::Debian);
        assert_eq!(
            m,
            [
                "compiler",
                "cmake",
                "ninja",
                "debugger",
                "clangd",
                "clang-format"
            ]
        );
        let deb = install_plans(Os::Debian, &m);
        assert_eq!(deb.len(), 1);
        let args = &deb[0].steps[0].args;
        assert_eq!(&args[..4], ["-n", "apt-get", "install", "-y"]);
        for p in [
            "build-essential",
            "clang",
            "cmake",
            "ninja-build",
            "gdb",
            "clangd",
            "clang-format",
        ] {
            assert!(args.iter().any(|a| a == p), "{p} missing from {args:?}");
        }
        let mac = install_plans(Os::MacOs, &m);
        assert_eq!(mac[0].steps[0].program, "xcode-select");
        assert_eq!(mac[1].steps[0].program, "brew");
        assert!(mac[1].steps[0].args.contains(&"ninja".to_string()));
        let win = install_plans(Os::Windows, &m);
        let ids: Vec<&str> = win.iter().map(|p| p.steps[0].args[3].as_str()).collect();
        assert_eq!(
            ids,
            [
                "LLVM.LLVM",
                "Kitware.CMake",
                "Ninja-build.Ninja",
                "BrechtSanders.WinLibs.POSIX.UCRT"
            ]
        );
        let arch = install_plans(Os::Arch, &["cmake"]);
        assert_eq!(arch[0].steps[0].args.last().unwrap(), "cmake");
        let suse = install_plans(Os::Suse, &["ninja"]);
        assert_eq!(suse[0].steps[0].args[1], "zypper");
        assert!(install_plans(Os::Other, &m).is_empty());
        assert!(install_plans(Os::Debian, &[]).is_empty());
        // gdb counts as a debugger on Linux, not on macOS
        let gdb = tc(&["gdb"]);
        assert!(!missing(&gdb, Os::Debian).contains(&"debugger"));
        assert!(missing(&gdb, Os::MacOs).contains(&"debugger"));
    }

    #[test]
    fn portable_archives_are_pinned() {
        for (os, arch) in [
            ("windows", "x86_64"),
            ("windows", "aarch64"),
            ("macos", "aarch64"),
            ("macos", "x86_64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
        ] {
            let list = portable_tools(os, arch);
            assert!(list.len() >= 2, "{os}/{arch}");
            for t in list {
                assert!(t.url().starts_with("https://github.com/"), "{}", t.url());
                assert_eq!(t.sha256.len(), 64);
                assert!(t.sha256.chars().all(|c| c.is_ascii_hexdigit()));
                assert!(t.size > 0);
            }
        }
        assert!(portable_tools("freebsd", "x86_64").is_empty());
    }

    #[test]
    fn portable_bins_find_unpacked_layouts() {
        let d = tempfile::tempdir().unwrap();
        let root = toolchains_dir(d.path());
        let exe = std::env::consts::EXE_SUFFIX;
        for p in [
            format!("ninja/ninja{exe}"),
            format!("cmake/cmake-4.5.2-linux-x86_64/bin/cmake{exe}"),
            format!("winlibs/mingw64/bin/gcc{exe}"),
        ] {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let bins = portable_bins(d.path());
        assert_eq!(bins.len(), 3, "{bins:?}");
        assert!(portable_bins(&d.path().join("nope")).is_empty());
    }

    #[test]
    fn single_file_and_cmake_generation() {
        let out = single_file_output(Path::new("/h"), Path::new("/x/my demo.cpp"));
        assert!(out.starts_with("/h/cache/cpp-runs"));
        assert!(out.to_string_lossy().contains("my_demo"));
        assert_eq!(single_file_flags("-O2"), ["-Wall", "-Wextra", "-g", "-O2"]);
        assert_eq!(single_file_flags("bogus").last().unwrap(), "-O0");
        assert_eq!(cmake_language("c++23"), ("CXX", "23".into()));
        assert_eq!(cmake_language("c17"), ("C", "17".into()));
        let lists = cmake_lists("app", "c++20");
        assert!(lists.contains("set(CMAKE_CXX_STANDARD 20)"));
        assert!(lists.contains("CMAKE_EXPORT_COMPILE_COMMANDS ON"));
        assert_eq!(cmake_targets(&lists), ["app"]);
        assert_eq!(
            cmake_targets(
                "add_executable(a x.c)\nADD_EXECUTABLE( b y.c)\nadd_executable(${N} z.c)"
            ),
            ["a", "b"]
        );
        let presets: serde_json::Value = serde_json::from_str(&cmake_presets(true)).unwrap();
        assert_eq!(presets["configurePresets"].as_array().unwrap().len(), 3);
        assert_eq!(presets["configurePresets"][0]["generator"], "Ninja");
        assert_eq!(
            presets["configurePresets"][2]["cacheVariables"]["CMAKE_EXPORT_COMPILE_COMMANDS"],
            "ON"
        );
        assert_eq!(
            cmake_build_args("release", Some("app")),
            ["--build", "build/release", "--parallel", "--target", "app"]
        );
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            cmake_configure_args(d.path(), "debug", false)[..2],
            ["-S", "."]
        );
        let main = create_cmake_project(d.path(), "hello", "c++20", true).unwrap();
        assert!(main.ends_with("src/main.cpp"));
        let root = d.path().join("hello");
        assert_eq!(
            cmake_configure_args(&root, "debug", true),
            ["--preset", "debug"]
        );
        let m = lowlvl_core::manifest::Manifest::load(&root)
            .unwrap()
            .unwrap();
        assert_eq!(m.env["native"].kind, lowlvl_core::manifest::EnvKind::Cmake);
        assert_eq!(
            lowlvl_core::project_mode::infer(&root).std.as_deref(),
            Some("c++20")
        );
        assert!(create_cmake_project(d.path(), "hello", "c++20", true).is_err());
        assert!(
            create_cmake_project(d.path(), "c-app", "c17", false)
                .unwrap()
                .ends_with("src/main.c")
        );
        assert!(create_cmake_project(d.path(), "bad", "c++98", false).is_err());
        assert!(cmake_executable(&root, "debug", "hello").is_none());
    }

    /// Configure, build and run a generated project when CMake and a
    /// compiler are installed (skipped otherwise, e.g. on minimal CI images).
    #[tokio::test]
    async fn cmake_project_builds_and_runs_when_tools_exist() {
        let path = std::env::var_os("PATH");
        let find = |n: &str| crate::toolchain::which_in(n, path.as_deref(), &[]);
        let (Some(cmake), true) = (
            find("cmake"),
            find("c++").is_some() || find("clang++").is_some() || find("g++").is_some(),
        ) else {
            return;
        };
        let d = tempfile::tempdir().unwrap();
        create_cmake_project(d.path(), "smoke", "c++17", false).unwrap();
        let root = d.path().join("smoke");
        let run = |args: Vec<String>| {
            crate::proc::ToolCommand::new(&cmake)
                .args(args)
                .cwd(&root)
                .timeout(std::time::Duration::from_secs(240))
        };
        let c = run(cmake_configure_args(&root, "debug", false))
            .run()
            .await
            .unwrap();
        assert!(c.success(), "{}", c.stderr_lossy());
        let b = run(cmake_build_args("debug", Some("smoke")))
            .run()
            .await
            .unwrap();
        assert!(b.success(), "{}", b.stderr_lossy());
        // Ninja and Makefile generators write the compile database; the
        // Visual Studio generator (CMake's Windows default without Ninja)
        // never does, which is why setup-cpp offers Ninja.
        if !cfg!(windows) {
            assert!(
                cmake_build_dir(&root, "debug")
                    .join("compile_commands.json")
                    .is_file()
            );
        }
        let exe = cmake_executable(&root, "debug", "smoke").unwrap();
        let out = crate::proc::ToolCommand::new(exe)
            .run_with_input(b"Ada\n".to_vec())
            .await
            .unwrap();
        assert!(
            out.stdout_lossy().contains("Hello, Ada!"),
            "{}",
            out.stdout_lossy()
        );
    }
}
