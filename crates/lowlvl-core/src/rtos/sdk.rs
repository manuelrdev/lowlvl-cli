// SPDX-License-Identifier: Apache-2.0
//! Finds installed RTOS kernels and SDKs. lowlvl-cli installs FreeRTOS and
//! Zephyr itself; QNX SDP 8.0 and the VxWorks SDK are proprietary, so the
//! user installs them from the vendor and lowlvl-cli only links them.

use crate::project_mode::RtosKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sdk {
    pub os: RtosKind,
    pub root: PathBuf,
    pub version: Option<String>,
    /// Script that sets up the environment (`qnxsdp-env.sh`, `sdkenv.sh`).
    pub env_script: Option<PathBuf>,
    /// Cross compiler driver (`qcc`, `wr-cc`) when found.
    pub compiler: Option<PathBuf>,
    /// Extra facts shown in the RTOS Manager (BSP, hosts).
    pub notes: Vec<String>,
}

/// Where to look. `env` reads environment variables (injected for tests).
pub struct Probe<'a> {
    pub home: &'a Path,
    pub lowlvl_home: &'a Path,
    pub env: &'a dyn Fn(&str) -> Option<String>,
}

impl Probe<'_> {
    fn var(&self, k: &str) -> Option<PathBuf> {
        (self.env)(k)
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
    }

    pub fn detect(&self, os: RtosKind) -> Option<Sdk> {
        match os {
            RtosKind::Freertos => self.freertos(),
            RtosKind::Zephyr => self.zephyr(),
            RtosKind::Qnx => self.qnx(),
            RtosKind::Vxworks => self.vxworks(),
        }
    }

    /// `<LOWLVL_HOME>/rtos/freertos/FreeRTOS-Kernel` or `$FREERTOS_KERNEL_PATH`.
    pub fn freertos(&self) -> Option<Sdk> {
        let root = self
            .var("FREERTOS_KERNEL_PATH")
            .into_iter()
            .chain([freertos_dir(self.lowlvl_home)])
            .find(|p| p.join("tasks.c").is_file())?;
        let version = std::fs::read_to_string(root.join("include/task.h"))
            .ok()
            .and_then(|t| {
                t.lines().find_map(|l| {
                    let v = l
                        .trim_start()
                        .strip_prefix("#define")?
                        .trim_start()
                        .strip_prefix("tskKERNEL_VERSION_NUMBER")?;
                    Some(v.trim().trim_matches('"').to_string())
                })
            })
            .filter(|v| !v.is_empty());
        Some(Sdk {
            os: RtosKind::Freertos,
            root,
            version,
            env_script: None,
            compiler: None,
            notes: Vec::new(),
        })
    }

    /// A west workspace under `<LOWLVL_HOME>/rtos/zephyr` or `$ZEPHYR_BASE`.
    pub fn zephyr(&self) -> Option<Sdk> {
        let ws = zephyr_workspace(self.lowlvl_home);
        let base = self
            .var("ZEPHYR_BASE")
            .into_iter()
            .chain([ws.join("zephyr")])
            .find(|p| p.join("VERSION").is_file() && p.join("CMakeLists.txt").is_file())?;
        let version = std::fs::read_to_string(base.join("VERSION")).ok().map(|t| {
            let get = |k: &str| {
                t.lines()
                    .find_map(|l| {
                        l.strip_prefix(k)?
                            .trim()
                            .strip_prefix('=')
                            .map(|v| v.trim().to_string())
                    })
                    .unwrap_or_default()
            };
            format!(
                "{}.{}.{}",
                get("VERSION_MAJOR"),
                get("VERSION_MINOR"),
                get("PATCHLEVEL")
            )
        });
        let mut notes = Vec::new();
        if ws.join(".west").is_dir() {
            notes.push(format!("west workspace {}", ws.display()));
        }
        Some(Sdk {
            os: RtosKind::Zephyr,
            root: base,
            version,
            env_script: None,
            compiler: None,
            notes,
        })
    }

    /// QNX SDP 8.0: `$QNX_TARGET`/`$QNX_HOST`, else `~/qnx800`.
    pub fn qnx(&self) -> Option<Sdk> {
        let from_env = self
            .var("QNX_TARGET")
            .and_then(|t| t.parent()?.parent().map(Path::to_path_buf));
        let root = from_env
            .into_iter()
            .chain(["qnx800", "qnx8", "qnx"].map(|d| self.home.join(d)))
            .find(|r| {
                r.join("qnxsdp-env.sh").is_file()
                    || r.join("qnxsdp-env.bat").is_file()
                    || r.join("target/qnx").is_dir()
            })?;
        let env_script = ["qnxsdp-env.sh", "qnxsdp-env.bat"]
            .map(|s| root.join(s))
            .into_iter()
            .find(|p| p.is_file());
        let host = self.var("QNX_HOST").or_else(|| {
            ["linux/x86_64", "win64/x86_64", "linux/aarch64"]
                .map(|h| root.join("host").join(h))
                .into_iter()
                .find(|p| p.is_dir())
        });
        let compiler = host.as_ref().and_then(|h| {
            ["qcc", "qcc.exe"]
                .map(|c| h.join("usr/bin").join(c))
                .into_iter()
                .find(|p| p.is_file())
        });
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let version = (name.contains("800") || name == "qnx8").then(|| "8.0".to_string());
        let mut notes = Vec::new();
        if let Some(h) = &host {
            notes.push(format!("host tools {}", h.display()));
        }
        let mkqnximage = host
            .as_ref()
            .is_some_and(|h| h.join("usr/bin/mkqnximage").is_file());
        if mkqnximage {
            notes.push("mkqnximage found: QEMU targets available".into());
        }
        Some(Sdk {
            os: RtosKind::Qnx,
            root,
            version,
            env_script,
            compiler,
            notes,
        })
    }

    /// VxWorks SDK (`wrsdk-*`): `$WIND_SDK_HOME`, else `~/wrsdk*`,
    /// `~/Developer/wrsdk*`, `~/vxworks-sdk*` or `/opt/wrsdk*`.
    pub fn vxworks(&self) -> Option<Sdk> {
        let mut candidates: Vec<PathBuf> = self.var("WIND_SDK_HOME").into_iter().collect();
        for dir in [
            self.home.to_path_buf(),
            self.home.join("Developer"),
            PathBuf::from("/opt"),
        ] {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut found: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("wrsdk") || n.starts_with("vxworks-sdk"))
                })
                .collect();
            found.sort();
            candidates.extend(found);
        }
        let root = candidates.into_iter().find(|r| {
            r.join("sdkenv.sh").is_file()
                || r.join("sdkenv.bat").is_file()
                || r.join("vxsdk").is_dir()
        })?;
        let env_script = ["sdkenv.sh", "sdkenv.bat"]
            .map(|s| root.join(s))
            .into_iter()
            .find(|p| p.is_file());
        let compiler = find_file(&root.join("vxsdk"), &["wr-cc", "wr-cc.exe", "wr-cc.bat"], 4);
        let mut notes = Vec::new();
        if let Ok(rd) = std::fs::read_dir(root.join("vxsdk/bsps")) {
            let mut bsps: Vec<String> = rd
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            bsps.sort();
            if !bsps.is_empty() {
                notes.push(format!("BSP {}", bsps.join(", ")));
            }
        }
        let version = root
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| {
                n.rsplit('-')
                    .find(|p| p.chars().next().is_some_and(|c| c.is_ascii_digit()))
            })
            .map(str::to_string);
        Some(Sdk {
            os: RtosKind::Vxworks,
            root,
            version,
            env_script,
            compiler,
            notes,
        })
    }
}

pub fn rtos_dir(lowlvl_home: &Path) -> PathBuf {
    lowlvl_home.join("rtos")
}
pub fn freertos_dir(lowlvl_home: &Path) -> PathBuf {
    rtos_dir(lowlvl_home)
        .join("freertos")
        .join("FreeRTOS-Kernel")
}
pub fn zephyr_workspace(lowlvl_home: &Path) -> PathBuf {
    rtos_dir(lowlvl_home).join("zephyr")
}

/// Breadth-limited search for one of `names` below `dir`.
fn find_file(dir: &Path, names: &[&str], depth: usize) -> Option<PathBuf> {
    let mut level = vec![dir.to_path_buf()];
    for _ in 0..=depth {
        let mut next = Vec::new();
        for d in level {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
            entries.sort();
            for p in entries {
                if p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| names.contains(&n))
                {
                    return Some(p);
                }
                if p.is_dir() && next.len() < 512 {
                    next.push(p);
                }
            }
        }
        level = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
    }

    #[test]
    fn qnx_from_home_and_env() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let none = |_: &str| None;
        let p = Probe {
            home: &home,
            lowlvl_home: d.path(),
            env: &none,
        };
        assert!(p.qnx().is_none());
        let root = home.join("qnx800");
        touch(&root.join("qnxsdp-env.sh"));
        touch(&root.join("host/linux/x86_64/usr/bin/qcc"));
        touch(&root.join("host/linux/x86_64/usr/bin/mkqnximage"));
        std::fs::create_dir_all(root.join("target/qnx")).unwrap();
        let s = p.qnx().unwrap();
        assert_eq!(s.version.as_deref(), Some("8.0"));
        assert_eq!(s.env_script, Some(root.join("qnxsdp-env.sh")));
        assert!(s.compiler.unwrap().ends_with("usr/bin/qcc"));
        assert!(s.notes.iter().any(|n| n.contains("mkqnximage")));
        // $QNX_TARGET wins over ~/qnx800
        let other = d.path().join("sdp");
        std::fs::create_dir_all(other.join("target/qnx")).unwrap();
        let target = other.join("target/qnx").display().to_string();
        let env = move |k: &str| (k == "QNX_TARGET").then(|| target.clone());
        let p = Probe {
            home: &home,
            lowlvl_home: d.path(),
            env: &env,
        };
        assert_eq!(p.qnx().unwrap().root, other);
    }

    #[test]
    fn vxworks_sdk_folder() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let none = |_: &str| None;
        let p = Probe {
            home: &home,
            lowlvl_home: d.path(),
            env: &none,
        };
        assert!(p.vxworks().is_none());
        let root = home.join("wrsdk-vxworks7-raspberrypi4b-1.6");
        touch(&root.join("sdkenv.sh"));
        touch(&root.join("vxsdk/host/x86_64-linux/bin/wr-cc"));
        std::fs::create_dir_all(root.join("vxsdk/bsps/rpi_4_0_1_2_0")).unwrap();
        let s = p.vxworks().unwrap();
        assert_eq!(s.root, root);
        assert_eq!(s.version.as_deref(), Some("1.6"));
        assert!(s.compiler.unwrap().ends_with("bin/wr-cc"));
        assert!(s.notes[0].contains("rpi_4_0_1_2_0"));
        // a folder without the SDK layout is not an SDK
        std::fs::create_dir_all(home.join("wrsdk-empty")).unwrap();
        assert_eq!(p.vxworks().unwrap().root, root);
    }

    #[test]
    fn freertos_and_zephyr_installs() {
        let d = tempfile::tempdir().unwrap();
        let none = |_: &str| None;
        let p = Probe {
            home: d.path(),
            lowlvl_home: d.path(),
            env: &none,
        };
        assert!(p.freertos().is_none() && p.zephyr().is_none());
        let k = freertos_dir(d.path());
        touch(&k.join("tasks.c"));
        std::fs::write(k.join("include/task.h").as_path(), "").ok();
        touch(&k.join("include/task.h"));
        std::fs::write(k.join("include/task.h"), " * tskKERNEL_VERSION_NUMBER ends with + in development\n#define tskKERNEL_VERSION_NUMBER \"V11.1.0\"\n").unwrap();
        assert_eq!(p.freertos().unwrap().version.as_deref(), Some("V11.1.0"));
        let z = zephyr_workspace(d.path()).join("zephyr");
        touch(&z.join("CMakeLists.txt"));
        std::fs::write(
            z.join("VERSION"),
            "VERSION_MAJOR = 4\nVERSION_MINOR = 1\nPATCHLEVEL = 0\n",
        )
        .unwrap();
        std::fs::create_dir_all(zephyr_workspace(d.path()).join(".west")).unwrap();
        let s = p.zephyr().unwrap();
        assert_eq!(s.version.as_deref(), Some("4.1.0"));
        assert!(s.notes[0].contains("west workspace"));
        assert!(p.detect(RtosKind::Qnx).is_none());
    }
}
