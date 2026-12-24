// SPDX-License-Identifier: Apache-2.0
//! Firmware: cross-compiled and run on the simulated ATmega328P or RV32I
//! machine. A list of steps lets time pass, touches the inputs, and states
//! what has to be true.

use super::host::excerpt;
use super::{Check, Context, Error};
use crate::proc;
use crate::tools::sibling;
use crate::units;
use lowlvl_sim_core::avr::{CLOCK_HZ, PinDrive, load};
use lowlvl_sim_core::devices::{SpiRegisters, bme280};
use lowlvl_sim_core::elf::Elf;
use lowlvl_sim_core::part::catalog;
use lowlvl_sim_core::project::{Placed, Project};
use lowlvl_sim_core::rv32::{Rv32, Stop};
use lowlvl_sim_core::sim::{Firmware, Sim};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const BUILD_LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Target {
    Atmega328p,
    Rv32i,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harness {
    target: Target,
    /// Link with the Arduino core (`Arduino.h`, `setup()`, `loop()`).
    #[serde(default)]
    arduino: bool,
    /// The student's files: .ino, .c, .cpp or .S.
    sources: Vec<String>,
    /// More sources, from `tests/`.
    #[serde(default)]
    tests: Vec<String>,
    /// Linker script: the student's, or `tests/…`.
    linker_script: Option<String>,
    #[serde(default)]
    cflags: Vec<String>,
    /// A .lsim circuit in `tests/`; without one, a bare Arduino UNO.
    circuit: Option<String>,
    /// Connect a BME280 to the SPI pins, with this chip-select pin.
    bme280_spi_cs: Option<usize>,
    step: Vec<Step>,
}

/// One step: first the action, then the wait, then the expectation.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Step {
    /// Needed when the step expects something.
    name: String,
    // ---- actions
    /// Forget serial output and pin edges seen so far.
    clear: bool,
    send: Option<String>,
    /// Press or release a part of the circuit, by part id or `#uid`.
    press: Option<String>,
    release: Option<String>,
    set: Option<Set>,
    /// RISC-V: levels on the GPIO inputs.
    gpio_in: Option<u32>,
    // ---- time
    run_ms: f64,
    /// RISC-V: instructions to run at most.
    run_cycles: u64,
    // ---- expectations
    serial_contains: Option<String>,
    serial_equals: Option<String>,
    level: Option<Level>,
    pwm: Option<Pwm>,
    toggles: Option<Toggles>,
    period: Option<Period>,
    memory: Option<Memory>,
    wdt_resets: Option<u32>,
    /// RISC-V: ended with `ecall` and this value in `a0`.
    exit_code: Option<u32>,
    gpio_out: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Set {
    part: String,
    prop: String,
    value: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Level {
    pin: u8,
    high: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pwm {
    pin: u8,
    /// Percent.
    duty: f64,
    hz: Option<f64>,
    #[serde(default = "five_percent")]
    tolerance: f64,
}

/// How often an output changed since the last `clear`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Toggles {
    pin: u8,
    min: usize,
    max: usize,
}

/// Mean time between rising edges since the last `clear`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Period {
    pin: u8,
    ms: f64,
    #[serde(default = "five_percent")]
    tolerance: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Memory {
    /// A global variable, or an address such as `0x24`.
    at: String,
    /// Bytes: 1, 2 or 4 (little endian).
    size: usize,
    value: u32,
    /// Compare only these bits.
    #[serde(default = "all_bits")]
    mask: u32,
}

fn five_percent() -> f64 {
    0.05
}

fn all_bits() -> u32 {
    u32::MAX
}

impl Step {
    fn expects(&self) -> bool {
        self.serial_contains.is_some()
            || self.serial_equals.is_some()
            || self.level.is_some()
            || self.pwm.is_some()
            || self.toggles.is_some()
            || self.period.is_some()
            || self.memory.is_some()
            || self.wdt_resets.is_some()
            || self.exit_code.is_some()
            || self.gpio_out.is_some()
    }

    /// Something this target cannot do.
    fn misplaced(&self, target: Target) -> bool {
        match target {
            Target::Atmega328p => {
                self.gpio_in.is_some()
                    || self.run_cycles > 0
                    || self.exit_code.is_some()
                    || self.gpio_out.is_some()
            }
            Target::Rv32i => {
                self.press.is_some()
                    || self.release.is_some()
                    || self.set.is_some()
                    || self.run_ms > 0.0
                    || self.level.is_some()
                    || self.pwm.is_some()
                    || self.toggles.is_some()
                    || self.period.is_some()
                    || self.wdt_resets.is_some()
            }
        }
    }
}

pub fn validate(h: &Harness) -> Result<(), String> {
    let avr_only = h.arduino || h.circuit.is_some() || h.bme280_spi_cs.is_some();
    if h.target == Target::Rv32i && avr_only {
        return Err("arduino, circuit and bme280_spi_cs need target = \"atmega328p\"".into());
    }
    if h.target == Target::Rv32i && h.linker_script.is_none() {
        return Err("rv32i needs a linker_script".into());
    }
    if !h.step.iter().any(Step::expects) {
        return Err("no step expects anything".into());
    }
    for (i, s) in h.step.iter().enumerate() {
        if s.expects() && s.name.is_empty() {
            return Err(format!("step {} needs a name", i + 1));
        }
        if s.misplaced(h.target) {
            return Err(format!("step {}: not available on this target", i + 1));
        }
    }
    let paths = h.sources.iter().chain(&h.tests).chain(&h.linker_script);
    match paths.into_iter().find(|p| !crate::manifest::safe_path(p)) {
        Some(p) => Err(format!("unsafe path {p:?}")),
        None => Ok(()),
    }
}

pub fn run(ctx: &Context, h: &Harness) -> Result<Vec<Check>, Error> {
    let elf = build(ctx, h)?;
    let elf = std::fs::read(&elf).map_err(|e| Error::Exercise(e.to_string()))?;
    match h.target {
        Target::Atmega328p => run_avr(ctx, h, &elf),
        Target::Rv32i => run_rv32(h, &elf),
    }
}

/// Build a student's ATmega328P program; the .elf file.
pub fn compile_avr(ctx: &Context, sources: &[String], arduino: bool) -> Result<Vec<u8>, Error> {
    let h = Harness {
        target: Target::Atmega328p,
        arduino,
        sources: sources.to_vec(),
        tests: Vec::new(),
        linker_script: None,
        cflags: Vec::new(),
        circuit: None,
        bme280_spi_cs: None,
        step: Vec::new(),
    };
    std::fs::read(build(ctx, &h)?).map_err(|e| Error::Exercise(e.to_string()))
}

// ------------------------------------------------------------------- build

const AVR: &[&str] = &["-mmcu=atmega328p", "-DF_CPU=16000000UL"];
const _: () = assert!(CLOCK_HZ == 16_000_000, "F_CPU above has to match");
const ARDUINO: &[&str] = &["-DARDUINO=10819", "-DARDUINO_AVR_UNO", "-DARDUINO_ARCH_AVR"];
const SECTIONS: &[&str] = &["-Os", "-g", "-ffunction-sections", "-fdata-sections"];
const CXX: &[&str] = &["-fno-exceptions", "-fno-rtti", "-fno-threadsafe-statics"];

fn is_cpp(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()), Some("cpp" | "cc"))
}

fn build(ctx: &Context, h: &Harness) -> Result<PathBuf, Error> {
    let gcc = match h.target {
        Target::Atmega328p => ctx.tools.avr_gcc().ok_or_else(|| {
            Error::MissingTool(
                "avr-gcc was not found. Install \"Arduino AVR Boards\" in lowlvl-cli's Boards Manager, or your system's gcc-avr and avr-libc packages".into(),
            )
        })?,
        Target::Rv32i => ctx.tools.riscv_gcc().ok_or_else(|| {
            Error::MissingTool(
                "no RISC-V compiler was found. Install riscv64-unknown-elf-gcc with your system's package manager, or the esp32 boards in lowlvl-cli's Boards Manager".into(),
            )
        })?,
    };
    let cxx = sibling(&gcc, "g++");
    let tests = ctx.scratch.join("tests");
    let mut includes = vec![
        PathBuf::from("."),
        tests.clone(),
        ctx.scratch.join("support"),
    ];
    let mut sources = Vec::new();
    let mut text = String::new();
    for f in &h.sources {
        let src = ctx.read(f)?;
        text.push_str(&src);
        if f.ends_with(".ino") {
            // what the Arduino IDE does: prototypes, and #include <Arduino.h>
            let shadow = lowlvl_core::ino::build(&format!("#line 1 \"{f}\"\n{src}"));
            let unit = ctx.scratch.join(format!("{}.cpp", f.replace('/', "_")));
            std::fs::write(&unit, format!("#include <Arduino.h>\n{}", shadow.text))
                .map_err(|e| Error::Exercise(e.to_string()))?;
            sources.push(unit);
        } else {
            sources.push(PathBuf::from(f));
        }
    }
    sources.extend(h.tests.iter().map(|t| tests.join(t)));

    let mut common: Vec<&str> = SECTIONS.to_vec();
    match h.target {
        Target::Atmega328p => common.extend(AVR),
        Target::Rv32i => common.extend([
            "-march=rv32i",
            "-mabi=ilp32",
            "-ffreestanding",
            "-fno-builtin",
            "-msmall-data-limit=0",
        ]),
    }
    let mut libs = Vec::new();
    if h.arduino {
        let core = ctx.tools.arduino_core().ok_or_else(|| {
            Error::MissingTool(
                "the Arduino AVR core (Arduino.h) was not found. Install \"Arduino AVR Boards\" in lowlvl-cli's Boards Manager".into(),
            )
        })?;
        common.extend(ARDUINO);
        includes.push(core.root.join("cores/arduino"));
        includes.push(core.root.join("variants/standard"));
        for lib in ["SPI", "Wire", "EEPROM", "SoftwareSerial"] {
            if text.contains(&format!("<{lib}.h>")) || text.contains(&format!("\"{lib}.h\"")) {
                let dir = core.root.join("libraries").join(lib).join("src");
                sources.extend(code_files(&dir));
                sources.extend(code_files(&dir.join("utility")));
                includes.push(dir);
            }
        }
        libs.push(arduino_archive(ctx, &gcc, &core, &common)?);
    } else {
        common.extend(["-Wall", "-Wextra", "-Werror"]);
    }

    let compile = |src: &Path, obj: &Path| {
        let mut cmd = Command::new(if is_cpp(src) { &cxx } else { &gcc });
        cmd.current_dir(ctx.dir).args(&common);
        if is_cpp(src) {
            cmd.args(["-std=gnu++17"]).args(CXX);
        }
        cmd.args(&h.cflags);
        for d in &includes {
            cmd.arg("-I").arg(d);
        }
        cmd.arg("-c").arg(src).arg("-o").arg(obj);
        proc::run(&mut cmd, BUILD_LIMIT)
    };
    let objects = compile_all(&sources, ctx.scratch, &compile)
        .map_err(|e| Error::Student(format!("it does not compile:\n{}", tidy(ctx, &e))))?;

    let elf = ctx.scratch.join("firmware.elf");
    let mut link = Command::new(&gcc);
    link.current_dir(ctx.dir)
        .args(&common)
        .arg("-Wl,--gc-sections");
    if let Some(script) = &h.linker_script {
        let own = script.strip_prefix("tests/").map(|s| tests.join(s));
        link.arg("-T").arg(own.unwrap_or_else(|| script.into()));
        link.arg("-nostartfiles");
    }
    if h.target == Target::Rv32i {
        link.args(["-nostdlib", "-Wl,--no-relax"]);
    }
    link.args(&objects).args(&libs);
    link.args(if h.target == Target::Rv32i {
        &["-lgcc"][..]
    } else {
        &["-lm"]
    });
    link.arg("-o").arg(&elf);
    let out = proc::run(&mut link, BUILD_LIMIT).map_err(Error::Exercise)?;
    if !out.ok() {
        return Err(Error::Student(format!(
            "it does not link:\n{}",
            tidy(ctx, &out.stderr)
        )));
    }
    Ok(elf)
}

fn tidy(ctx: &Context, text: &str) -> String {
    excerpt(&ctx.shorten(text), 30)
}

fn code_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let ext = p.extension().and_then(|e| e.to_str());
                    matches!(ext, Some("c" | "cpp" | "S"))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Compile in parallel; the first error (in source order) wins.
fn compile_all(
    sources: &[PathBuf],
    out: &Path,
    compile: &(impl Fn(&Path, &Path) -> Result<proc::Output, String> + Sync),
) -> Result<Vec<PathBuf>, String> {
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<_> = std::thread::scope(|s| {
        let work = || {
            let mut done = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(src) = sources.get(i) else {
                    return done;
                };
                let name = src.file_name().unwrap_or_default().to_string_lossy();
                let obj = out.join(format!("{i:03}-{name}.o"));
                let r = compile(src, &obj).and_then(|o| {
                    if o.ok() {
                        Ok(obj)
                    } else {
                        Err(format!("{}{}", o.stderr, o.stdout))
                    }
                });
                done.push((i, r));
            }
        };
        let handles: Vec<_> = (0..workers.min(sources.len()))
            .map(|_| s.spawn(work))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let mut results = results;
    results.sort_by_key(|r| r.0);
    if results.len() != sources.len() {
        return Err("a compile job crashed".into());
    }
    results.into_iter().map(|r| r.1).collect()
}

/// The Arduino core as a static library, built once per core and compiler.
fn arduino_archive(
    ctx: &Context,
    gcc: &Path,
    core: &crate::tools::ArduinoCore,
    flags: &[&str],
) -> Result<PathBuf, Error> {
    let broken = |e: String| Error::Exercise(format!("building the Arduino core: {e}"));
    // the compiler's folder names its version
    let mut key = 0xcbf2_9ce4_8422_2325u64;
    for b in format!("{}|{}|{flags:?}", gcc.display(), core.root.display()).bytes() {
        key = (key ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    let dir = &ctx.tools.cache;
    let archive = dir.join(format!("arduino-avr-{}-{key:016x}.a", core.version));
    if archive.is_file() {
        return Ok(archive);
    }
    std::fs::create_dir_all(dir).map_err(|e| broken(e.to_string()))?;
    let work = tempfile::tempdir_in(dir).map_err(|e| broken(e.to_string()))?;
    let src = core.root.join("cores/arduino");
    let cxx = sibling(gcc, "g++");
    let compile = |file: &Path, obj: &Path| {
        let mut cmd = Command::new(if is_cpp(file) { &cxx } else { gcc });
        cmd.args(flags).arg("-w");
        if is_cpp(file) {
            cmd.arg("-std=gnu++11").args(CXX);
        }
        for d in ["cores/arduino", "variants/standard"] {
            cmd.arg("-I").arg(core.root.join(d));
        }
        cmd.arg("-c").arg(file).arg("-o").arg(obj);
        proc::run(&mut cmd, BUILD_LIMIT)
    };
    let objects = compile_all(&code_files(&src), work.path(), &compile).map_err(broken)?;
    let tmp = work.path().join("core.a");
    let mut ar = Command::new(sibling(gcc, "ar"));
    ar.arg("rcs").arg(&tmp).args(&objects);
    let out = proc::run(&mut ar, BUILD_LIMIT).map_err(broken)?;
    if !out.ok() {
        return Err(broken(out.stderr));
    }
    // complete or absent, even with two checks running at once
    std::fs::rename(&tmp, &archive).map_err(|e| broken(e.to_string()))?;
    Ok(archive)
}

// ------------------------------------------------------------ expectations

fn serial_checks(s: &Step, got: &[u8], checks: &mut Vec<Check>) {
    let got = String::from_utf8_lossy(got).replace('\r', "");
    let shown = || {
        let tail: String = {
            let n = got.chars().count();
            got.chars().skip(n.saturating_sub(200)).collect()
        };
        if tail.is_empty() {
            "nothing".into()
        } else {
            format!("{tail:?}")
        }
    };
    if let Some(want) = &s.serial_contains {
        let detail = format!("the serial port sent {}, without {want:?}", shown());
        checks.push(Check::new(&s.name, got.contains(want.as_str()), detail));
    }
    if let Some(want) = &s.serial_equals {
        let detail = format!("the serial port sent {}, expected {want:?}", shown());
        checks.push(Check::new(&s.name, got == *want, detail));
    }
}

fn memory_check(name: &str, m: &Memory, bytes: Option<&[u8]>) -> Check {
    let Some(b) = bytes else {
        return Check::new(
            name,
            false,
            format!("there is no `{}` in the program", m.at),
        );
    };
    let got = b.iter().rev().fold(0u32, |v, b| v << 8 | *b as u32);
    let mut detail = format!(
        "{} is {got} ({got:#x}), expected {} ({:#x})",
        m.at, m.value, m.value
    );
    if m.mask != u32::MAX {
        detail.push_str(&format!(" in the bits {:#x}", m.mask));
    }
    Check::new(name, (got ^ m.value) & m.mask == 0, detail)
}

/// Address of a variable, or a number.
fn address(elf: &[u8], at: &str) -> Option<u32> {
    if at.starts_with(|c: char| c.is_ascii_digit()) {
        return units::parse(at, "").ok().map(|v| v as u32);
    }
    Elf::parse(elf).ok()?.symbol(at)
}

// --------------------------------------------------------------- ATmega328P

fn bare_uno() -> Project {
    let mut p = Project::default();
    let uid = p.uid();
    p.parts.push(Placed {
        uid,
        part: "arduino-uno-r3".into(),
        ..Default::default()
    });
    p
}

fn part_uid(sim: &Sim, at: &str) -> Result<u32, Error> {
    sim.project
        .parts
        .iter()
        .find(|p| match at.strip_prefix('#') {
            Some(uid) => uid.parse() == Ok(p.uid),
            None => p.part == at,
        })
        .map(|p| p.uid)
        .ok_or_else(|| Error::Exercise(format!("the circuit has no {at}")))
}

fn run_avr(ctx: &Context, h: &Harness, elf: &[u8]) -> Result<Vec<Check>, Error> {
    let project = match &h.circuit {
        None => bare_uno(),
        Some(f) => {
            let src = std::fs::read_to_string(ctx.scratch.join("tests").join(f))
                .map_err(|e| Error::Exercise(format!("{f}: {e}")))?;
            Project::parse(&src).map_err(|e| Error::Exercise(format!("{f}: {e}")))?
        }
    };
    let mut sim = Sim::new(catalog());
    sim.open(project);
    let image = load::parse_elf(elf).map_err(Error::Student)?;
    sim.load(Firmware::Image(image)).map_err(Error::Exercise)?;
    if let (Some(cs), Some(cpu)) = (h.bme280_spi_cs, sim.avr_mut()) {
        let chip = bme280(0x77, 24.0, 45.0, 1013.25);
        cpu.attach_spi(cs, Box::new(SpiRegisters::new(chip)));
    }
    sim.edge_log = Some(Vec::new());
    let mut serial: Vec<u8> = Vec::new();
    let mut checks = Vec::new();
    for s in &h.step {
        if s.clear {
            serial.clear();
            sim.edge_log = Some(Vec::new());
        }
        if let Some(t) = &s.send {
            sim.serial_input(t.as_bytes());
        }
        for (part, down) in [(&s.press, true), (&s.release, false)] {
            if let Some(part) = part {
                let uid = part_uid(&sim, part)?;
                sim.press(uid, down);
            }
        }
        if let Some(set) = &s.set {
            let uid = part_uid(&sim, &set.part)?;
            let mut p = sim.project.clone();
            if let Some(part) = p.part_mut(uid) {
                part.props.insert(set.prop.clone(), set.value.clone());
            }
            sim.set_project(p);
        }
        let end = sim.time + s.run_ms * 1e-3;
        while sim.running && sim.time < end - 1e-9 {
            sim.advance((end - sim.time).min(0.01));
        }
        serial.extend(sim.take_serial());
        avr_step(s, &sim, elf, &serial, &mut checks);
        if !sim.running {
            break;
        }
    }
    let faults: Vec<&str> = sim
        .faults
        .iter()
        .filter(|f| f.severe)
        .map(|f| f.message.as_str())
        .collect();
    if !faults.is_empty() || !sim.running {
        checks.push(Check::new("runs without a fault", false, faults.join("; ")));
    }
    Ok(checks)
}

fn avr_step(s: &Step, sim: &Sim, elf: &[u8], serial: &[u8], checks: &mut Vec<Check>) {
    serial_checks(s, serial, checks);
    let Some(cpu) = sim.avr() else { return };
    let edges = |pin: u8| {
        sim.edge_log
            .iter()
            .flatten()
            .filter(move |e| e.1 == pin)
            .map(|e| (e.0, e.2))
    };
    if let Some(l) = &s.level {
        let got = cpu.pin_drive(l.pin as usize);
        let word = |high| if high { "HIGH" } else { "LOW" };
        let detail = match got {
            PinDrive::Output(high) => format!("pin {} is {}", l.pin, word(high)),
            PinDrive::Input { .. } => format!("pin {} is still an input", l.pin),
            PinDrive::Pwm { .. } => format!("pin {} is a PWM signal", l.pin),
        };
        let detail = format!("{detail}, expected {}", word(l.high));
        checks.push(Check::new(&s.name, got == PinDrive::Output(l.high), detail));
    }
    if let Some(p) = &s.pwm {
        let got = match cpu.pin_drive(p.pin as usize) {
            PinDrive::Pwm { duty, hz } => Some((duty as f64 * 100.0, hz as f64)),
            _ => None,
        };
        let ok = got.is_some_and(|(duty, hz)| {
            (duty - p.duty).abs() <= p.tolerance * 100.0
                && p.hz.is_none_or(|want| units::close(hz, want, p.tolerance))
        });
        let detail = match got {
            Some((duty, hz)) => format!(
                "pin {} runs at {duty:.1} % and {}, expected {} %{}",
                p.pin,
                units::show(hz, "Hz"),
                p.duty,
                p.hz.map(|h| format!(" at {}", units::show(h, "Hz")))
                    .unwrap_or_default()
            ),
            None => format!("pin {} has no PWM output", p.pin),
        };
        checks.push(Check::new(&s.name, ok, detail));
    }
    if let Some(t) = &s.toggles {
        let n = edges(t.pin).count();
        let ok = (t.min..=t.max).contains(&n);
        let detail = format!(
            "pin {} changed {n} times, expected {} to {}",
            t.pin, t.min, t.max
        );
        checks.push(Check::new(&s.name, ok, detail));
    }
    if let Some(p) = &s.period {
        let up: Vec<f64> = edges(p.pin).filter(|e| e.1).map(|e| e.0).collect();
        let got = (up.len() >= 2).then(|| (up[up.len() - 1] - up[0]) / (up.len() - 1) as f64);
        let ok = got.is_some_and(|g| units::close(g, p.ms * 1e-3, p.tolerance));
        let got = got.map_or("no repeating signal".into(), |g| units::show(g, "s"));
        let detail = format!("pin {}: {got}, expected {} ms", p.pin, p.ms);
        checks.push(Check::new(&s.name, ok, detail));
    }
    if let Some(m) = &s.memory {
        // avr-gcc puts data space at 0x800000
        let bytes = address(elf, &m.at).and_then(|a| cpu.peek((a & 0xFFFF) as usize, m.size));
        checks.push(memory_check(&s.name, m, bytes));
    }
    if let Some(want) = s.wdt_resets {
        let got = cpu.wdt_resets;
        let detail = format!("the watchdog reset the chip {got} times, expected {want}");
        checks.push(Check::new(&s.name, got == want, detail));
    }
}

// -------------------------------------------------------------------- RV32I

fn run_rv32(h: &Harness, elf: &[u8]) -> Result<Vec<Check>, Error> {
    let mut m = Rv32::new();
    m.load_elf(elf).map_err(Error::Student)?;
    let mut stop = None;
    let mut seen = 0;
    let mut checks = Vec::new();
    for s in &h.step {
        if s.clear {
            seen = m.uart_out.len();
        }
        if let Some(t) = &s.send {
            m.send_serial(t.as_bytes());
        }
        if let Some(v) = s.gpio_in {
            m.gpio_in = v;
        }
        let ended = matches!(stop, Some(Stop::Ecall | Stop::Ebreak | Stop::Fault(_)));
        if s.run_cycles > 0 && !ended {
            stop = Some(m.run(s.run_cycles));
        }
        serial_checks(s, &m.uart_out[seen.min(m.uart_out.len())..], &mut checks);
        if let Some(want) = s.exit_code {
            let got = m.reg(10);
            let detail = match &stop {
                Some(Stop::Ecall) => {
                    format!("a0 is {got} ({got:#x}), expected {want} ({want:#x})")
                }
                Some(Stop::Ebreak) => "the program stopped at an ebreak".into(),
                Some(Stop::Fault(e)) => format!("the program crashed: {e}"),
                _ => format!(
                    "the program was still running after {} instructions: is there an endless loop?",
                    m.cycles
                ),
            };
            let ok = stop == Some(Stop::Ecall) && got == want;
            checks.push(Check::new(&s.name, ok, detail));
        }
        if let Some(want) = s.gpio_out {
            let got = m.gpio_out & m.gpio_dir;
            let detail = format!("the GPIO outputs are {got:#x}, expected {want:#x}");
            checks.push(Check::new(&s.name, got == want, detail));
        }
        if let Some(mem) = &s.memory {
            let bytes = address(elf, &mem.at).and_then(|a| m.memory(a, mem.size));
            checks.push(memory_check(&s.name, mem, bytes));
        }
    }
    let reported = h.step.iter().any(|s| s.exit_code.is_some());
    if let Some(Stop::Fault(e)) = stop
        && !reported
    {
        checks.push(Check::new("runs without a fault", false, e));
    }
    Ok(checks)
}
