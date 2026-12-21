// SPDX-License-Identifier: Apache-2.0
//! The bundled board ↔ RTOS compatibility catalog
//! (`assets/catalog/rtos-boards.json`).

use crate::project_mode::RtosKind;
use serde::Deserialize;
use std::sync::OnceLock;

const JSON: &str = include_str!("../../../../assets/catalog/rtos-boards.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Official,
    Vendor,
    Community,
    Commercial,
    Unsupported,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Official => "official",
            Self::Vendor => "vendor SDK",
            Self::Community => "community",
            Self::Commercial => "commercial BSP",
            Self::Unsupported => "not supported",
        }
    }
    /// Usable with free downloads (everything but paid BSPs and no-go).
    pub fn usable(self) -> bool {
        matches!(self, Self::Official | Self::Vendor | Self::Community)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Support {
    pub os: RtosKind,
    /// Zephyr board, FQBN, kernel port, QNX/VxWorks BSP or QEMU target.
    pub target: String,
    pub status: Status,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mcu,
    Sbc,
    Sim,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Mcu => "Microcontroller",
            Kind::Sbc => "Application processor / SBC",
            Kind::Sim => "Simulator (no hardware)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub kind: Kind,
    pub arch: String,
    pub cpu: String,
    pub mmu: bool,
    pub flash: String,
    pub ram: String,
    pub probe: String,
    #[serde(default)]
    pub fqbn: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub rtos: Vec<Support>,
}

/// Whether an RTOS can run on a board, and why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Eligibility {
    Yes(Support),
    /// Only with a paid BSP.
    Commercial(Support),
    No(String),
}

impl Eligibility {
    pub fn ok(&self) -> bool {
        matches!(self, Self::Yes(_))
    }
}

/// Why QNX and VxWorks need an application processor.
pub const MMU_NOTE: &str = "QNX and VxWorks are process-based OSes: they need a CPU with a memory management unit (MMU) to isolate processes. Microcontrollers (ESP32, RA4M1, STM32, RP2040, AVR) have none, so use a Raspberry Pi 4/5, an i.MX 8M or PolarFire SoC board, or QEMU instead. FreeRTOS and Zephyr run on MCUs.";

impl Board {
    pub fn support(&self, os: RtosKind) -> Option<&Support> {
        self.rtos.iter().find(|s| s.os == os)
    }

    /// RTOSes that run here (official, vendor or community).
    pub fn runs(&self) -> Vec<RtosKind> {
        let mut v: Vec<RtosKind> = self
            .rtos
            .iter()
            .filter(|s| s.status.usable())
            .map(|s| s.os)
            .collect();
        v.sort();
        v
    }

    pub fn eligibility(&self, os: RtosKind) -> Eligibility {
        if os.needs_mmu() && !self.mmu {
            return Eligibility::No(format!("{} has no MMU. {MMU_NOTE}", self.name));
        }
        match self.support(os) {
            Some(s) if s.status.usable() => Eligibility::Yes(s.clone()),
            Some(s) if s.status == Status::Commercial => Eligibility::Commercial(s.clone()),
            Some(s) if !s.note.is_empty() => Eligibility::No(s.note.clone()),
            _ => Eligibility::No(format!(
                "{} is not a known {} target.",
                self.name,
                os.short()
            )),
        }
    }

    fn haystack(&self) -> String {
        let mut h = format!(
            "{} {} {} {} {}",
            self.id, self.name, self.vendor, self.cpu, self.arch
        );
        for a in &self.aliases {
            h.push(' ');
            h.push_str(a);
        }
        for s in &self.rtos {
            h.push(' ');
            h.push_str(&s.target);
        }
        h.to_ascii_lowercase()
    }

    /// Every word of `query` appears in the board's text.
    pub fn matches(&self, query: &str) -> bool {
        let h = self.haystack();
        query
            .to_ascii_lowercase()
            .split_whitespace()
            .all(|w| h.contains(w))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Catalog {
    pub note: String,
    pub boards: Vec<Board>,
}

/// A query: free text, an RTOS, and/or a list of FQBNs (My Boards).
#[derive(Debug, Clone, Default)]
pub struct Filter<'a> {
    pub text: &'a str,
    pub rtos: Option<RtosKind>,
    pub fqbns: Option<&'a [String]>,
}

impl Catalog {
    pub fn parse(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    /// The bundled catalog (parsed once).
    pub fn bundled() -> &'static Catalog {
        static C: OnceLock<Catalog> = OnceLock::new();
        C.get_or_init(|| {
            Catalog::parse(JSON).unwrap_or(Catalog {
                note: String::new(),
                boards: Vec::new(),
            })
        })
    }

    pub fn get(&self, id: &str) -> Option<&Board> {
        self.boards.iter().find(|b| b.id == id)
    }

    /// The catalog board for an Arduino FQBN (options after the third
    /// colon are ignored when no exact match exists).
    pub fn by_fqbn(&self, fqbn: &str) -> Option<&Board> {
        let base = |f: &str| f.splitn(4, ':').take(3).collect::<Vec<_>>().join(":");
        self.boards
            .iter()
            .find(|b| b.fqbn.as_deref() == Some(fqbn))
            .or_else(|| {
                let want = base(fqbn);
                self.boards.iter().find(|b| {
                    b.fqbn
                        .as_deref()
                        .is_some_and(|f| !f.contains("pnum") && base(f) == want)
                })
            })
            .or_else(|| {
                // STM32 FQBNs carry the board in `pnum=`.
                let pnum = fqbn
                    .split([':', ','])
                    .find_map(|p| p.strip_prefix("pnum="))?;
                self.boards.iter().find(|b| {
                    b.fqbn
                        .as_deref()
                        .is_some_and(|f| f.ends_with(&format!("pnum={pnum}")))
                })
            })
    }

    pub fn query(&self, f: &Filter) -> Vec<&Board> {
        self.boards
            .iter()
            .filter(|b| f.text.trim().is_empty() || b.matches(f.text))
            .filter(|b| f.rtos.is_none_or(|os| b.eligibility(os).ok()))
            .filter(|b| {
                f.fqbns.is_none_or(|list| {
                    list.iter()
                        .any(|q| self.by_fqbn(q).is_some_and(|m| m.id == b.id))
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RtosKind::*;

    fn c() -> &'static Catalog {
        let c = Catalog::bundled();
        assert!(c.boards.len() >= 20, "bundled catalog failed to parse");
        c
    }

    #[test]
    fn catalog_is_valid_and_unique() {
        let c = c();
        let mut ids: Vec<_> = c.boards.iter().map(|b| b.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), c.boards.len(), "duplicate board ids");
        for b in &c.boards {
            assert!(!b.rtos.is_empty(), "{} lists no RTOS", b.id);
            for s in &b.rtos {
                if s.status.usable() && s.os != Freertos {
                    assert!(!s.target.is_empty(), "{} {:?} has no target", b.id, s.os);
                }
                if s.os.needs_mmu() && s.status.usable() {
                    assert!(b.mmu, "{} claims {:?} without an MMU", b.id, s.os);
                }
                if s.os == Zephyr && s.status.usable() {
                    assert!(crate::manifest::is_valid_target(&s.target), "{}", s.target);
                }
            }
        }
    }

    #[test]
    fn required_boards_are_accurate() {
        let c = c();
        let target = |id: &str, os| {
            c.get(id)
                .and_then(|b| b.support(os))
                .map(|s| s.target.as_str())
        };
        assert_eq!(
            target("xiao_esp32c6", Zephyr),
            Some("xiao_esp32c6/esp32c6/hpcore")
        );
        assert_eq!(
            target("xiao_esp32s3", Zephyr),
            Some("xiao_esp32s3/esp32s3/procpu")
        );
        assert!(
            target("uno_r4_wifi", Zephyr)
                .unwrap()
                .starts_with("arduino_uno_r4")
        );
        assert!(
            target("uno_r4_minima", Zephyr)
                .unwrap()
                .starts_with("arduino_uno_r4")
        );
        let uno = c.get("uno_r3").unwrap();
        assert_eq!(uno.runs(), vec![Freertos]);
        assert!(!uno.eligibility(Zephyr).ok());
        for id in ["xiao_esp32c6", "xiao_esp32s3", "uno_r4_wifi"] {
            let b = c.get(id).unwrap();
            assert_eq!(b.runs(), vec![Freertos, Zephyr], "{id}");
            for os in [Qnx, Vxworks] {
                match b.eligibility(os) {
                    Eligibility::No(why) => assert!(why.contains("MMU"), "{why}"),
                    e => panic!("{id} {os:?}: {e:?}"),
                }
            }
        }
        let pi4 = c.get("rpi_4b").unwrap();
        assert!(pi4.eligibility(Qnx).ok() && pi4.eligibility(Vxworks).ok());
        let pi5 = c.get("rpi_5").unwrap();
        assert!(pi5.eligibility(Qnx).ok() && !pi5.eligibility(Vxworks).ok());
        let qemu = c.get("qemu_x86_64").unwrap();
        assert!(qemu.eligibility(Qnx).ok() && qemu.eligibility(Vxworks).ok());
        assert!(matches!(
            c.get("imx8mm_evk").unwrap().eligibility(Vxworks),
            Eligibility::Commercial(_)
        ));
        for id in [
            "nucleo_f401re",
            "blackpill_f411ce",
            "rpi_pico",
            "rpi_pico2",
            "nrf52840dk",
            "nrf5340dk",
            "mpfs_icicle",
            "hifive1_revb",
            "native_sim",
            "freertos_posix",
            "freertos_win32",
        ] {
            assert!(c.get(id).is_some(), "{id} missing");
        }
    }

    #[test]
    fn queries() {
        let c = c();
        let ids = |v: Vec<&Board>| v.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
        let q = ids(c.query(&Filter {
            text: "xiao",
            ..Default::default()
        }));
        assert_eq!(q, ["xiao_esp32c6", "xiao_esp32s3"]);
        let qnx = ids(c.query(&Filter {
            rtos: Some(Qnx),
            ..Default::default()
        }));
        assert!(qnx.contains(&"rpi_4b".to_string()) && qnx.contains(&"qemu_x86_64".to_string()));
        assert!(!qnx.contains(&"uno_r3".to_string()));
        let mine = vec![
            "esp32:esp32:XIAO_ESP32C6".to_string(),
            "arduino:avr:uno".to_string(),
            "arduino:renesas_uno:unor4wifi".to_string(),
        ];
        let my = ids(c.query(&Filter {
            fqbns: Some(&mine),
            ..Default::default()
        }));
        assert_eq!(my, ["xiao_esp32c6", "uno_r4_wifi", "uno_r3"]);
        let my_zephyr = ids(c.query(&Filter {
            fqbns: Some(&mine),
            rtos: Some(Zephyr),
            text: "",
        }));
        assert_eq!(my_zephyr, ["xiao_esp32c6", "uno_r4_wifi"]);
        assert_eq!(
            c.by_fqbn("esp32:esp32:XIAO_ESP32S3:PSRAM=opi").unwrap().id,
            "xiao_esp32s3"
        );
        assert_eq!(
            c.by_fqbn("STMicroelectronics:stm32:Nucleo_64:pnum=NUCLEO_F446RE")
                .unwrap()
                .id,
            "nucleo_f446re"
        );
        assert!(c.by_fqbn("acme:x:y").is_none());
        assert!(
            c.query(&Filter {
                text: "simulator qemu",
                ..Default::default()
            })
            .len()
                >= 3
        );
    }
}
