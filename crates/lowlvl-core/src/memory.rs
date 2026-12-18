// SPDX-License-Identifier: Apache-2.0
//! Firmware memory analysis: parsers for GNU `size -A` and
//! `nm -S --size-sort -C`, section classification, and ELF header sniffing.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    /// Stored in flash only (code, constants).
    Flash,
    /// Occupies RAM only (zero-initialised / no-init).
    Ram,
    /// Initialised data: stored in flash *and* copied to RAM.
    Both,
    Eeprom,
    /// Debug info, comments, attributes — not on the chip.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub size: u64,
    pub addr: u64,
    pub region: Region,
}

/// Classify a section by name (works for AVR, ARM, ESP32/8266, RP2040).
pub fn classify_section(name: &str) -> Region {
    let n = name.to_ascii_lowercase();
    let starts = |p: &[&str]| p.iter().any(|x| n.starts_with(x));
    if starts(&[
        ".debug",
        ".comment",
        ".note",
        ".stab",
        ".arm.attributes",
        ".xt.",
        ".xtensa.info",
        ".riscv.attributes",
        ".symtab",
        ".strtab",
        ".shstrtab",
        ".gnu",
    ]) {
        Region::Other
    } else if n.starts_with(".eeprom") {
        Region::Eeprom
    } else if starts(&[
        ".bss",
        ".noinit",
        ".dram0.bss",
        ".heap",
        ".stack",
        ".rtc.bss",
        ".ext_ram.bss",
        ".dram0.noinit",
        ".uninitialized",
    ]) {
        Region::Ram
    } else if starts(&[
        ".data",
        ".dram0.data",
        ".iram",
        ".dram",
        ".rtc.data",
        ".rtc.text",
        ".ramfunc",
        ".tdata",
        ".ram_vector",
    ]) {
        // ESP .iram0.text is copied to IRAM at boot; .data likewise.
        Region::Both
    } else if starts(&[
        ".text",
        ".rodata",
        ".flash",
        ".irom",
        ".init",
        ".fini",
        ".isr_vector",
        ".vectors",
        ".boot2",
        ".arm.exidx",
        ".arm.extab",
        ".ctors",
        ".dtors",
        ".preinit_array",
        ".init_array",
        ".fini_array",
        ".binary_info",
        ".rom",
        ".progmem",
        ".jcr",
    ]) {
        Region::Flash
    } else {
        Region::Other
    }
}

/// Parse GNU `size -A` (SysV format) output.
pub fn parse_size_a(text: &str) -> Vec<Section> {
    text.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let name = it.next()?;
            if !name.starts_with('.') {
                return None; // header, "Total", file name lines
            }
            let size = it.next()?.parse::<u64>().ok()?;
            let addr = it.next().and_then(|a| a.parse::<u64>().ok()).unwrap_or(0);
            Some(Section {
                name: name.to_string(),
                size,
                addr,
                region: classify_section(name),
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub flash: u64,
    pub ram: u64,
    pub eeprom: u64,
}

pub fn summarize(sections: &[Section]) -> Usage {
    let mut u = Usage::default();
    for s in sections {
        match s.region {
            Region::Flash => u.flash += s.size,
            Region::Ram => u.ram += s.size,
            Region::Both => {
                u.flash += s.size;
                u.ram += s.size;
            }
            Region::Eeprom => u.eeprom += s.size,
            Region::Other => {}
        }
    }
    u
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Code,
    Data,
    ReadOnly,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub size: u64,
    pub addr: u64,
    pub kind: SymbolKind,
    pub type_char: char,
}

/// Parse `nm -S --size-sort -C` output; returns largest first.
pub fn parse_nm(text: &str) -> Vec<Symbol> {
    let mut v: Vec<Symbol> = text
        .lines()
        .filter_map(|l| {
            // `ADDR SIZE T name with spaces(int)`
            let mut parts = l.splitn(4, ' ').filter(|p| !p.is_empty());
            let addr = u64::from_str_radix(parts.next()?, 16).ok()?;
            let size = u64::from_str_radix(parts.next()?, 16).ok()?;
            let t = parts.next()?;
            let type_char = t.chars().next().filter(|_| t.len() == 1)?;
            let name = parts.next()?.trim().to_string();
            if size == 0 || name.is_empty() {
                return None;
            }
            let kind = match type_char.to_ascii_uppercase() {
                'T' | 'W' | 'I' => SymbolKind::Code,
                'D' | 'B' | 'S' | 'G' | 'C' => SymbolKind::Data,
                'R' => SymbolKind::ReadOnly,
                _ => SymbolKind::Other,
            };
            Some(Symbol {
                name,
                size,
                addr,
                kind,
                type_char,
            })
        })
        .collect();
    v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    v
}

/// ELF target architecture, from `e_machine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfMachine {
    Avr,
    Arm,
    Xtensa,
    RiscV,
    X86_64,
    Aarch64,
    I386,
    Other(u16),
}

impl ElfMachine {
    /// Prefixes of GNU binutils that understand this architecture.
    pub fn tool_prefixes(self) -> &'static [&'static str] {
        match self {
            Self::Avr => &["avr-"],
            Self::Arm => &["arm-none-eabi-"],
            Self::Xtensa => &[
                "xtensa-esp32-elf-",
                "xtensa-esp32s3-elf-",
                "xtensa-esp32s2-elf-",
                "xtensa-esp-elf-",
                "xtensa-lx106-elf-",
            ],
            Self::RiscV => &[
                "riscv32-esp-elf-",
                "riscv32-unknown-elf-",
                "riscv64-unknown-elf-",
            ],
            _ => &[""],
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Avr => "AVR".into(),
            Self::Arm => "ARM".into(),
            Self::Xtensa => "Xtensa".into(),
            Self::RiscV => "RISC-V".into(),
            Self::X86_64 => "x86-64".into(),
            Self::Aarch64 => "AArch64".into(),
            Self::I386 => "x86".into(),
            Self::Other(m) => format!("machine {m}"),
        }
    }
}

/// Recognise an ELF file from its first 20 bytes.
pub fn elf_machine(header: &[u8]) -> Option<ElfMachine> {
    if header.len() < 20 || &header[..4] != b"\x7fELF" {
        return None;
    }
    let m = match header[5] {
        1 => u16::from_le_bytes([header[18], header[19]]),
        2 => u16::from_be_bytes([header[18], header[19]]),
        _ => return None,
    };
    Some(match m {
        83 => ElfMachine::Avr,
        40 => ElfMachine::Arm,
        94 => ElfMachine::Xtensa,
        243 => ElfMachine::RiscV,
        62 => ElfMachine::X86_64,
        183 => ElfMachine::Aarch64,
        3 => ElfMachine::I386,
        o => ElfMachine::Other(o),
    })
}

/// Percentage with one decimal, safe for `max == 0`.
pub fn percent(used: u64, max: u64) -> Option<f64> {
    (max > 0).then(|| used as f64 * 100.0 / max as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AVR_SIZE: &str = "/tmp/b/Blink.ino.elf  :
section                     size      addr
.data                         14   8388864
.text                        924         0
.bss                           9   8388878
.comment                      17         0
.note.gnu.avr.deviceinfo      64         0
.debug_aranges               208         0
.debug_info                 4321         0
Total                       5557
";

    const ESP_SIZE: &str = "build/x.elf  :
section                   size         addr
.rtc.text                    0   1074528256
.iram0.vectors            1027   1074266112
.iram0.text              60123   1074267140
.dram0.data              13744   1073470304
.dram0.bss               28672   1073484048
.flash.text             612345   1074593824
.flash.rodata           123456   1061158944
.xt.prop                 98765            0
";

    #[test]
    fn avr_sections() {
        let s = parse_size_a(AVR_SIZE);
        assert_eq!(s.len(), 7);
        let u = summarize(&s);
        assert_eq!(u.flash, 924 + 14);
        assert_eq!(u.ram, 14 + 9);
        assert_eq!(s[0].addr, 8388864);
    }

    #[test]
    fn esp_sections() {
        let u = summarize(&parse_size_a(ESP_SIZE));
        assert_eq!(u.flash, 1027 + 60123 + 13744 + 612345 + 123456);
        assert_eq!(u.ram, 1027 + 60123 + 13744 + 28672);
    }

    #[test]
    fn nm_symbols() {
        let out = "00800100 00000009 B timer0_millis\n000001a2 0000004a T loop\n0000010c 00000094 T HardwareSerial::write(unsigned char)\n00000068 00000000 T __trampolines_start\n0000005c 00000010 r port_to_mode_PGM\ngarbage line\n";
        let s = parse_nm(out);
        assert_eq!(s.len(), 4);
        assert_eq!(s[0].name, "HardwareSerial::write(unsigned char)");
        assert_eq!(s[0].kind, SymbolKind::Code);
        assert_eq!(s[1].name, "loop");
        assert_eq!(
            s.iter().find(|x| x.name == "timer0_millis").unwrap().kind,
            SymbolKind::Data
        );
        assert_eq!(
            s.iter()
                .find(|x| x.name == "port_to_mode_PGM")
                .unwrap()
                .kind,
            SymbolKind::ReadOnly
        );
    }

    #[test]
    fn elf_sniffing() {
        let mut h = vec![0u8; 20];
        h[..4].copy_from_slice(b"\x7fELF");
        h[5] = 1;
        h[18] = 83;
        assert_eq!(elf_machine(&h), Some(ElfMachine::Avr));
        h[18] = 94;
        assert_eq!(elf_machine(&h), Some(ElfMachine::Xtensa));
        assert_eq!(elf_machine(b"\xcf\xfa\xed\xfe mach-o header....."), None);
        assert_eq!(percent(50, 200), Some(25.0));
        assert_eq!(percent(1, 0), None);
    }

    proptest::proptest! {
        #[test]
        fn parsers_total(s in "\\PC{0,400}") {
            let _ = summarize(&parse_size_a(&s));
            let _ = parse_nm(&s);
            let _ = elf_machine(s.as_bytes());
        }
    }
}
