// SPDX-License-Identifier: Apache-2.0
//! Firmware Memory Inspector and ESP crash decoding: locate the built ELF,
//! pick the matching GNU binutils (`size`, `nm`, `addr2line`) from the
//! installed board toolchains, run them and parse the results.

use crate::proc::ToolCommand;
use crate::toolchain::{Toolchains, which_in};
use lowlvl_core::memory::{self, ElfMachine, Section, Symbol, Usage};
use lowlvl_core::serial::esp_trace::{self, Frame};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Symbols kept for display.
pub const MAX_SYMBOLS: usize = 2000;

#[derive(Debug, Clone)]
pub struct MemoryReport {
    pub elf: PathBuf,
    pub machine: ElfMachine,
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
    pub usage: Usage,
    pub tools: String,
}

/// Read the ELF header of `path`.
pub fn sniff(path: &Path) -> Option<ElfMachine> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = [0u8; 20];
    f.read_exact(&mut h).ok()?;
    memory::elf_machine(&h)
}

/// Newest `*.elf` directly in `dir` or one level below.
pub fn find_elf(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    let mut visit = |d: &Path, depth: u8, recurse: &mut dyn FnMut(&Path)| {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.filter_map(Result::ok).take(4096) {
            let p = e.path();
            if p.is_dir() {
                if depth == 0 {
                    recurse(&p);
                }
            } else if p.extension().is_some_and(|x| x == "elf")
                && let Ok(m) = e.metadata().and_then(|m| m.modified())
                && best.as_ref().is_none_or(|(t, _)| m > *t)
            {
                best = Some((m, p));
            }
        }
    };
    // two levels without real recursion
    let mut subdirs = Vec::new();
    visit(dir, 0, &mut |p: &Path| subdirs.push(p.to_path_buf()));
    for s in subdirs {
        visit(&s, 1, &mut |_| {});
    }
    best.map(|(_, p)| p)
}

/// Find a binutil (`size`, `nm`, `addr2line`) that understands `machine`.
pub fn find_binutil(tc: &Toolchains, machine: ElfMachine, tool: &str) -> Option<PathBuf> {
    let prefixes = machine.tool_prefixes();
    for e in &tc.embedded {
        if prefixes.iter().any(|p| !p.is_empty() && e.prefix == *p) {
            let b = e.binary(tool);
            if b.is_file() {
                return Some(b);
            }
        }
    }
    let path = std::env::var_os("PATH");
    for p in prefixes {
        if !p.is_empty()
            && let Some(b) = which_in(&format!("{p}{tool}"), path.as_deref(), &[])
        {
            return Some(b);
        }
    }
    // LLVM binutils understand every target; plain GNU ones only the host.
    if let Some(b) = which_in(&format!("llvm-{tool}"), path.as_deref(), &[]) {
        return Some(b);
    }
    if matches!(
        machine,
        ElfMachine::X86_64 | ElfMachine::Aarch64 | ElfMachine::I386
    ) && !cfg!(target_os = "macos")
    {
        return which_in(tool, path.as_deref(), &[]);
    }
    None
}

/// Run `size -A` and `nm` on `elf`.
pub async fn inspect(elf: &Path, tc: &Toolchains) -> Result<MemoryReport, String> {
    let machine = sniff(elf).ok_or_else(|| {
        format!(
            "{} is not an ELF file — the inspector analyses firmware images (macOS/Windows host programs are Mach-O/PE)",
            elf.display()
        )
    })?;
    let size = find_binutil(tc, machine, "size").ok_or_else(|| {
        format!(
            "no `size` tool for {} found — install the board core (arduino-cli core install …)",
            machine.label()
        )
    })?;
    let out = ToolCommand::new(&size)
        .arg("-A")
        .arg(elf)
        .timeout(Duration::from_secs(30))
        .run()
        .await
        .map_err(|e| e.to_string())?;
    if !out.success() {
        return Err(format!("{}: {}", size.display(), out.stderr_lossy().trim()));
    }
    let sections = memory::parse_size_a(&out.stdout_lossy());
    let usage = memory::summarize(&sections);
    let mut tools = size.display().to_string();
    let mut symbols = Vec::new();
    if let Some(nm) = find_binutil(tc, machine, "nm") {
        let out = ToolCommand::new(&nm)
            .args(["-S", "--size-sort", "-C"])
            .arg(elf)
            .timeout(Duration::from_secs(60))
            .run()
            .await
            .map_err(|e| e.to_string())?;
        if out.success() {
            symbols = memory::parse_nm(&out.stdout_lossy());
            symbols.truncate(MAX_SYMBOLS);
        }
        tools.push_str(&format!(", {}", nm.display()));
    }
    Ok(MemoryReport {
        elf: elf.to_path_buf(),
        machine,
        sections,
        symbols,
        usage,
        tools,
    })
}

/// Resolve code addresses with `addr2line -pfiaC`.
pub async fn decode_addresses(
    tc: &Toolchains,
    elf: &Path,
    addrs: &[u64],
) -> Result<Vec<Frame>, String> {
    let machine = sniff(elf).ok_or("firmware ELF not found — build the sketch first")?;
    let a2l = find_binutil(tc, machine, "addr2line").ok_or_else(|| {
        format!(
            "no addr2line for {} — install the board core",
            machine.label()
        )
    })?;
    let out = ToolCommand::new(&a2l)
        .args(["-pfiaC", "-e"])
        .arg(elf)
        .args(
            addrs
                .iter()
                .take(esp_trace::MAX_ADDRESSES)
                .map(|a| format!("0x{a:08x}")),
        )
        .timeout(Duration::from_secs(20))
        .run()
        .await
        .map_err(|e| e.to_string())?;
    if !out.success() {
        return Err(out.stderr_lossy().trim().to_string());
    }
    Ok(esp_trace::parse_addr2line(&out.stdout_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_newest_elf_and_sniffs() {
        let d = tempfile::tempdir().unwrap();
        assert!(find_elf(d.path()).is_none());
        let sub = d.path().join("env");
        std::fs::create_dir_all(&sub).unwrap();
        let mut hdr = vec![0u8; 64];
        hdr[..4].copy_from_slice(b"\x7fELF");
        hdr[5] = 1;
        hdr[18] = 83;
        std::fs::write(sub.join("Blink.ino.elf"), &hdr).unwrap();
        std::fs::write(d.path().join("notes.txt"), "x").unwrap();
        let elf = find_elf(d.path()).unwrap();
        assert!(elf.ends_with("Blink.ino.elf"));
        assert_eq!(sniff(&elf), Some(ElfMachine::Avr));
        assert_eq!(sniff(&d.path().join("notes.txt")), None);
    }

    #[test]
    fn non_elf_is_explained() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.out");
        std::fs::write(&f, b"\xcf\xfa\xed\xfe0000000000000000000000").unwrap();
        let tc = Toolchains::default();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let err = rt.block_on(inspect(&f, &tc)).unwrap_err();
        assert!(err.contains("not an ELF"), "{err}");
    }
}
