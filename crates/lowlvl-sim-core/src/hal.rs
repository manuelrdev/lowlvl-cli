// SPDX-License-Identifier: Apache-2.0
//! Virtual-HAL co-simulation for boards without an instruction-level core
//! (ESP32-C6/S3, RP2040, nRF52840, UNO R4, Mega): the sketch is compiled
//! with the host C++ compiler against `hal/*.h` and runs as a child process
//! that exchanges one text line per GPIO/serial/I2C event over its stdio.

use crate::demo::{Board, Demo};
use crate::part::McuDef;
use lowlvl_core::process::no_console;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;

/// The shim headers, written next to each build.
pub const SHIM: &[(&str, &str)] = &[
    ("lowlvl_hal.h", include_str!("../hal/lowlvl_hal.h")),
    ("Arduino.h", include_str!("../hal/Arduino.h")),
    ("Servo.h", include_str!("../hal/Servo.h")),
    ("Wire.h", include_str!("../hal/Wire.h")),
    ("SPI.h", include_str!("../hal/SPI.h")),
    (
        "Adafruit_NeoPixel.h",
        include_str!("../hal/Adafruit_NeoPixel.h"),
    ),
    ("LiquidCrystal.h", include_str!("../hal/LiquidCrystal.h")),
    ("hal_main.cpp", include_str!("../hal/hal_main.cpp")),
];

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// A program on `PATH` (with `.exe` on Windows).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(exe_name(name)))
        .find(|p| p.is_file())
}

/// A host C++ compiler that accepts GCC-style flags.
pub fn find_compiler() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LOWLVL_SIM_CXX").map(PathBuf::from)
        && p.is_file()
    {
        return Some(p);
    }
    ["clang++", "g++", "c++"].iter().find_map(|n| which(n))
}

/// Optional Espressif QEMU binaries, reported in the UI when installed.
pub fn find_qemu() -> Vec<PathBuf> {
    ["qemu-system-xtensa", "qemu-system-riscv32"]
        .iter()
        .filter_map(|n| which(n))
        .collect()
}

/// Sketch sources: the `.ino` tabs (main tab first, then alphabetical) and
/// any `.c`/`.cpp` files in the sketch folder.
fn sketch_sources(dir: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    let main = dir
        .file_name()
        .map(|n| format!("{}.ino", n.to_string_lossy()))
        .unwrap_or_default();
    let mut inos = Vec::new();
    let mut cpps = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for e in entries.flatten() {
        let p = e.path();
        match p.extension().and_then(|x| x.to_str()) {
            Some("ino") => inos.push(p),
            Some("cpp" | "c" | "cc") => cpps.push(p),
            _ => {}
        }
    }
    inos.sort_by_key(|p| {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        (name != main, name)
    });
    cpps.sort();
    if inos.is_empty() && cpps.is_empty() {
        return Err(format!("no .ino or .cpp files in {}", dir.display()));
    }
    Ok((inos, cpps))
}

/// A name for the new program. Earlier builds are removed, except one that
/// is still running on Windows, which locks its file.
fn free_exe(out_dir: &Path) -> PathBuf {
    let mut free = None;
    for i in 0..32 {
        let exe = out_dir.join(exe_name(&format!("firmware{i}")));
        let _ = std::fs::remove_file(&exe);
        if free.is_none() && !exe.exists() {
            free = Some(exe);
        }
    }
    free.unwrap_or_else(|| out_dir.join(exe_name("firmware")))
}

/// Compile a sketch folder (or a single `.ino`/`.cpp` file) for `mcu`.
/// Returns the executable and the compiler's output.
pub fn build(sketch: &Path, out_dir: &Path, mcu: &McuDef) -> Result<(PathBuf, String), String> {
    let cxx = find_compiler().ok_or(
        "no host C++ compiler (clang++ or g++) found; install one with \
         `lowlvl-cli setup-cpp`, or set LOWLVL_SIM_CXX",
    )?;
    let dir = if sketch.is_file() {
        sketch.parent().unwrap_or(Path::new(".")).to_path_buf()
    } else {
        sketch.to_path_buf()
    };
    let (inos, cpps) = sketch_sources(&dir)?;
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let shim = out_dir.join("hal");
    std::fs::create_dir_all(&shim).map_err(|e| e.to_string())?;
    for (name, src) in SHIM {
        std::fs::write(shim.join(name), src).map_err(|e| e.to_string())?;
    }
    let mut sources = Vec::new();
    if !inos.is_empty() {
        let mut text = String::new();
        for ino in &inos {
            let src =
                std::fs::read_to_string(ino).map_err(|e| format!("{}: {e}", ino.display()))?;
            // a C string literal: forward slashes, and no bare quote
            let name = ino
                .display()
                .to_string()
                .replace('\\', "/")
                .replace('"', "\\\"");
            text.push_str(&format!("#line 1 \"{name}\"\n"));
            text.push_str(&src);
            text.push('\n');
        }
        let shadow = lowlvl_core::ino::build(&text);
        let unit = out_dir.join("sketch.cpp");
        std::fs::write(&unit, shadow.text).map_err(|e| e.to_string())?;
        sources.push(unit);
    }
    sources.extend(cpps);
    sources.push(shim.join("hal_main.cpp"));
    let exe = free_exe(out_dir);
    let mut cmd = Command::new(&cxx);
    cmd.arg("-std=gnu++17")
        .arg("-O1")
        .arg("-w")
        .arg("-I")
        .arg(&shim)
        .arg("-I")
        .arg(&dir)
        .arg(format!("-DLOWLVL_LED={}", mcu.led_pin))
        .arg(format!("-DLOWLVL_A0={}", mcu.a0))
        .arg("-DARDUINO=10819")
        .arg("-DLOWLVL_SIM=1");
    if cfg!(windows) {
        // clang++ on Windows uses the MSVC STL, which refuses a clang older
        // than the one its Visual Studio release was tested with; the shim
        // needs nothing version-specific (MinGW g++ ignores the define)
        cmd.arg("-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH");
    }
    cmd.args(&sources).arg("-o").arg(&exe).stdin(Stdio::null());
    let out = no_console(&mut cmd)
        .output()
        .map_err(|e| format!("{}: {e}", cxx.display()))?;
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() || !exe.is_file() {
        return Err(if log.trim().is_empty() {
            "the host compiler failed".into()
        } else {
            log
        });
    }
    Ok((exe, log))
}

/// One line from a running virtual-HAL program.
#[derive(Debug, Clone, PartialEq)]
pub enum HalMsg {
    Hello,
    Mode {
        pin: u8,
        mode: u8,
    },
    Write {
        t_us: u64,
        pin: u8,
        high: bool,
    },
    Pwm {
        t_us: u64,
        pin: u8,
        duty: u8,
    },
    Serial(Vec<u8>),
    Baud(u32),
    Servo {
        pin: u8,
        us: u32,
    },
    Tone {
        pin: u8,
        hz: u32,
        /// How long to play, in ms (0 = until `noTone`).
        ms: u64,
    },
    Pixels {
        pin: u8,
        rgb: Vec<[u8; 3]>,
    },
    Spi(u8),
    Attach {
        pin: u8,
        mode: u8,
    },
    /// Requests: the program waits for the reply.
    ReadDigital(u8),
    ReadAnalog(u8),
    I2cWrite {
        addr: u8,
        data: Vec<u8>,
    },
    I2cRead {
        addr: u8,
        n: u8,
    },
    Delay(u64),
    Sync(u64),
    Query,
    PulseIn {
        pin: u8,
        high: bool,
        timeout_us: u64,
    },
    /// Text the program wrote to stderr.
    Log(String),
    Exited,
}

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len() / 2)
        .filter_map(|i| u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok())
        .collect()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Parse one protocol line (`None` for anything unknown).
pub fn parse_line(line: &str) -> Option<HalMsg> {
    let mut it = line.split_ascii_whitespace();
    let tag = it.next()?;
    let mut num = || it.next()?.parse::<u64>().ok();
    Some(match tag {
        "H" => HalMsg::Hello,
        "M" => HalMsg::Mode {
            pin: num()? as u8,
            mode: num()? as u8,
        },
        "W" => HalMsg::Write {
            t_us: num()?,
            pin: num()? as u8,
            high: num()? != 0,
        },
        "P" => HalMsg::Pwm {
            t_us: num()?,
            pin: num()? as u8,
            duty: num()?.min(255) as u8,
        },
        "B" => HalMsg::Baud(num()?.min(u32::MAX as u64) as u32),
        "S" => HalMsg::Servo {
            pin: num()? as u8,
            us: num()?.min(100_000) as u32,
        },
        "F" => HalMsg::Tone {
            pin: num()? as u8,
            hz: num()?.min(1_000_000) as u32,
            ms: num().unwrap_or(0),
        },
        "X" => HalMsg::Attach {
            pin: num()? as u8,
            mode: num()? as u8,
        },
        "R" => HalMsg::ReadDigital(num()? as u8),
        "A" => HalMsg::ReadAnalog(num()? as u8),
        "D" => HalMsg::Delay(num()?),
        "Y" => HalMsg::Sync(num()?),
        "Q" => HalMsg::Query,
        "U" => HalMsg::PulseIn {
            pin: num()? as u8,
            high: num()? != 0,
            timeout_us: num()?,
        },
        "IR" => HalMsg::I2cRead {
            addr: num()? as u8,
            n: num()?.min(255) as u8,
        },
        _ => {
            let rest = line.get(tag.len()..)?.trim();
            match tag {
                "T" => HalMsg::Serial(unhex(rest)),
                "Z" => HalMsg::Spi(*unhex(rest).first()?),
                "N" => {
                    let (pin, data) = rest.split_once(' ')?;
                    let bytes = unhex(data.trim());
                    HalMsg::Pixels {
                        pin: pin.parse().ok()?,
                        rgb: bytes.as_chunks::<3>().0.to_vec(),
                    }
                }
                "IW" => {
                    let (addr, data) = rest.split_once(' ')?;
                    HalMsg::I2cWrite {
                        addr: addr.parse().ok()?,
                        data: unhex(data.trim()),
                    }
                }
                _ => return None,
            }
        }
    })
}

/// A running virtual-HAL program.
pub struct HalProcess {
    program: Program,
    pub rx: mpsc::Receiver<HalMsg>,
}

enum Program {
    Child(Child, ChildStdin),
    /// A built-in program; it ends when this sender is dropped.
    Demo(Option<mpsc::Sender<String>>),
}

impl HalProcess {
    /// Start a built-in program.
    pub fn demo(demo: Demo, a0: u8) -> Result<Self, String> {
        let (tx, rx) = mpsc::sync_channel(4096);
        let (reply, replies) = mpsc::channel();
        std::thread::Builder::new()
            .name("demo program".into())
            .spawn(move || crate::demo::run(demo, a0, Board { tx, rx: replies }))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            program: Program::Demo(Some(reply)),
            rx,
        })
    }

    pub fn spawn(exe: &Path) -> Result<Self, String> {
        let mut cmd = Command::new(exe);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = no_console(&mut cmd)
            .spawn()
            .map_err(|e| format!("{}: {e}", exe.display()))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (tx, rx) = mpsc::sync_channel(4096);
        let err_tx = tx.clone();
        std::thread::Builder::new()
            .name("hal stdout".into())
            .spawn(move || {
                let mut r = BufReader::new(stdout);
                let mut line = String::new();
                loop {
                    line.clear();
                    match r.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) if line.len() > 1 << 20 => break,
                        Ok(_) => {
                            if let Some(m) = parse_line(line.trim_end())
                                && tx.send(m).is_err()
                            {
                                return;
                            }
                        }
                    }
                }
                let _ = tx.send(HalMsg::Exited);
            })
            .map_err(|e| e.to_string())?;
        std::thread::Builder::new()
            .name("hal stderr".into())
            .spawn(move || {
                let mut text = String::new();
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if text.len() < 4096 {
                        text.push_str(&line);
                        text.push('\n');
                    }
                }
                if !text.is_empty() {
                    let _ = err_tx.send(HalMsg::Log(text));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            program: Program::Child(child, stdin),
            rx,
        })
    }

    /// Send one reply line.
    pub fn reply(&mut self, line: &str) {
        match &mut self.program {
            Program::Child(_, stdin) => {
                let _ = stdin.write_all(line.as_bytes());
                let _ = stdin.write_all(b"\n");
                let _ = stdin.flush();
            }
            Program::Demo(tx) => {
                if let Some(tx) = tx {
                    let _ = tx.send(line.into());
                }
            }
        }
    }

    pub fn kill(&mut self) {
        match &mut self.program {
            Program::Child(child, _) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            Program::Demo(tx) => *tx = None,
        }
    }
}

impl Drop for HalProcess {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_protocol_lines() {
        assert_eq!(parse_line("H lowlvl-hal 1"), Some(HalMsg::Hello));
        assert_eq!(
            parse_line("W 1500 13 1"),
            Some(HalMsg::Write {
                t_us: 1500,
                pin: 13,
                high: true
            })
        );
        assert_eq!(
            parse_line("T 68690d0a"),
            Some(HalMsg::Serial(b"hi\r\n".to_vec()))
        );
        assert_eq!(
            parse_line("IW 60 00af"),
            Some(HalMsg::I2cWrite {
                addr: 60,
                data: vec![0x00, 0xAF]
            })
        );
        assert_eq!(
            parse_line("N 6 ff000000ff00"),
            Some(HalMsg::Pixels {
                pin: 6,
                rgb: vec![[255, 0, 0], [0, 255, 0]]
            })
        );
        assert_eq!(parse_line("D 1000"), Some(HalMsg::Delay(1000)));
        assert_eq!(parse_line("bogus"), None);
        assert_eq!(parse_line("W x"), None);
    }
}
