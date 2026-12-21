// SPDX-License-Identifier: Apache-2.0
//! Project modes: Arduino sketch, native C/C++ or RTOS firmware.
//!
//! The mode is stored in `lowlvl.toml` (`[project] mode = "rtos"`,
//! `rtos = "zephyr"`) and otherwise inferred from the files in the
//! project: `CMakeLists.txt` → C/C++, `prj.conf` / `west.yml` → Zephyr,
//! `FreeRTOSConfig.h` → FreeRTOS, `*.ino` → Arduino.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProjectMode {
    #[default]
    Arduino,
    Cpp,
    Rtos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RtosKind {
    Freertos,
    Zephyr,
    Qnx,
    Vxworks,
}

impl RtosKind {
    pub const ALL: [RtosKind; 4] = [Self::Freertos, Self::Zephyr, Self::Qnx, Self::Vxworks];

    pub fn label(self) -> &'static str {
        match self {
            Self::Freertos => "FreeRTOS",
            Self::Zephyr => "Zephyr",
            Self::Qnx => "QNX OS 8.0",
            Self::Vxworks => "VxWorks SDK",
        }
    }

    /// Short name for badges and filters.
    pub fn short(self) -> &'static str {
        match self {
            Self::Freertos => "FreeRTOS",
            Self::Zephyr => "Zephyr",
            Self::Qnx => "QNX",
            Self::Vxworks => "VxWorks",
        }
    }

    /// The id used in `lowlvl.toml` and the board catalog.
    pub fn id(self) -> &'static str {
        match self {
            Self::Freertos => "freertos",
            Self::Zephyr => "zephyr",
            Self::Qnx => "qnx",
            Self::Vxworks => "vxworks",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.id().eq_ignore_ascii_case(id.trim()))
    }

    pub fn license(self) -> &'static str {
        match self {
            Self::Freertos => "MIT",
            Self::Zephyr => "Apache-2.0",
            Self::Qnx => "QNX Everywhere: free for non-commercial use",
            Self::Vxworks => "VxWorks SDK: free non-commercial licence (NCLA)",
        }
    }

    /// Proprietary systems are never downloaded by lowlvl-cli: the user
    /// gets them from the vendor and lowlvl-cli links the SDK.
    pub fn redistributable(self) -> bool {
        matches!(self, Self::Freertos | Self::Zephyr)
    }

    /// Needs an MMU (application processor or emulator), not an MCU.
    pub fn needs_mmu(self) -> bool {
        matches!(self, Self::Qnx | Self::Vxworks)
    }
}

/// How firmware reaches the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Transport {
    /// Serial / USB bootloader (arduino-cli, esptool, `west flash`).
    #[default]
    Usb,
    /// SWD / JTAG probe through probe-rs, OpenOCD or pyOCD.
    Probe,
    /// Copy and run over SSH (QNX, VxWorks, Linux SBCs).
    Ssh,
    /// QEMU or a native simulator on this computer.
    Sim,
}

impl Transport {
    pub const ALL: [Transport; 4] = [Self::Usb, Self::Probe, Self::Ssh, Self::Sim];
    pub fn label(self) -> &'static str {
        match self {
            Self::Usb => "USB Bootloader",
            Self::Probe => "SWD/JTAG Probe (probe-rs / OpenOCD / pyOCD)",
            Self::Ssh => "SSH Target (QNX / VxWorks / Linux)",
            Self::Sim => "QEMU / Native Simulator",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Usb => "usb",
            Self::Probe => "probe",
            Self::Ssh => "ssh",
            Self::Sim => "sim",
        }
    }
}

/// What a project is, as shown on the Code Studio badge.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModeInfo {
    pub mode: ProjectMode,
    pub rtos: Option<RtosKind>,
    /// `c17`, `c++20`, …
    pub std: Option<String>,
    /// Built with CMake (`CMakeLists.txt`).
    pub cmake: bool,
    /// Board / BSP / simulator target (`xiao_esp32c6`, `native_sim`, …).
    pub target: Option<String>,
    /// Inferred from files rather than set in `lowlvl.toml`.
    pub inferred: bool,
}

impl ModeInfo {
    /// `Mode: Arduino`, `Mode: C++20 · CMake`, `Mode: Zephyr · xiao_esp32c6`.
    pub fn badge(&self) -> String {
        let body = match self.mode {
            ProjectMode::Arduino => "Arduino".to_string(),
            ProjectMode::Cpp => {
                let std = self
                    .std
                    .as_deref()
                    .map_or_else(|| "C/C++".to_string(), pretty_std);
                if self.cmake {
                    format!("{std} · CMake")
                } else {
                    std
                }
            }
            ProjectMode::Rtos => {
                let os = self.rtos.map_or("RTOS", RtosKind::short);
                match &self.target {
                    Some(t) => {
                        // `xiao_esp32c6/esp32c6/hpcore` → `xiao_esp32c6`
                        let short = t.split(['/', '@']).next().unwrap_or(t);
                        format!("{os} · {short}")
                    }
                    None => os.to_string(),
                }
            }
        };
        format!("Mode: {body}")
    }

    /// Run and Debug work without a USB board: native programs, simulators.
    pub fn runs_without_board(&self) -> bool {
        match self.mode {
            ProjectMode::Arduino => false,
            ProjectMode::Cpp => true,
            ProjectMode::Rtos => self.target.as_deref().is_some_and(is_simulator_target),
        }
    }
}

/// Targets that run on this computer.
pub fn is_simulator_target(t: &str) -> bool {
    let t = t.to_ascii_lowercase();
    t.starts_with("native_sim")
        || t.starts_with("native_posix")
        || t.starts_with("qemu")
        || t == "posix"
        || t == "win32"
        || t == "host"
        || t.contains("simulator")
}

/// `c++20` → `C++20`, `gnu17` → `GNU17`, `c17` → `C17`.
pub fn pretty_std(s: &str) -> String {
    s.to_ascii_uppercase()
}

/// Infer the mode from the files in `root`. `manifest` values win.
pub fn infer(root: &Path) -> ModeInfo {
    let has = |name: &str| root.join(name).is_file();
    let any_ext = |ext: &str| {
        std::fs::read_dir(root).ok().is_some_and(|d| {
            d.flatten().any(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case(ext))
            })
        })
    };
    let freertos = has("FreeRTOSConfig.h")
        || has("include/FreeRTOSConfig.h")
        || has("src/FreeRTOSConfig.h")
        || has("config/FreeRTOSConfig.h");
    let zephyr = has("prj.conf") || has("west.yml");
    let cmake = has("CMakeLists.txt");
    let mut info = ModeInfo {
        inferred: true,
        cmake,
        ..ModeInfo::default()
    };
    if zephyr {
        info.mode = ProjectMode::Rtos;
        info.rtos = Some(RtosKind::Zephyr);
    } else if freertos {
        info.mode = ProjectMode::Rtos;
        info.rtos = Some(RtosKind::Freertos);
    } else if cmake {
        info.mode = ProjectMode::Cpp;
        info.std =
            cmake_std(&std::fs::read_to_string(root.join("CMakeLists.txt")).unwrap_or_default());
    } else if any_ext("ino") {
        info.mode = ProjectMode::Arduino;
    } else if any_ext("cpp") || any_ext("c") || any_ext("cc") || any_ext("cxx") {
        info.mode = ProjectMode::Cpp;
    }
    info
}

/// The language standard a `CMakeLists.txt` asks for
/// (`set(CMAKE_CXX_STANDARD 20)` → `c++20`).
pub fn cmake_std(text: &str) -> Option<String> {
    let find = |var: &str| {
        text.lines().find_map(|l| {
            let l = l.trim();
            let rest = l.strip_prefix("set(")?.trim_start();
            let rest = rest.strip_prefix(var)?;
            let v: String = rest
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            (!v.is_empty()).then_some(v)
        })
    };
    find("CMAKE_CXX_STANDARD")
        .map(|v| format!("c++{v}"))
        .or_else(|| find("CMAKE_C_STANDARD").map(|v| format!("c{v}")))
}

/// C and C++ standards offered by the New Project wizard.
pub const STANDARDS: &[&str] = &["c17", "c23", "c++17", "c++20", "c++23"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges() {
        assert_eq!(ModeInfo::default().badge(), "Mode: Arduino");
        let cpp = ModeInfo {
            mode: ProjectMode::Cpp,
            std: Some("c++20".into()),
            cmake: true,
            ..Default::default()
        };
        assert_eq!(cpp.badge(), "Mode: C++20 · CMake");
        assert!(cpp.runs_without_board());
        let z = ModeInfo {
            mode: ProjectMode::Rtos,
            rtos: Some(RtosKind::Zephyr),
            target: Some("xiao_esp32c6/esp32c6/hpcore".into()),
            ..Default::default()
        };
        assert_eq!(z.badge(), "Mode: Zephyr · xiao_esp32c6");
        assert!(!z.runs_without_board());
        let sim = ModeInfo {
            target: Some("native_sim".into()),
            ..z
        };
        assert!(sim.runs_without_board());
        assert!(!ModeInfo::default().runs_without_board());
    }

    #[test]
    fn inference() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        assert_eq!(infer(r).mode, ProjectMode::Arduino);
        std::fs::write(r.join("blink.ino"), "").unwrap();
        assert_eq!(infer(r).mode, ProjectMode::Arduino);
        std::fs::write(
            r.join("CMakeLists.txt"),
            "cmake_minimum_required(VERSION 3.20)\nset(CMAKE_CXX_STANDARD 20)\n",
        )
        .unwrap();
        let i = infer(r);
        assert_eq!(
            (i.mode, i.std.as_deref(), i.cmake),
            (ProjectMode::Cpp, Some("c++20"), true)
        );
        std::fs::create_dir(r.join("include")).unwrap();
        std::fs::write(r.join("include/FreeRTOSConfig.h"), "").unwrap();
        assert_eq!(infer(r).rtos, Some(RtosKind::Freertos));
        std::fs::write(r.join("prj.conf"), "CONFIG_GPIO=y\n").unwrap();
        let i = infer(r);
        assert_eq!(
            (i.mode, i.rtos),
            (ProjectMode::Rtos, Some(RtosKind::Zephyr))
        );
        assert!(i.inferred);
    }

    #[test]
    fn ids_round_trip() {
        for k in RtosKind::ALL {
            assert_eq!(RtosKind::from_id(k.id()), Some(k));
            assert_eq!(k.needs_mmu(), !k.redistributable());
        }
        assert_eq!(RtosKind::from_id(" Zephyr "), Some(RtosKind::Zephyr));
        assert_eq!(cmake_std("set(CMAKE_C_STANDARD 17)"), Some("c17".into()));
        assert_eq!(cmake_std("project(x)"), None);
    }
}
