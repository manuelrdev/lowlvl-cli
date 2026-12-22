// SPDX-License-Identifier: Apache-2.0
//! Firmware loaders: Intel HEX and 32-bit little-endian AVR ELF.

use super::FLASH_BYTES;
use crate::elf::{EM_AVR, Elf};

/// Parse Intel HEX into a flash image.
pub fn parse_hex(src: &str) -> Result<Vec<u8>, String> {
    let mut image = vec![0xFFu8; FLASH_BYTES];
    let mut used = 0usize;
    let mut base = 0usize;
    for (n, line) in src.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let err = |m: &str| format!("HEX line {}: {m}", n + 1);
        let hex = line.strip_prefix(':').ok_or_else(|| err("missing ':'"))?;
        if !hex.is_ascii() {
            return Err(err("not hexadecimal"));
        }
        if hex.len() < 10 || hex.len() % 2 != 0 {
            return Err(err("bad length"));
        }
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<_, _>>()
            .map_err(|_| err("not hexadecimal"))?;
        let count = bytes[0] as usize;
        if bytes.len() != count + 5 {
            return Err(err("byte count mismatch"));
        }
        if bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0 {
            return Err(err("checksum mismatch"));
        }
        let addr = (bytes[1] as usize) << 8 | bytes[2] as usize;
        let data = &bytes[4..4 + count];
        match bytes[3] {
            0 => {
                let start = base + addr;
                let end = start + count;
                if end > FLASH_BYTES {
                    return Err(err("data beyond the 32 KiB flash"));
                }
                image[start..end].copy_from_slice(data);
                used = used.max(end);
            }
            1 => break,
            2 if count == 2 => base = ((data[0] as usize) << 8 | data[1] as usize) << 4,
            4 if count == 2 => base = ((data[0] as usize) << 8 | data[1] as usize) << 16,
            3 | 5 => {}
            _ => return Err(err("unsupported record type")),
        }
    }
    if used == 0 {
        return Err("HEX file contains no data".into());
    }
    image.truncate(used);
    Ok(image)
}

/// Load the flash-resident segments of an AVR ELF.
pub fn parse_elf(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let elf = Elf::parse(bytes)?;
    if elf.machine != EM_AVR {
        return Err("ELF is not for AVR (e_machine ≠ 83)".into());
    }
    let mut image = vec![0xFFu8; FLASH_BYTES];
    let mut used = 0usize;
    for seg in &elf.segments {
        let start = seg.paddr as usize;
        // flash lives below 0x800000; RAM and EEPROM images are above it
        if start >= 0x80_0000 || seg.data.is_empty() {
            continue;
        }
        let end = start
            .checked_add(seg.data.len())
            .filter(|e| *e <= FLASH_BYTES)
            .ok_or("ELF segment beyond the 32 KiB flash")?;
        image[start..end].copy_from_slice(seg.data);
        used = used.max(end);
    }
    if used == 0 {
        return Err("ELF has no flash segments".into());
    }
    image.truncate(used);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_records_and_errors() {
        let img = parse_hex(":0400000001020304F2\n:00000001FF\n").unwrap();
        assert_eq!(img, vec![1, 2, 3, 4]);
        assert!(
            parse_hex(":0400000001020304F3\n")
                .unwrap_err()
                .contains("checksum")
        );
        assert!(parse_hex("garbage").is_err());
        assert!(parse_hex(":éééééééé\n").is_err());
        assert!(parse_hex(":00000001FF\n").is_err());
    }

    #[test]
    fn hex_and_elf_of_the_same_build_match() {
        let hex = parse_hex(include_str!("../../testdata/blink-serial.hex")).unwrap();
        let elf = parse_elf(include_bytes!("../../testdata/blink-serial.elf")).unwrap();
        assert_eq!(hex, elf);
        assert!(parse_elf(b"\x7fELF").is_err());
        assert!(parse_elf(b"not an elf").is_err());
    }
}
