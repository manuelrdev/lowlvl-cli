// SPDX-License-Identifier: Apache-2.0
//! A bounds-checked reader for 32-bit little-endian ELF executables: the
//! loadable segments, the entry point and symbol addresses.

pub const EM_AVR: u16 = 83;
pub const EM_RISCV: u16 = 243;

fn u16le(b: &[u8], o: usize) -> Result<u16, String> {
    b.get(o..o.saturating_add(2))
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| "truncated ELF".to_string())
}

fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o.saturating_add(4))
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "truncated ELF".to_string())
}

/// One PT_LOAD segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment<'a> {
    /// Load address (where the bytes are stored, e.g. in flash).
    pub paddr: u32,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Elf<'a> {
    bytes: &'a [u8],
    pub machine: u16,
    pub entry: u32,
    pub segments: Vec<Segment<'a>>,
}

impl<'a> Elf<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        if bytes.get(..4) != Some(b"\x7fELF") {
            return Err("not an ELF file".into());
        }
        if bytes.get(4) != Some(&1) || bytes.get(5) != Some(&1) {
            return Err("not a 32-bit little-endian ELF".into());
        }
        let phoff = u32le(bytes, 28)? as usize;
        let phentsize = u16le(bytes, 42)? as usize;
        let phnum = u16le(bytes, 44)? as usize;
        if phentsize < 32 || phnum > 64 {
            return Err("malformed ELF program headers".into());
        }
        let mut segments = Vec::new();
        for i in 0..phnum {
            let h = phoff.saturating_add(i * phentsize);
            if u32le(bytes, h)? != 1 {
                continue; // PT_LOAD only
            }
            let offset = u32le(bytes, h + 4)? as usize;
            let size = u32le(bytes, h + 16)? as usize;
            let data = bytes
                .get(offset..offset.saturating_add(size))
                .ok_or("truncated ELF segment")?;
            segments.push(Segment {
                paddr: u32le(bytes, h + 12)?,
                data,
            });
        }
        Ok(Self {
            bytes,
            machine: u16le(bytes, 18)?,
            entry: u32le(bytes, 24)?,
            segments,
        })
    }

    /// Address of a named symbol, if the file still has its symbol table.
    pub fn symbol(&self, name: &str) -> Option<u32> {
        let b = self.bytes;
        let shoff = u32le(b, 32).ok()? as usize;
        let size = u16le(b, 46).ok()? as usize;
        let count = u16le(b, 48).ok()? as usize;
        let field =
            |i: usize, o: usize| u32le(b, shoff.checked_add(i * size)?.checked_add(o)?).ok();
        for i in 0..count {
            if field(i, 4)? != 2 {
                continue; // SHT_SYMTAB only
            }
            let (off, len) = (field(i, 16)? as usize, field(i, 20)? as usize);
            let names = field(field(i, 24)? as usize, 16)? as usize;
            for sym in b.get(off..off.checked_add(len)?)?.as_chunks::<16>().0 {
                let at = names.checked_add(u32le(sym, 0).ok()? as usize)?;
                let end = at.checked_add(name.len())?;
                if u16le(sym, 14).ok()? != 0
                    && b.get(at..end) == Some(name.as_bytes())
                    && b.get(end) == Some(&0)
                {
                    return u32le(sym, 4).ok();
                }
            }
        }
        None
    }
}
