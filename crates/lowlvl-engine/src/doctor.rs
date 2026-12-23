// SPDX-License-Identifier: Apache-2.0
//! Environment Doctor: non-interactive checks shared by `lowlvl-cli --doctor`
//! and the TUI. Every problem comes with a concrete fix the *user* runs;
//! lowlvl-cli itself never elevates privileges.

use crate::arduino_cli::ArduinoCli;
use crate::proc::ToolCommand;
use crate::serial::{PortInfo, list_ports};
use crate::toolchain::{DetectOptions, TOOLS, Toolchains, detect};
use lowlvl_core::config::Config;
use lowlvl_core::paths::AppPaths;
use lowlvl_core::theme::{ColorDepth, ThemeRegistry};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Info,
    Warn,
    Fail,
}

impl Status {
    pub fn tag(self) -> &'static str {
        match self {
            Status::Ok => "[ OK ]",
            Status::Info => "[INFO]",
            Status::Warn => "[WARN]",
            Status::Fail => "[FAIL]",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: String,
    pub title: String,
    pub status: Status,
    pub detail: String,
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub version: String,
    pub target: String,
    pub os: Os,
    pub checks: Vec<Check>,
    pub toolchains: Toolchains,
    pub ports: Vec<PortInfo>,
}

impl DoctorReport {
    pub fn worst(&self) -> Status {
        self.checks
            .iter()
            .map(|c| c.status)
            .max()
            .unwrap_or(Status::Ok)
    }

    pub fn render_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "lowlvl-cli {} environment doctor ({}, {})\n",
            self.version,
            self.target,
            self.os.label()
        );
        for c in &self.checks {
            let _ = writeln!(s, "{} {:<28} {}", c.status.tag(), c.title, c.detail);
            if let Some(fix) = &c.fix {
                for line in fix.lines() {
                    let _ = writeln!(s, "       ↳ {line}");
                }
            }
        }
        let count = |st| self.checks.iter().filter(|c| c.status == st).count();
        let _ = writeln!(
            s,
            "\n{} ok, {} warnings, {} failures",
            count(Status::Ok),
            count(Status::Warn),
            count(Status::Fail)
        );
        s
    }
}

/// Operating system family, used to tailor fix instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Os {
    Windows,
    MacOs,
    Arch,
    Fedora,
    Debian,
    /// openSUSE / SLES (zypper).
    Suse,
    OtherLinux,
    Other,
}

impl Os {
    pub fn label(self) -> &'static str {
        match self {
            Os::Windows => "Windows",
            Os::MacOs => "macOS",
            Os::Arch => "Arch/CachyOS",
            Os::Fedora => "Fedora",
            Os::Debian => "Debian/Ubuntu",
            Os::Suse => "openSUSE",
            Os::OtherLinux => "Linux",
            Os::Other => "unknown OS",
        }
    }

    pub fn detect() -> Self {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "linux") {
            std::fs::read_to_string("/etc/os-release")
                .map(|s| Self::from_os_release(&s))
                .unwrap_or(Os::OtherLinux)
        } else {
            Os::Other
        }
    }

    /// Classify from `/etc/os-release` contents (`ID` and `ID_LIKE`).
    pub fn from_os_release(text: &str) -> Self {
        let mut ids = Vec::new();
        for line in text.lines() {
            if let Some(v) = line
                .strip_prefix("ID=")
                .or_else(|| line.strip_prefix("ID_LIKE="))
            {
                ids.extend(
                    v.trim_matches('"')
                        .split_whitespace()
                        .map(str::to_ascii_lowercase),
                );
            }
        }
        let has = |names: &[&str]| ids.iter().any(|i| names.contains(&i.as_str()));
        if has(&["arch", "cachyos", "manjaro", "endeavouros"]) {
            Os::Arch
        } else if has(&["fedora", "rhel", "centos", "nobara"]) {
            Os::Fedora
        } else if has(&["debian", "ubuntu", "linuxmint", "pop"]) {
            Os::Debian
        } else if has(&[
            "opensuse",
            "suse",
            "sles",
            "opensuse-tumbleweed",
            "opensuse-leap",
        ]) {
            Os::Suse
        } else {
            Os::OtherLinux
        }
    }

    /// The group that owns serial devices on this distro.
    pub fn serial_group(self) -> &'static str {
        if self == Os::Arch { "uucp" } else { "dialout" }
    }

    /// Re-running the installer adds missing required tools and keeps the rest.
    fn reinstall_hint(self) -> String {
        if self == Os::Windows {
            "re-run the installer (adds only what is missing): irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex".into()
        } else {
            "re-run the installer (adds only what is missing): curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh".into()
        }
    }

    fn install_hint(self, tool: &str) -> String {
        // A portable (Developer folder) install: the installer puts every
        // required tool in place and skips what is already there.
        let required = matches!(
            tool,
            "arduino-cli" | "arduino-fwuploader" | "clangd" | "clang-format" | "clang-tidy"
        ) || (self == Os::Windows
            && matches!(tool, "clang" | "clang++" | "gcc" | "g++"));
        if required && crate::portable::get().is_some() {
            return self.reinstall_hint();
        }
        let posix_cli = "curl -fsSL https://raw.githubusercontent.com/arduino/arduino-cli/master/install.sh | BINDIR=\"$HOME/.local/bin\" sh";
        match (self, tool) {
            (Os::Windows, "arduino-cli") => "winget install ArduinoSA.CLI".into(),
            (Os::MacOs, "arduino-cli") => "brew install arduino-cli".into(),
            (Os::Arch, "arduino-cli") => {
                format!("sudo pacman -S arduino-cli   (or, without root: {posix_cli})")
            }
            (_, "arduino-cli") => posix_cli.into(),
            (Os::Windows, "clangd" | "clang-format" | "clang-tidy" | "clang" | "clang++") => {
                "winget install LLVM.LLVM".into()
            }
            (Os::MacOs, "clang-format") => "brew install clang-format".into(),
(Os::MacOs, "clangd" | "clang-tidy") => {
                "brew install llvm   (add $(brew --prefix llvm)/bin to PATH)".into()
            }
            (Os::MacOs, "clang" | "clang++" | "gcc" | "g++") => "xcode-select --install".into(),
            (Os::Arch, "clangd" | "clang-format" | "clang-tidy" | "clang" | "clang++") => {
                "sudo pacman -S clang".into()
            }
            (Os::Arch, "gcc" | "g++") => "sudo pacman -S base-devel".into(),
            (Os::Fedora, "clangd" | "clang-format" | "clang-tidy") => {
                "sudo dnf install clang-tools-extra".into()
            }
            (Os::Fedora, "gcc" | "g++") => "sudo dnf install gcc gcc-c++".into(),
            (Os::Fedora, "clang" | "clang++") => "sudo dnf install clang".into(),
            (Os::Debian, "clangd") => "sudo apt install clangd".into(),
            (Os::Debian, "clang-format") => "sudo apt install clang-format".into(),
            (Os::Debian, "clang-tidy") => "sudo apt install clang-tidy".into(),
            (Os::Debian, "gcc" | "g++") => "sudo apt install build-essential".into(),
            (Os::Debian, "clang" | "clang++") => "sudo apt install clang".into(),
            (Os::Windows, "cppcheck") => "winget install Cppcheck.Cppcheck".into(),
            (Os::MacOs, "cppcheck") => "brew install cppcheck".into(),
            (Os::Arch, "cppcheck") => "sudo pacman -S cppcheck".into(),
            (Os::Fedora, "cppcheck") => "sudo dnf install cppcheck".into(),
            (Os::Debian, "cppcheck") => "sudo apt install cppcheck".into(),
            (_, "arduino-fwuploader") => {
                "download it from https://github.com/arduino/arduino-fwuploader/releases (the installer adds it too)".into()
            }
            (Os::MacOs, "pio") => "brew install platformio   (optional)".into(),
            (_, "pio") => "python3 -m pip install --user platformio   (optional)".into(),
            (Os::MacOs, "gdb") => {
                "brew install arm-none-eabi-gdb   (for ARM boards; lldb debugs programs on this Mac)".into()
            }
            (_, "cmake" | "ninja" | "gdb" | "lldb" | "lldb-dap") | (Os::Windows, "make") => {
                "lowlvl-cli setup-cpp   (shows what is missing and asks before installing)".into()
            }
            (Os::Fedora, "make") => "sudo dnf install make".into(),
            (Os::MacOs | Os::Arch | Os::Debian, "make") => self.install_hint("gcc"),
            (_, other) => format!("install {other} with your package manager"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    pub tool: String,
    pub steps: Vec<InstallCommand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl InstallCommand {
    /// Resolve both the launcher and the nested package manager without a shell.
    pub fn resolve(
        &self,
        path: Option<&std::ffi::OsStr>,
        dirs: &[PathBuf],
    ) -> Result<(PathBuf, Vec<std::ffi::OsString>), String> {
        let find = |name: &str| {
            crate::toolchain::which_in(name, path, dirs)
                .ok_or_else(|| format!("{name} not found on PATH or in standard tool folders"))
        };
        let program = find(&self.program)?;
        let mut args: Vec<_> = self.args.iter().map(std::ffi::OsString::from).collect();
        if self.program == "sudo" {
            let manager = self.args.get(1).ok_or("missing package manager")?;
            args[1] = find(manager)?.into_os_string();
        }
        Ok((program, args))
    }
}
impl InstallPlan {
    pub fn display_command(&self) -> String {
        self.steps
            .iter()
            .map(|step| {
                std::iter::once(step.program.as_str())
                    .chain(step.args.iter().map(String::as_str))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\nthen ")
    }
}

/// Return an argument-array install command for common packages. Unknown or
/// archive-only dependencies remain manual so the Doctor never guesses.
pub fn install_plan(os: Os, tool: &str) -> Option<InstallPlan> {
    if tool == "cores" {
        return Some(InstallPlan {
            tool: "Arduino cores".into(),
            steps: vec![
                InstallCommand {
                    program: "arduino-cli".into(),
                    args: vec!["core".into(), "update-index".into()],
                },
                InstallCommand {
                    program: "arduino-cli".into(),
                    args: vec!["core".into(), "install".into(), "arduino:avr".into()],
                },
            ],
        });
    }
    let (package, winget) = match tool {
        "arduino-cli" => ("arduino-cli", Some("ArduinoSA.CLI")),
        "clangd" | "clang-format" | "clang-tidy" | "clang" | "clang++" => {
            ("clang", Some("LLVM.LLVM"))
        }
        "gcc" | "g++" => ("gcc", None),
        "cppcheck" => ("cppcheck", Some("Cppcheck.Cppcheck")),
        "gdb" => ("gdb", None),
        _ => return None,
    };
    let package = match (os, tool) {
        (Os::MacOs, "clang-format") => "clang-format",
        (Os::MacOs, "clang-tidy" | "clangd") => "llvm",
        (Os::Debian, "clang-format" | "clang-tidy" | "clangd" | "g++") => tool,
        (Os::Fedora, "clang-format" | "clang-tidy" | "clangd") => "clang-tools-extra",
        (Os::Fedora, "g++") => "gcc-c++",
        (Os::Debian | Os::Fedora, "arduino-cli") => return None,
        _ => package,
    };
    let (program, args) = match os {
        Os::Windows => {
            let id = winget?;
            (
                "winget",
                vec![
                    "install".into(),
                    "--exact".into(),
                    "--id".into(),
                    id.into(),
                    "--accept-source-agreements".into(),
                    "--accept-package-agreements".into(),
                ],
            )
        }
        Os::MacOs if tool == "clang" || tool == "clang++" || tool == "gcc" || tool == "g++" => {
            return None;
        }
        Os::MacOs => ("brew", vec!["install".into(), package.into()]),
        Os::Arch => (
            "sudo",
            vec![
                "-n".into(),
                "pacman".into(),
                "-S".into(),
                "--needed".into(),
                "--noconfirm".into(),
                package.into(),
            ],
        ),
        Os::Fedora => (
            "sudo",
            vec![
                "-n".into(),
                "dnf".into(),
                "install".into(),
                "-y".into(),
                package.into(),
            ],
        ),
        Os::Debian => (
            "sudo",
            vec![
                "-n".into(),
                "apt-get".into(),
                "install".into(),
                "-y".into(),
                package.into(),
            ],
        ),
        Os::Suse => (
            "sudo",
            vec![
                "-n".into(),
                "zypper".into(),
                "--non-interactive".into(),
                "install".into(),
                package.into(),
            ],
        ),
        Os::OtherLinux | Os::Other => return None,
    };
    Some(InstallPlan {
        tool: tool.into(),
        steps: vec![InstallCommand {
            program: program.into(),
            args,
        }],
    })
}

/// Arduino's tools answer `arduino-cli  Version: 1.6.1 Commit: 5c6e1a4 Date: …`;
/// keep `arduino-cli 1.6.1` so the line fits. Other version lines are unchanged.
fn tidy_version(line: &str) -> String {
    match line.split_once(" Version: ") {
        Some((name, rest)) => {
            let ver = rest.split_whitespace().next().unwrap_or("");
            format!("{} {ver}", name.trim()).trim().to_string()
        }
        None => line.to_string(),
    }
}

/// Inputs for [`run`]. Everything has a sensible default.
#[derive(Debug, Clone, Default)]
pub struct DoctorOptions {
    pub paths: Option<AppPaths>,
    pub version: String,
    pub target: String,
}

/// Clicks only reach lowlvl-cli while it captures the mouse; with capture
/// off, the terminal treats every click as a text selection.
pub fn mouse_check(enabled: bool) -> Check {
    let (status, detail, fix) = if enabled {
        (
            Status::Ok,
            if cfg!(windows) {
                "on: mouse input enabled and Quick Edit off while lowlvl-cli runs".to_string()
            } else {
                "on: clicks, drags and the wheel reach lowlvl-cli (SGR 1006 reporting)".to_string()
            },
            None,
        )
    } else {
        (
            Status::Warn,
            "off: clicks select terminal text instead of pressing buttons".to_string(),
            Some(
                "Preferences > Application > Mouse clicks, or mouse_enabled = true in config.toml; run lowlvl-cli --debug-mouse to test"
                    .to_string(),
            ),
        )
    };
    Check {
        id: "mouse".into(),
        title: "Mouse capture".into(),
        status,
        detail,
        fix,
    }
}

pub async fn run(opts: &DoctorOptions) -> DoctorReport {
    let os = Os::detect();
    let mut checks = Vec::new();
    let mut push = |id: &str, title: &str, status: Status, detail: String, fix: Option<String>| {
        debug_assert!(
            status == Status::Ok || fix.is_some(),
            "{id}: every row that is not OK names a next step"
        );
        checks.push(Check {
            id: id.into(),
            title: title.into(),
            status,
            detail,
            fix,
        });
    };

    // --- configuration --------------------------------------------------
    let mut config = Config::default();
    match &opts.paths {
        Some(p) => {
            let loaded = Config::load(&p.config_file());
            config = loaded.config;
            if loaded.warnings.is_empty() {
                let what = if loaded.existed {
                    "loaded"
                } else {
                    "not created yet (defaults)"
                };
                push(
                    "config",
                    "Config file",
                    Status::Ok,
                    format!("{} — {what}", p.config_file().display()),
                    None,
                );
            } else {
                push(
                    "config",
                    "Config file",
                    Status::Warn,
                    loaded.warnings.join("; "),
                    Some(format!("edit or delete {}", p.config_file().display())),
                );
            }
            let m = mouse_check(config.mouse_enabled);
            push(&m.id, &m.title, m.status, m.detail, m.fix);
            let reg = ThemeRegistry::load(Some(&p.themes_dir()));
            let (theme, missing) = reg.resolve(&config.theme);
            if reg.warnings.is_empty() && missing.is_none() {
                push(
                    "themes",
                    "Themes",
                    Status::Ok,
                    format!("{} available, active: {}", reg.themes().len(), theme.name),
                    None,
                );
            } else {
                let mut w = reg.warnings.clone();
                w.extend(missing);
                push(
                    "themes",
                    "Themes",
                    Status::Warn,
                    w.join("; "),
                    Some(format!(
                        "fix or remove files in {}",
                        p.themes_dir().display()
                    )),
                );
            }
        }
        None => push(
            "config",
            "Config file",
            Status::Fail,
            "could not determine a config directory".into(),
            Some(if os == Os::Windows {
                "setx LOWLVL_CONFIG_DIR \"%USERPROFILE%\\lowlvl-cli\"   then open a new terminal"
                    .into()
            } else {
                "export LOWLVL_CONFIG_DIR=\"$HOME/.config/lowlvl-cli\"".into()
            }),
        ),
    }

    // --- terminal ---------------------------------------------------------
    let env = |k: &str| std::env::var(k).ok();
    let depth = ColorDepth::detect(env);
    let term = env("TERM")
        .or_else(|| env("WT_SESSION").map(|_| "Windows Terminal".into()))
        .unwrap_or_else(|| "unknown".into());
    push(
        "terminal",
        "Terminal",
        if depth == ColorDepth::Ansi16 { Status::Info } else { Status::Ok },
        format!("{term}, {} colors", depth.label()),
        (depth == ColorDepth::Ansi16).then(|| "lowlvl-cli --theme terminal-native   (or set COLORTERM=truecolor if your terminal supports it)".into()),
    );

    // --- toolchains -----------------------------------------------------
    let overrides: BTreeMap<String, PathBuf> = [
        ("arduino-cli", &config.tools.arduino_cli),
        ("clangd", &config.tools.clangd),
        ("clang-format", &config.tools.clang_format),
        ("pio", &config.tools.pio),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| (k.to_string(), PathBuf::from(v)))
    .collect();
    let toolchains = detect(&DetectOptions {
        overrides,
        probe_versions: true,
        ..Default::default()
    })
    .await;

    for spec in TOOLS {
        let (required, important) = match spec.id {
            "arduino-cli" => (true, true),
            // installed by the installers; without them their features are off
            "clangd" | "clang-format" | "arduino-fwuploader" => (false, true),
            _ => (false, false),
        };
        match toolchains.get(spec.id) {
            Some(t) => push(
                spec.id,
                spec.id,
                Status::Ok,
                format!(
                    "{} ({})",
                    t.version
                        .as_deref()
                        .map_or_else(|| "version unknown".into(), tidy_version),
                    t.path.display()
                ),
                None,
            ),
            None if matches!(spec.id, "clang" | "clang++" | "gcc" | "g++" | "zig") => {}
            None => push(
                spec.id,
                spec.id,
                if required {
                    Status::Fail
                } else if important {
                    Status::Warn
                } else {
                    Status::Info
                },
                format!("not found — {}", spec.purpose),
                Some(os.install_hint(spec.id)),
            ),
        }
    }
    let has_host = ["clang", "gcc", "zig"]
        .iter()
        .any(|t| toolchains.get(t).is_some());
    if !has_host {
        let fix = if os == Os::Windows && crate::portable::get().is_some() {
            os.reinstall_hint()
        } else if os == Os::Windows {
            "winget install LLVM.LLVM   (or MSYS2 MinGW: https://www.msys2.org/)".to_string()
        } else {
            os.install_hint("gcc")
        };
        push(
            "host-cc",
            "Host C/C++ compiler",
            Status::Warn,
            "none found — needed to compile & run plain C/C++".into(),
            Some(fix),
        );
    }
    if os == Os::Windows {
        match &toolchains.msvc {
            Some(p) => push(
                "msvc",
                "MSVC",
                Status::Ok,
                format!("Visual Studio C++ found at {}", p.display()),
                None,
            ),
            None => push(
                "msvc",
                "MSVC",
                Status::Info,
                "not found (optional)".into(),
                Some("winget install Microsoft.VisualStudio.2022.BuildTools   (optional; only for MSVC projects)".into()),
            ),
        }
    }
    if toolchains.embedded.is_empty() {
        push(
            "embedded",
            "Embedded toolchains",
            Status::Info,
            "none installed yet".into(),
            Some(
                "arduino-cli core install arduino:avr   (or pick your board in the Boards Manager)"
                    .into(),
            ),
        );
    } else {
        let list: Vec<String> = toolchains
            .embedded
            .iter()
            .map(|e| format!("{}gcc {}", e.prefix, e.version))
            .collect();
        push(
            "embedded",
            "Embedded toolchains",
            Status::Ok,
            list.join(", "),
            None,
        );
    }

    // --- arduino-cli cores ----------------------------------------------
    if let Some(cli) = toolchains.path("arduino-cli") {
        let cli = ArduinoCli::new(cli);
        match cli.core_list().await {
            // none yet is normal until a board is chosen (like the toolchains)
            Ok(cores) if cores.is_empty() => push(
                "cores",
                "Arduino cores",
                Status::Info,
                "none installed yet (Boards Manager installs them)".into(),
                Some(
                    "arduino-cli core update-index && arduino-cli core install arduino:avr".into(),
                ),
            ),
            Ok(cores) => {
                let list: Vec<String> = cores
                    .iter()
                    .map(|c| format!("{}@{}", c.id, c.installed))
                    .collect();
                push("cores", "Arduino cores", Status::Ok, list.join(", "), None);
            }
            Err(e) => push(
                "cores",
                "Arduino cores",
                Status::Warn,
                e.to_string(),
                Some("arduino-cli core update-index".into()),
            ),
        }
    }

    // --- serial ports & permissions -------------------------------------
    let ports = match list_ports() {
        Ok(p) => p,
        Err(e) => {
            push(
                "ports",
                "Serial ports",
                Status::Warn,
                format!("enumeration failed: {e}"),
                driver_hint(os),
            );
            Vec::new()
        }
    };
    if ports.is_empty() {
        push(
            "ports",
            "Serial ports",
            Status::Info,
            "no serial ports detected (board unplugged?)".into(),
            driver_hint(os),
        );
    } else {
        let list: Vec<String> = ports.iter().map(PortInfo::describe).collect();
        push("ports", "Serial ports", Status::Ok, list.join("; "), None);
    }
    if matches!(os, Os::Arch | Os::Fedora | Os::Debian | Os::OtherLinux) {
        linux_checks(os, &ports, &mut push).await;
    }

    DoctorReport {
        version: opts.version.clone(),
        target: opts.target.clone(),
        os,
        checks,
        toolchains,
        ports,
    }
}

fn driver_hint(os: Os) -> Option<String> {
    match os {
        Os::Windows => Some("plug in the board, then: Get-PnpDevice -Class Ports   (CH340/CP210x clones may need a vendor driver)".into()),
        Os::MacOs => Some("plug in the board, then: ls /dev/cu.*   (CH340 clones need macOS 11+ or the WCH driver)".into()),
        _ => Some("plug in the board, then: sudo dmesg | tail".into()),
    }
}

async fn linux_checks(
    os: Os,
    ports: &[PortInfo],
    push: &mut impl FnMut(&str, &str, Status, String, Option<String>),
) {
    let group = os.serial_group();
    let groups = user_groups().await;
    match &groups {
        Some(g) if g.iter().any(|x| x == group) => {
            push(
                "serial-group",
                "Serial permissions",
                Status::Ok,
                format!("user is in '{group}'"),
                None,
            );
        }
        Some(_)
            if account_groups()
                .await
                .is_some_and(|g| g.iter().any(|x| x == group)) =>
        {
            push(
                "serial-group",
                "Serial permissions",
                Status::Info,
                format!("added to '{group}', but not active in this session yet"),
                Some(format!(
                    "log out and back in once, or for this terminal: newgrp {group}"
                )),
            );
        }
        Some(_) => push(
            "serial-group",
            "Serial permissions",
            Status::Warn,
            format!(
                "user is not in the '{group}' group; uploads will fail with 'Permission denied'"
            ),
            Some(format!(
                "sudo usermod -aG {group} \"$USER\"   then log out and back in\n\
                 or install 60-lowlvl-arduino.rules (in the release archive) into /etc/udev/rules.d/ and run: sudo udevadm control --reload-rules"
            )),
        ),
        None => push(
            "serial-group",
            "Serial permissions",
            Status::Info,
            "could not determine group membership".into(),
            Some(format!("id -Gn   (the list should contain '{group}')")),
        ),
    }
    // the udev rules set ID_MM_DEVICE_IGNORE for known boards
    let rules_installed = [
        "/etc/udev/rules.d/60-lowlvl-arduino.rules",
        "/usr/lib/udev/rules.d/60-lowlvl-arduino.rules",
        "/lib/udev/rules.d/60-lowlvl-arduino.rules",
    ]
    .iter()
    .any(|p| std::path::Path::new(p).is_file());
    for (proc_name, why, fix) in [
        (
            "ModemManager",
            "may grab freshly plugged boards for ~10 s and break uploads",
            "sudo systemctl disable --now ModemManager   (or install 60-lowlvl-arduino.rules, which sets ID_MM_DEVICE_IGNORE)",
        ),
        (
            "brltty",
            "claims CH340 adapters on Ubuntu so /dev/ttyUSB0 never appears",
            "sudo apt remove brltty",
        ),
    ] {
        if process_running(proc_name) {
            if proc_name == "ModemManager" && rules_installed {
                push(
                    "modemmanager",
                    proc_name,
                    Status::Ok,
                    "running; 60-lowlvl-arduino.rules keeps it away from boards".into(),
                    None,
                );
                continue;
            }
            push(
                &proc_name.to_ascii_lowercase(),
                proc_name,
                Status::Warn,
                format!("running — {why}"),
                Some(fix.into()),
            );
        }
    }
    let _ = ports;
}

/// Groups of the current user via `/usr/bin/id -Gn` (no libc calls needed).
/// Groups of this login session (`id -Gn`), or with `user`, the groups the
/// account has in the group database: a fresh `usermod -aG` shows up there
/// before the next login.
async fn user_groups_of(user: Option<&str>) -> Option<Vec<String>> {
    for id in ["/usr/bin/id", "/bin/id"] {
        if std::path::Path::new(id).is_file() {
            let mut cmd = ToolCommand::new(id).arg("-Gn");
            if let Some(u) = user {
                cmd = cmd.arg(u);
            }
            let out = cmd.timeout(Duration::from_secs(3)).run().await.ok()?;
            return out.success().then(|| {
                out.stdout_lossy()
                    .split_whitespace()
                    .map(str::to_string)
                    .collect()
            });
        }
    }
    None
}

async fn user_groups() -> Option<Vec<String>> {
    user_groups_of(None).await
}

/// The account's groups in the database (see [`user_groups_of`]).
async fn account_groups() -> Option<Vec<String>> {
    let user = std::env::var("USER").ok().filter(|u| {
        !u.is_empty()
            && u.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })?;
    user_groups_of(Some(&user)).await
}

/// Is a process with this exact `comm` name running? (Linux `/proc` scan.)
fn process_running(name: &str) -> bool {
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return false;
    };
    rd.filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        })
        .take(65_536)
        .any(|e| std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == name))
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct InstallManifest {
    #[serde(default)]
    pub dependencies: BTreeMap<String, InstallRecord>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct InstallRecord {
    #[serde(default)]
    pub files: Vec<PathBuf>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub shared_groups: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UninstallReport {
    pub removed: Vec<PathBuf>,
    pub shared_with: Vec<String>,
}

pub fn shared_dependents(manifest: &InstallManifest, target: &str) -> Vec<String> {
    let Some(record) = manifest.dependencies.get(target) else {
        return Vec::new();
    };
    let files: BTreeSet<_> = record.files.iter().collect();
    let groups: BTreeSet<_> = record.shared_groups.iter().collect();
    manifest
        .dependencies
        .iter()
        .filter(|(id, other)| {
            id.as_str() != target
                && (other.depends_on.iter().any(|dep| dep == target)
                    || other.files.iter().any(|file| files.contains(file))
                    || other
                        .shared_groups
                        .iter()
                        .any(|group| groups.contains(group)))
        })
        .map(|(id, _)| id.clone())
        .collect()
}

pub fn install_manifest_path(root: &Path) -> PathBuf {
    root.join("config").join("installed-manifest.toml")
}

pub fn load_install_manifest(root: &Path) -> std::io::Result<InstallManifest> {
    let path = install_manifest_path(root);
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(std::io::Error::other),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(InstallManifest::default())
        }
        Err(error) => Err(error),
    }
}

/// Remove only manifest-owned files within the portable root. Shared entries
/// require explicit confirmation; protected user-data directories are never
/// traversed or removed.
pub fn uninstall_managed(
    root: &Path,
    manifest_path: &Path,
    manifest: &mut InstallManifest,
    target: &str,
    confirm_shared: bool,
) -> std::io::Result<UninstallReport> {
    let root = root.canonicalize()?;
    let expected_config = root.join("config").canonicalize()?;
    let manifest_parent = manifest_path
        .parent()
        .ok_or_else(|| std::io::Error::other("manifest has no parent directory"))?
        .canonicalize()?;
    if manifest_parent != expected_config
        || manifest_path.file_name().and_then(|n| n.to_str()) != Some("installed-manifest.toml")
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "manifest must be config/installed-manifest.toml inside the portable root",
        ));
    }
    let Some(record) = manifest.dependencies.get(target).cloned() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("dependency '{target}' is not tracked"),
        ));
    };
    let shared_with = shared_dependents(manifest, target);
    if !shared_with.is_empty() && !confirm_shared {
        return Ok(UninstallReport {
            removed: Vec::new(),
            shared_with,
        });
    }

    let retained_files: BTreeSet<PathBuf> = manifest
        .dependencies
        .iter()
        .filter(|(id, _)| id.as_str() != target)
        .flat_map(|(_, item)| item.files.iter().cloned())
        .collect();
    let mut report = UninstallReport {
        removed: Vec::new(),
        shared_with,
    };
    for relative in record.files {
        if !is_safe_manifest_path(&relative) || retained_files.contains(&relative) {
            continue;
        }
        let path = root.join(&relative);
        let Some(parent) = path.parent() else {
            continue;
        };
        let Ok(parent) = parent.canonicalize() else {
            continue;
        };
        if !parent.starts_with(&root) {
            continue;
        }
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_dir() => {
                std::fs::remove_dir_all(&path)?;
                report.removed.push(relative.clone());
            }
            Ok(_) => {
                std::fs::remove_file(&path)?;
                report.removed.push(relative.clone());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut dir = parent.as_path();
        while dir != root {
            let Ok(relative_dir) = dir.strip_prefix(&root) else {
                break;
            };
            if !is_safe_manifest_path(relative_dir) || std::fs::remove_dir(dir).is_err() {
                break;
            }
            dir = dir.parent().unwrap_or(&root);
        }
    }
    manifest.dependencies.remove(target);
    let parent = manifest_path
        .parent()
        .ok_or_else(|| std::io::Error::other("manifest has no parent directory"))?;
    std::fs::create_dir_all(parent)?;
    let serialized = toml::to_string(manifest).map_err(std::io::Error::other)?;
    let temp = tempfile::NamedTempFile::new_in(parent)?;
    std::fs::write(temp.path(), serialized)?;
    temp.persist(manifest_path).map_err(|error| error.error)?;
    Ok(report)
}

fn is_safe_manifest_path(path: &Path) -> bool {
    if path.is_absolute()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return false;
    }
    !matches!(
        path.components()
            .next()
            .and_then(|c| c.as_os_str().to_str()),
        Some("config" | "themes" | "sketches")
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn mouse_capture_check_explains_text_selection() {
        let on = super::mouse_check(true);
        assert_eq!((on.id.as_str(), on.status), ("mouse", Status::Ok));
        assert!(on.fix.is_none());
        let off = super::mouse_check(false);
        assert_eq!(off.status, Status::Warn);
        assert!(off.detail.contains("select terminal text"));
        assert!(off.fix.unwrap().contains("--debug-mouse"));
    }

    use super::*;

    #[test]
    fn arduino_version_lines_are_shortened() {
        assert_eq!(
            tidy_version("arduino-cli  Version: 1.6.1 Commit: 5c6e1a4 Date: 2026-01-01"),
            "arduino-cli 1.6.1"
        );
        assert_eq!(
            tidy_version("Apple clang version 21.0.0 (clang-2100.5.3.3)"),
            "Apple clang version 21.0.0 (clang-2100.5.3.3)"
        );
    }

    #[test]
    fn os_release_parsing() {
        assert_eq!(
            Os::from_os_release("NAME=\"CachyOS Linux\"\nID=cachyos\nID_LIKE=arch\n"),
            Os::Arch
        );
        assert_eq!(
            Os::from_os_release("ID=fedora\nVERSION_ID=41\n"),
            Os::Fedora
        );
        assert_eq!(
            Os::from_os_release("ID=ubuntu\nID_LIKE=debian\n"),
            Os::Debian
        );
        assert_eq!(
            Os::from_os_release("ID=pop\nID_LIKE=\"ubuntu debian\"\n"),
            Os::Debian
        );
        assert_eq!(Os::from_os_release("ID=nixos\n"), Os::OtherLinux);
        assert_eq!(Os::Arch.serial_group(), "uucp");
        assert_eq!(Os::Debian.serial_group(), "dialout");
    }

    #[tokio::test]
    async fn every_row_that_is_not_ok_names_a_next_step() {
        let dir = tempfile::tempdir().unwrap();
        for paths in [
            None,
            Some(AppPaths {
                config_dir: dir.path().into(),
                cache_dir: dir.path().into(),
                portable_root: None,
            }),
        ] {
            let report = run(&DoctorOptions {
                paths,
                version: "0".into(),
                target: "test".into(),
            })
            .await;
            for c in &report.checks {
                assert!(
                    c.status == Status::Ok
                        || c.fix.as_deref().is_some_and(|f| !f.trim().is_empty()),
                    "{}: {}",
                    c.id,
                    c.detail
                );
            }
        }
    }

    #[test]
    fn install_hints_are_non_empty() {
        for os in [
            Os::Windows,
            Os::MacOs,
            Os::Arch,
            Os::Fedora,
            Os::Debian,
            Os::OtherLinux,
        ] {
            for t in TOOLS {
                assert!(!os.install_hint(t.id).is_empty());
            }
        }
        assert!(
            Os::Debian.install_hint("arduino-cli").contains("BINDIR"),
            "non-root install offered"
        );
    }

    #[test]
    fn resolves_installers_in_isolated_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = [tmp.path().join("folder with spaces")];
        std::fs::create_dir(&dirs[0]).unwrap();
        for name in [
            "brew",
            "sudo",
            "apt-get",
            "dnf",
            "pacman",
            "winget",
            "arduino-cli",
        ] {
            let dest = dirs[0].join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            std::fs::write(&dest, b"mock").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        for os in [Os::MacOs, Os::Debian, Os::Arch, Os::Fedora, Os::Windows] {
            let plan = install_plan(os, "clang-format").unwrap();
            let step = &plan.steps[0];
            assert!(step.resolve(None, &[]).is_err());
            let (program, args) = step.resolve(None, &dirs).unwrap();
            assert!(program.starts_with(&dirs[0]));
            if step.program == "sudo" {
                assert!(Path::new(&args[1]).starts_with(&dirs[0]));
            }
        }
    }
    #[test]
    fn platform_packages() {
        for (os, tool, pkg) in [
            (Os::MacOs, "clang-format", "clang-format"),
            (Os::MacOs, "clang-tidy", "llvm"),
            (Os::Fedora, "g++", "gcc-c++"),
            (Os::Debian, "clangd", "clangd"),
            (Os::Arch, "clang-format", "clang"),
            (Os::Windows, "clang-format", "LLVM.LLVM"),
        ] {
            assert!(
                install_plan(os, tool).unwrap().steps[0]
                    .args
                    .iter()
                    .any(|s| s == pkg)
            );
        }
    }
    #[test]
    fn install_plans_use_fixed_argument_arrays_and_explicit_privilege() {
        let linux = install_plan(Os::Arch, "cppcheck").unwrap();
        assert_eq!(linux.steps[0].program, "sudo");
        assert_eq!(linux.steps[0].args.first().map(String::as_str), Some("-n"));
        assert!(linux.display_command().contains("pacman"));
        assert!(install_plan(Os::OtherLinux, "cppcheck").is_none());
        assert!(install_plan(Os::Windows, "unknown-tool").is_none());
        assert_eq!(install_plan(Os::MacOs, "cores").unwrap().steps.len(), 2);
    }

    #[test]
    fn shared_dependency_requires_confirmation_before_removal() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let file = root.join("tools/llvm/bin/clang-format");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "tool").unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        let manifest_path = root.join("config/installed-manifest.toml");
        let mut manifest = InstallManifest {
            dependencies: BTreeMap::from([
                (
                    "clang-format".into(),
                    InstallRecord {
                        files: vec!["tools/llvm/bin/clang-format".into()],
                        shared_groups: vec!["llvm".into()],
                        ..InstallRecord::default()
                    },
                ),
                (
                    "clang-tidy".into(),
                    InstallRecord {
                        shared_groups: vec!["llvm".into()],
                        ..InstallRecord::default()
                    },
                ),
            ]),
        };
        let report =
            uninstall_managed(root, &manifest_path, &mut manifest, "clang-format", false).unwrap();
        assert_eq!(report.shared_with, vec!["clang-tidy"]);
        assert!(report.removed.is_empty());
        assert!(file.exists());
        assert!(manifest.dependencies.contains_key("clang-format"));
    }

    #[test]
    fn installer_manifest_schema_deserializes_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("config")).unwrap();
        let manifest_path = install_manifest_path(root);
        std::fs::write(
            &manifest_path,
            r#"
[dependencies."arduino-cli"]
files = ["bin/arduino-cli.exe"]
depends_on = []
shared_groups = []

[dependencies."arduino-fwuploader"]
files = ["bin/arduino-fwuploader.exe"]
depends_on = ["arduino-cli"]
shared_groups = []

[dependencies."clang++"]
files = ["tools/mingw64"]
depends_on = []
shared_groups = ["winlibs"]
"#,
        )
        .unwrap();

        let manifest = load_install_manifest(root).unwrap();
        assert_eq!(
            manifest.dependencies["arduino-cli"].files,
            vec![PathBuf::from("bin/arduino-cli.exe")]
        );
        assert_eq!(
            manifest.dependencies["arduino-fwuploader"].depends_on,
            vec!["arduino-cli"]
        );
        assert_eq!(
            manifest.dependencies["clang++"].shared_groups,
            vec!["winlibs"]
        );
    }

    #[test]
    fn uninstall_removes_only_owned_files_and_preserves_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(root.join("themes")).unwrap();
        std::fs::create_dir_all(root.join("sketches/project")).unwrap();
        std::fs::create_dir_all(root.join("tools/old/bin")).unwrap();
        std::fs::write(root.join("config/config.toml"), "user config").unwrap();
        std::fs::write(root.join("themes/custom.toml"), "user theme").unwrap();
        std::fs::write(root.join("sketches/project/main.cpp"), "user sketch").unwrap();
        std::fs::write(root.join("tools/old/bin/tool"), "managed").unwrap();
        let manifest_path = root.join("config/installed-manifest.toml");
        let mut manifest = InstallManifest {
            dependencies: BTreeMap::from([(
                "old-tool".into(),
                InstallRecord {
                    files: vec![
                        "tools/old".into(),
                        "config/config.toml".into(),
                        "themes/custom.toml".into(),
                        "sketches/project/main.cpp".into(),
                        "../outside".into(),
                    ],
                    ..InstallRecord::default()
                },
            )]),
        };
        std::fs::write(&manifest_path, toml::to_string(&manifest).unwrap()).unwrap();
        let report =
            uninstall_managed(root, &manifest_path, &mut manifest, "old-tool", false).unwrap();
        assert_eq!(report.removed, vec![PathBuf::from("tools/old")]);
        assert!(!root.join("tools/old/bin/tool").exists());
        assert!(root.join("config/config.toml").exists());
        assert!(root.join("themes/custom.toml").exists());
        assert!(root.join("sketches/project/main.cpp").exists());
        assert!(!root.join("tools/old").exists());
        assert!(!manifest.dependencies.contains_key("old-tool"));
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_never_follows_a_symlink_out_of_the_root() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("keep.txt"), "not ours").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(root.join("tools")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("tools/link")).unwrap();
        let manifest_path = root.join("config/installed-manifest.toml");
        let mut manifest = InstallManifest {
            dependencies: BTreeMap::from([(
                "tool".into(),
                InstallRecord {
                    files: vec!["tools/link/keep.txt".into(), "tools/link".into()],
                    ..InstallRecord::default()
                },
            )]),
        };
        std::fs::write(&manifest_path, toml::to_string(&manifest).unwrap()).unwrap();
        let report = uninstall_managed(root, &manifest_path, &mut manifest, "tool", false).unwrap();
        // the file behind the link is untouched; only the link itself goes
        assert!(outside.path().join("keep.txt").exists());
        assert_eq!(report.removed, vec![PathBuf::from("tools/link")]);
        assert!(std::fs::symlink_metadata(root.join("tools/link")).is_err());
    }

    #[test]
    fn report_rendering() {
        let r = DoctorReport {
            version: "0.1.0".into(),
            target: "x".into(),
            os: Os::MacOs,
            checks: vec![
                Check {
                    id: "a".into(),
                    title: "A".into(),
                    status: Status::Ok,
                    detail: "fine".into(),
                    fix: None,
                },
                Check {
                    id: "b".into(),
                    title: "B".into(),
                    status: Status::Warn,
                    detail: "meh".into(),
                    fix: Some("do x\ndo y".into()),
                },
            ],
            toolchains: Toolchains::default(),
            ports: vec![],
        };
        assert_eq!(r.worst(), Status::Warn);
        let text = r.render_text();
        assert!(text.contains("[WARN] B"));
        assert!(text.contains("↳ do y"));
        assert!(text.contains("1 ok, 1 warnings, 0 failures"));
        assert!(
            serde_json::to_string(&r)
                .unwrap()
                .contains("\"status\":\"warn\"")
        );
    }
}
