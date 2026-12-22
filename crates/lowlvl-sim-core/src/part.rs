// SPDX-License-Identifier: Apache-2.0
//! Part definitions: the built-in catalog grouped by brand, and the native
//! `.lowlvl-part.json` format for custom parts.
//!
//! Geometry is in breadboard units of 0.1" (2.54 mm). A pin at an integer
//! offset lands exactly on a breadboard hole when the part sits on the grid.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Brand {
    Arduino,
    #[serde(rename = "Seeed Studio")]
    Seeed,
    Adafruit,
    SparkFun,
    Generic,
    Imported,
}

impl Brand {
    pub const ALL: [Brand; 6] = [
        Brand::Arduino,
        Brand::Seeed,
        Brand::Adafruit,
        Brand::SparkFun,
        Brand::Generic,
        Brand::Imported,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Brand::Arduino => "Arduino",
            Brand::Seeed => "Seeed Studio",
            Brand::Adafruit => "Adafruit",
            Brand::SparkFun => "SparkFun",
            Brand::Generic => "Generic",
            Brand::Imported => "Imported",
        }
    }

    /// Guess the brand from free text (Fritzing author, tags, title).
    pub fn guess(text: &str) -> Brand {
        let t = text.to_ascii_lowercase();
        if t.contains("seeed") || t.contains("xiao") || t.contains("grove") {
            Brand::Seeed
        } else if t.contains("adafruit") {
            Brand::Adafruit
        } else if t.contains("sparkfun") || t.contains("qwiic") {
            Brand::SparkFun
        } else if t.contains("arduino") {
            Brand::Arduino
        } else {
            Brand::Imported
        }
    }
}

/// Electrical behaviour of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mcu,
    Breadboard,
    Resistor,
    Led,
    RgbLed,
    Button,
    Switch,
    Pot,
    Capacitor,
    Servo,
    DcMotor,
    Stepper,
    Buzzer,
    Ultrasonic,
    QwiicUltrasonic,
    Ldr,
    Lcd1602,
    Oled,
    Supply,
    Probe,
    NeoPixel,
    Imu,
    Bme280,
    MotorDriver,
    /// Imported templates without a simulation model of their own.
    Passive,
    Sensor,
    Breakout,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PinDef {
    pub id: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// How a board's firmware runs.
#[derive(Debug, Clone, PartialEq)]
pub struct McuDef {
    /// `avr8` (built-in ATmega328P core) or `native-hal` (host co-simulation).
    pub engine: String,
    pub fqbn: String,
    pub arch: String,
    pub voltage: f32,
    pub led_pin: u8,
    pub sda: u8,
    pub scl: u8,
    /// Arduino pin number of A0 (analog inputs follow it).
    pub a0: u8,
}

/// A part definition. Built-in parts come from [`catalog`]; imported ones
/// are stored and exchanged as [`JsonPart`] (`lowlvl-part/1`).
#[derive(Debug, Clone, PartialEq)]
pub struct PartDef {
    pub id: String,
    pub title: String,
    pub brand: Brand,
    pub description: String,
    pub kind: Kind,
    /// Width and height in 0.1" units.
    pub size: (f32, f32),
    pub pins: Vec<PinDef>,
    /// Groups of pin ids connected inside the part.
    pub buses: Vec<Vec<String>>,
    pub props: BTreeMap<String, String>,
    pub mcu: Option<McuDef>,
    /// Body color, 0xRRGGBB.
    pub color: u32,
    /// Breadboard-view SVG of imported parts.
    pub svg: Option<Arc<String>>,
    pub tags: Vec<String>,
}

impl PartDef {
    pub fn pin(&self, id: &str) -> Option<&PinDef> {
        self.pins.iter().find(|p| p.id == id)
    }

    pub fn prop(&self, key: &str) -> Option<&str> {
        self.props.get(key).map(String::as_str)
    }

    /// Searchable text.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        q.is_empty()
            || self.title.to_ascii_lowercase().contains(&q)
            || self.brand.label().to_ascii_lowercase().contains(&q)
            || self.description.to_ascii_lowercase().contains(&q)
            || self
                .tags
                .iter()
                .any(|t| t.to_ascii_lowercase().contains(&q))
    }
}

fn pin(id: &str, x: f32, y: f32) -> PinDef {
    PinDef {
        id: id.into(),
        name: id.into(),
        x,
        y,
        description: String::new(),
    }
}

fn props(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
    kv.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

struct Builder {
    def: PartDef,
}

impl Builder {
    fn new(id: &str, title: &str, brand: Brand, kind: Kind, size: (f32, f32)) -> Self {
        Self {
            def: PartDef {
                id: id.into(),
                title: title.into(),
                brand,
                description: String::new(),
                kind,
                size,
                pins: Vec::new(),
                buses: Vec::new(),
                props: BTreeMap::new(),
                mcu: None,
                color: 0x3A3F4B,
                svg: None,
                tags: Vec::new(),
            },
        }
    }
    fn desc(mut self, d: &str) -> Self {
        self.def.description = d.into();
        self
    }
    fn color(mut self, c: u32) -> Self {
        self.def.color = c;
        self
    }
    fn pins(mut self, pins: &[(&str, f32, f32)]) -> Self {
        self.def
            .pins
            .extend(pins.iter().map(|(id, x, y)| pin(id, *x, *y)));
        self
    }
    /// A row of pins from `(x, y)` stepping one unit right.
    fn row(mut self, x: f32, y: f32, ids: &[&str]) -> Self {
        for (i, id) in ids.iter().enumerate() {
            if !id.is_empty() {
                self.def.pins.push(pin(id, x + i as f32, y));
            }
        }
        self
    }
    fn props(mut self, kv: &[(&str, &str)]) -> Self {
        self.def.props = props(kv);
        self
    }
    fn bus(mut self, ids: &[&str]) -> Self {
        self.def
            .buses
            .push(ids.iter().map(|s| s.to_string()).collect());
        self
    }
    /// `arch` is the FQBN's middle field (`arduino:avr:uno` → `avr`).
    fn mcu(mut self, engine: &str, fqbn: &str, v: f32, led: u8, sda_scl: (u8, u8), a0: u8) -> Self {
        self.def.mcu = Some(McuDef {
            engine: engine.into(),
            fqbn: fqbn.into(),
            arch: fqbn.split(':').nth(1).unwrap_or_default().into(),
            voltage: v,
            led_pin: led,
            sda: sda_scl.0,
            scl: sda_scl.1,
            a0,
        });
        self
    }
    fn tags(mut self, t: &[&str]) -> Self {
        self.def.tags = t.iter().map(|s| s.to_string()).collect();
        self
    }
    fn build(self) -> PartDef {
        self.def
    }
}

/// UNO-footprint boards share one header layout.
fn uno_layout(id: &str, title: &str, brand: Brand, color: u32) -> Builder {
    let top = [
        "SCL", "SDA", "AREF", "GND", "D13", "D12", "D11", "D10", "D9", "D8", "", "D7", "D6", "D5",
        "D4", "D3", "D2", "D1", "D0",
    ];
    let bottom = [
        "IOREF", "RESET", "3V3", "5V", "GND2", "GND3", "VIN", "", "", "A0", "A1", "A2", "A3", "A4",
        "A5",
    ];
    Builder::new(id, title, brand, Kind::Mcu, (28.0, 21.0))
        .color(color)
        .row(8.0, 1.0, &top)
        .row(10.0, 20.0, &bottom)
        .bus(&["GND", "GND2", "GND3"])
        .bus(&["SDA", "A4"])
        .bus(&["SCL", "A5"])
}

/// The Mega 2560: the UNO headers plus D14–D21, A8–A15 and the 2×18
/// D22–D53 header along the right edge (SDA/SCL are D20/D21).
fn mega_layout() -> Builder {
    let top = [
        "SCL", "SDA", "AREF", "GND", "D13", "D12", "D11", "D10", "D9", "D8", "", "D7", "D6", "D5",
        "D4", "D3", "D2", "D1", "D0", "", "D14", "D15", "D16", "D17", "D18", "D19", "D20", "D21",
    ];
    let bottom = [
        "IOREF", "RESET", "3V3", "5V", "GND2", "GND3", "VIN", "", "", "A0", "A1", "A2", "A3", "A4",
        "A5", "A6", "A7", "", "A8", "A9", "A10", "A11", "A12", "A13", "A14", "A15",
    ];
    let mut b = Builder::new(
        "arduino-mega-2560",
        "Arduino Mega 2560",
        Brand::Arduino,
        Kind::Mcu,
        (40.0, 21.0),
    )
    .color(0x0F7D88)
    .row(8.0, 1.0, &top)
    .row(10.0, 20.0, &bottom)
    .pins(&[("5V2", 37.0, 2.0), ("5V3", 38.0, 2.0)]);
    for r in 0..16 {
        let y = 3.0 + r as f32;
        let (even, odd) = (format!("D{}", 22 + 2 * r), format!("D{}", 23 + 2 * r));
        b = b.pins(&[(even.as_str(), 37.0, y), (odd.as_str(), 38.0, y)]);
    }
    b.pins(&[("GND4", 37.0, 19.0), ("GND5", 38.0, 19.0)])
        .bus(&["GND", "GND2", "GND3", "GND4", "GND5"])
        .bus(&["5V", "5V2", "5V3"])
        .bus(&["SDA", "D20"])
        .bus(&["SCL", "D21"])
}

/// DIP-style modules (Nano, XIAO) that straddle a breadboard's center gap.
fn dip(id: &str, title: &str, brand: Brand, top: &[&str], bottom: &[&str], color: u32) -> Builder {
    let w = top.len().max(bottom.len()) as f32 + 1.0;
    Builder::new(id, title, brand, Kind::Mcu, (w, 7.0))
        .color(color)
        .row(1.0, 0.0, top)
        .row(1.0, 6.0, bottom)
}

/// Breadboards: `cols` columns of a–e / f–j strips plus two rail pairs.
fn breadboard(id: &str, title: &str, cols: usize, rail_groups: usize) -> PartDef {
    let mut b = Builder::new(
        id,
        title,
        Brand::Generic,
        Kind::Breadboard,
        (cols as f32 + 5.0, 20.0),
    )
    .color(0xF4F1E8)
    .desc("Solderless breadboard: each 5-hole column strip and each power rail is one net.")
    .tags(&["breadboard", "prototype"]);
    let rows_top = ["J", "I", "H", "G", "F"];
    let rows_bottom = ["E", "D", "C", "B", "A"];
    for c in 0..cols {
        let x = 3.0 + c as f32;
        let n = c + 1;
        let mut top_strip = Vec::new();
        for (i, r) in rows_top.iter().enumerate() {
            let id = format!("{r}{n}");
            b.def.pins.push(pin(&id, x, 4.0 + i as f32));
            top_strip.push(id);
        }
        let mut bottom_strip = Vec::new();
        for (i, r) in rows_bottom.iter().enumerate() {
            let id = format!("{r}{n}");
            b.def.pins.push(pin(&id, x, 11.0 + i as f32));
            bottom_strip.push(id);
        }
        b.def.buses.push(top_strip);
        b.def.buses.push(bottom_strip);
    }
    // rails: groups of five holes with a gap, as on real boards
    for (name, y) in [("TN", 1.0), ("TP", 2.0), ("BP", 17.0), ("BN", 18.0)] {
        let mut rail = Vec::new();
        for k in 0..rail_groups * 5 {
            let c = 1 + (k / 5) * 6 + k % 5;
            let id = format!("{name}{}", k + 1);
            b.def.pins.push(pin(&id, 3.0 + c as f32, y));
            rail.push(id);
        }
        b.def.buses.push(rail);
    }
    b.build()
}

/// Every built-in part, in palette order.
pub fn catalog() -> Vec<PartDef> {
    use Brand::*;
    let nano_top = [
        "D12", "D11", "D10", "D9", "D8", "D7", "D6", "D5", "D4", "D3", "D2", "GND", "RESET", "D0",
        "D1",
    ];
    let nano_bottom = [
        "D13", "3V3", "AREF", "A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "5V", "RESET2",
        "GND2", "VIN",
    ];
    let xiao_top = ["D0", "D1", "D2", "D3", "D4", "D5", "D6"];
    let xiao_bottom = ["5V", "GND", "3V3", "D10", "D9", "D8", "D7"];
    let xiao = |id: &str, title: &str, fqbn: &str, led: u8| {
        dip(id, title, Seeed, &xiao_top, &xiao_bottom, 0x1B5E3B)
            .mcu("native-hal", fqbn, 3.3, led, (4, 5), 0)
            .desc("Thumb-sized Seeed Studio XIAO board, simulated through the virtual HAL.")
            .tags(&["xiao", "mcu", "board"])
            .build()
    };
    vec![
        // ---------------------------------------------------------- Arduino
        uno_layout("arduino-uno-r3", "Arduino UNO R3", Arduino, 0x0F7D88)
            .mcu("avr8", "arduino:avr:uno", 5.0, 13, (18, 19), 14)
            .desc("ATmega328P at 16 MHz. Runs real compiled .hex/.elf firmware on the built-in AVR core.")
            .tags(&["uno", "atmega328p", "mcu", "board"])
            .build(),
        uno_layout("arduino-uno-r4-wifi", "Arduino UNO R4 WiFi", Arduino, 0x0F7D88)
            .mcu("native-hal", "arduino:renesas_uno:unor4wifi", 5.0, 13, (18, 19), 14)
            .desc("Renesas RA4M1 + ESP32-S3 board, simulated through the virtual HAL.")
            .tags(&["uno", "r4", "wifi", "mcu", "board"])
            .build(),
        dip("arduino-nano", "Arduino Nano", Arduino, &nano_top, &nano_bottom, 0x0F7D88)
            .mcu("avr8", "arduino:avr:nano", 5.0, 13, (18, 19), 14)
            .bus(&["GND", "GND2"])
            .desc("ATmega328P in a breadboard-friendly DIP-30 module (built-in AVR core).")
            .tags(&["nano", "atmega328p", "mcu", "board"])
            .build(),
        mega_layout()
            .mcu("native-hal", "arduino:avr:mega", 5.0, 13, (20, 21), 54)
            .desc("ATmega2560 board with 54 digital and 16 analog pins (virtual HAL).")
            .tags(&["mega", "mcu", "board"])
            .build(),
        // ----------------------------------------------------- Seeed Studio
        xiao("seeed-xiao-esp32c6", "Seeed XIAO ESP32-C6", "esp32:esp32:XIAO_ESP32C6", 15),
        xiao("seeed-xiao-esp32s3", "Seeed XIAO ESP32-S3", "esp32:esp32:XIAO_ESP32S3", 21),
        xiao("seeed-xiao-rp2040", "Seeed XIAO RP2040", "rp2040:rp2040:seeed_xiao_rp2040", 17),
        xiao("seeed-xiao-nrf52840", "Seeed XIAO nRF52840", "Seeeduino:mbed:xiaonRF52840", 11),
        // --------------------------------------------------------- Adafruit
        Builder::new("adafruit-neopixel-8", "NeoPixel Ring 8", Adafruit, Kind::NeoPixel, (11.0, 13.0))
            .row(4.0, 12.0, &["DIN", "5V", "GND", "DOUT"])
            .props(&[("count", "8")])
            .desc("Eight WS2812B RGB LEDs on one data line (decoded from real bit timing).")
            .tags(&["neopixel", "ws2812", "led", "rgb"])
            .color(0x222222)
            .build(),
        Builder::new("adafruit-ssd1306", "SSD1306 OLED 128×64 (I2C)", Adafruit, Kind::Oled, (12.0, 10.0))
            .row(4.0, 0.0, &["GND", "VCC", "SCL", "SDA"])
            .props(&[("address", "0x3C")])
            .desc("Monochrome 128×64 OLED on I2C address 0x3C.")
            .tags(&["oled", "display", "i2c", "ssd1306"])
            .color(0x10243C)
            .build(),
        Builder::new("adafruit-mpu6050", "MPU6050 IMU", Adafruit, Kind::Imu, (8.0, 6.0))
            .row(0.0, 0.0, &["VCC", "GND", "SCL", "SDA", "XDA", "XCL", "AD0", "INT"])
            .props(&[("ax", "0"), ("ay", "0"), ("az", "1"), ("gx", "0"), ("gy", "0"), ("gz", "0")])
            .desc("6-axis accelerometer and gyroscope on I2C address 0x68.")
            .tags(&["imu", "accelerometer", "gyro", "i2c"])
            .color(0x1E3A8A)
            .build(),
        Builder::new("adafruit-bme280", "BME280 Sensor", Adafruit, Kind::Bme280, (7.0, 6.0))
            .row(1.0, 0.0, &["VIN", "GND", "SCK", "SDI"])
            .props(&[("temp_c", "24.0"), ("humidity", "45"), ("pressure_hpa", "1013.25"), ("address", "0x77")])
            .desc("Temperature, humidity and pressure sensor on I2C.")
            .tags(&["bme280", "temperature", "humidity", "pressure", "i2c"])
            .color(0x1E3A8A)
            .build(),
        // --------------------------------------------------------- SparkFun
        Builder::new("sparkfun-motor-driver", "L298N / DRV8833 Motor Driver", SparkFun, Kind::MotorDriver, (12.0, 9.0))
            .row(1.0, 8.0, &["ENA", "IN1", "IN2", "IN3", "IN4", "ENB", "", "VM", "GND", "5V"])
            .row(1.0, 0.0, &["OUT1", "OUT2", "", "", "", "", "", "", "OUT3", "OUT4"])
            .props(&[("chip", "L298N")])
            .desc("Dual H-bridge: IN1/IN2 set direction, ENA PWM sets speed of motor A.")
            .tags(&["motor", "driver", "h-bridge", "l298n", "drv8833"])
            .color(0xB71C1C)
            .build(),
        Builder::new("sparkfun-qwiic-ultrasonic", "Qwiic Ultrasonic / Sensor", SparkFun, Kind::QwiicUltrasonic, (8.0, 5.0))
            .row(2.0, 4.0, &["GND", "3V3", "SDA", "SCL"])
            .props(&[("distance_cm", "40"), ("address", "0x2F")])
            .desc("Ultrasonic distance sensor read over I2C (Qwiic).")
            .tags(&["qwiic", "ultrasonic", "distance", "i2c"])
            .color(0xC62828)
            .build(),
        uno_layout("sparkfun-redboard", "RedBoard", SparkFun, 0xB71C1C)
            .mcu("avr8", "arduino:avr:uno", 5.0, 13, (18, 19), 14)
            .desc("SparkFun's UNO-compatible ATmega328P board (built-in AVR core).")
            .tags(&["redboard", "atmega328p", "mcu", "board"])
            .build(),
        // ---------------------------------------------------------- Generic
        breadboard("breadboard-830", "Breadboard 830-pt", 63, 10),
        breadboard("breadboard-400", "Breadboard 400-pt", 30, 5),
        Builder::new("resistor", "Resistor (4/5-Band Color Coded)", Generic, Kind::Resistor, (4.0, 1.0))
            .pins(&[("1", 0.0, 0.0), ("2", 4.0, 0.0)])
            .props(&[("ohms", "220"), ("bands", "4"), ("watts", "0.25")])
            .desc("Fixed resistor with live IEC 60062 color bands.")
            .tags(&["resistor", "ohm"])
            .color(0xD9C7A0)
            .build(),
        Builder::new("led", "LED (Red/Green/Blue/Yellow/White)", Generic, Kind::Led, (1.0, 3.0))
            .pins(&[("anode", 1.0, 0.0), ("cathode", 0.0, 0.0)])
            .props(&[("color", "red")])
            .desc("5 mm LED. Burns out above 30 mA.")
            .tags(&["led", "light"])
            .color(0xE53935)
            .build(),
        Builder::new("rgb-led", "RGB LED", Generic, Kind::RgbLed, (3.0, 3.0))
            .row(0.0, 0.0, &["R", "COM", "G", "B"])
            .props(&[("common", "cathode")])
            .desc("Common-cathode RGB LED (set common to anode for the other type).")
            .tags(&["led", "rgb"])
            .color(0xEEEEEE)
            .build(),
        Builder::new("pushbutton", "Tactile Pushbutton", Generic, Kind::Button, (2.0, 2.0))
            .pins(&[("1a", 0.0, 0.0), ("1b", 2.0, 0.0), ("2a", 0.0, 2.0), ("2b", 2.0, 2.0)])
            .bus(&["1a", "1b"])
            .bus(&["2a", "2b"])
            .desc("6 mm tactile switch. Click it while simulating to press.")
            .tags(&["button", "switch", "input"])
            .color(0x333333)
            .build(),
        Builder::new("slide-switch", "Slide Switch", Generic, Kind::Switch, (3.0, 2.0))
            .row(0.0, 0.0, &["1", "C", "2"])
            .props(&[("position", "1")])
            .desc("SPDT slide switch: C connects to 1 or 2.")
            .tags(&["switch", "input"])
            .color(0x444444)
            .build(),
        Builder::new("potentiometer", "Rotary Potentiometer", Generic, Kind::Pot, (3.0, 3.0))
            .row(0.0, 0.0, &["1", "W", "2"])
            .props(&[("ohms", "10000"), ("position", "0.5")])
            .desc("10 kΩ linear potentiometer. Drag its knob while simulating.")
            .tags(&["potentiometer", "pot", "knob", "input"])
            .color(0x1565C0)
            .build(),
        Builder::new("capacitor", "Capacitor", Generic, Kind::Capacitor, (2.0, 2.0))
            .pins(&[("1", 0.0, 0.0), ("2", 2.0, 0.0)])
            .props(&[("farads", "0.0001")])
            .desc("Capacitor (RC timing is simulated).")
            .tags(&["capacitor", "rc"])
            .color(0x1E88E5)
            .build(),
        Builder::new("servo-sg90", "SG90 Micro Servo", Generic, Kind::Servo, (9.0, 5.0))
            .row(0.0, 2.0, &["GND", "VCC", "SIG"])
            .props(&[("min_us", "544"), ("max_us", "2400")])
            .desc("Hobby servo: 544–2400 µs pulses map to 0–180°, the range of the Arduino Servo library.")
            .tags(&["servo", "motor", "pwm"])
            .color(0x1565C0)
            .build(),
        Builder::new("dc-motor", "Brushed DC Motor", Generic, Kind::DcMotor, (6.0, 4.0))
            .pins(&[("1", 0.0, 4.0), ("2", 2.0, 4.0)])
            .props(&[("rpm_per_volt", "1500"), ("ohms", "10")])
            .desc("Small brushed motor; speed follows the voltage across it.")
            .tags(&["motor", "dc"])
            .color(0xB0BEC5)
            .build(),
        Builder::new("stepper-28byj48", "28BYJ-48 Stepper + ULN2003", Generic, Kind::Stepper, (10.0, 8.0))
            .row(0.0, 7.0, &["IN1", "IN2", "IN3", "IN4", "", "VCC", "GND"])
            .props(&[("steps_per_rev", "2048")])
            .desc("Unipolar stepper on a ULN2003 driver board (2048 full steps per turn).")
            .tags(&["stepper", "motor", "uln2003"])
            .color(0x2E7D32)
            .build(),
        Builder::new("piezo-buzzer", "Piezo Buzzer", Generic, Kind::Buzzer, (3.0, 3.0))
            .pins(&[("+", 0.0, 0.0), ("-", 2.0, 0.0)])
            .desc("Shows the tone frequency it is driven with.")
            .tags(&["buzzer", "piezo", "sound", "tone"])
            .color(0x212121)
            .build(),
        Builder::new("hc-sr04", "HC-SR04 Ultrasonic", Generic, Kind::Ultrasonic, (9.0, 5.0))
            .row(3.0, 4.0, &["VCC", "TRIG", "ECHO", "GND"])
            .props(&[("distance_cm", "25")])
            .desc("Ultrasonic ranger: a 10 µs TRIG pulse returns an ECHO of 58 µs per cm.")
            .tags(&["ultrasonic", "distance", "sensor"])
            .color(0x1565C0)
            .build(),
        Builder::new("ldr", "LDR Photoresistor", Generic, Kind::Ldr, (2.0, 2.0))
            .pins(&[("1", 0.0, 0.0), ("2", 2.0, 0.0)])
            .props(&[("lux", "100")])
            .desc("Light-dependent resistor: about 10 kΩ at 10 lux, lower in brighter light.")
            .tags(&["ldr", "light", "sensor", "photoresistor"])
            .color(0xC8A165)
            .build(),
        Builder::new("lcd-1602", "16×2 Character LCD", Generic, Kind::Lcd1602, (24.0, 9.0))
            .row(4.0, 0.0, &["VSS", "VDD", "V0", "RS", "RW", "E", "D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "A", "K"])
            .desc("HD44780 character display in 4-bit mode (LiquidCrystal).")
            .tags(&["lcd", "display", "hd44780", "1602"])
            .color(0x2E7D32)
            .build(),
        Builder::new("dc-supply", "DC Power Supply", Generic, Kind::Supply, (6.0, 4.0))
            .pins(&[("+", 1.0, 4.0), ("-", 4.0, 4.0)])
            .props(&[("volts", "5.0")])
            .desc("Bench supply with adjustable voltage.")
            .tags(&["power", "supply", "battery"])
            .color(0x37474F)
            .build(),
        Builder::new("scope-probe", "Virtual Oscilloscope Probe (Ch1–Ch4)", Generic, Kind::Probe, (2.0, 3.0))
            .pins(&[("tip", 0.0, 0.0)])
            .props(&[("channel", "1")])
            .desc("Clip it onto a net to stream its voltage to the scope and to lowlvl-cli's plotter.")
            .tags(&["probe", "oscilloscope", "scope", "plot"])
            .color(0xFFB300)
            .build(),
    ]
}

/// Units of a JSON part file are 0.1"; ids are limited to safe characters.
pub fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        && !id.starts_with('.')
}

/// The `.lowlvl-part.json` format.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonPart {
    pub format: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub brand: Option<String>,
    #[serde(default)]
    pub description: String,
    /// `passive`, `sensor`, `breakout`, `mcu`, or any built-in kind name.
    pub behavior: String,
    #[serde(default = "default_size")]
    pub size: (f32, f32),
    pub pins: Vec<PinDef>,
    #[serde(default)]
    pub buses: Vec<Vec<String>>,
    #[serde(default)]
    pub props: BTreeMap<String, String>,
    #[serde(default)]
    pub color: Option<String>,
    /// SVG source (inline) for the breadboard view.
    #[serde(default)]
    pub svg: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn default_size() -> (f32, f32) {
    (4.0, 4.0)
}

pub const JSON_FORMAT: &str = "lowlvl-part/1";

pub fn parse_json_part(src: &str) -> Result<PartDef, String> {
    if src.len() > 4 * 1024 * 1024 {
        return Err("part file is larger than 4 MiB".into());
    }
    serde_json::from_str::<JsonPart>(src)
        .map_err(|e| format!("invalid part JSON: {e}"))?
        .into_def()
}

/// Export a part as `.lowlvl-part.json`.
pub fn to_json_part(def: &PartDef) -> String {
    serde_json::to_string_pretty(&JsonPart::from_def(def)).unwrap_or_default()
}

impl JsonPart {
    pub fn from_def(def: &PartDef) -> Self {
        // an imported part never claims to be a microcontroller board
        let kind = if def.kind == Kind::Mcu {
            Kind::Breakout
        } else {
            def.kind
        };
        let behavior = serde_json::to_value(kind)
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_else(|| "breakout".into());
        Self {
            format: JSON_FORMAT.into(),
            id: def.id.clone(),
            title: def.title.clone(),
            brand: Some(def.brand.label().into()),
            description: def.description.clone(),
            behavior,
            size: def.size,
            pins: def.pins.clone(),
            buses: def.buses.clone(),
            props: def.props.clone(),
            color: Some(format!("#{:06X}", def.color)),
            svg: def.svg.as_deref().cloned(),
            tags: def.tags.clone(),
        }
    }

    /// Validate an untrusted part (a file, or one embedded in a `.lsim`).
    pub fn into_def(self) -> Result<PartDef, String> {
        let j = self;
        if j.format != JSON_FORMAT {
            return Err(format!(
                "unknown part format {:?} (expected {JSON_FORMAT:?})",
                j.format
            ));
        }
        if !safe_id(&j.id) {
            return Err(format!("unsafe part id {:?}", j.id));
        }
        if j.pins.is_empty() || j.pins.len() > 1024 {
            return Err("a part needs 1–1024 pins".into());
        }
        let pos = |v: f32| v.is_finite() && (-1000.0..=1000.0).contains(&v);
        let size = |v: f32| v.is_finite() && v > 0.0 && v <= 1000.0;
        if !size(j.size.0) || !size(j.size.1) || j.pins.iter().any(|p| !pos(p.x) || !pos(p.y)) {
            return Err("part geometry out of range".into());
        }
        if j.svg.as_ref().is_some_and(|s| s.len() > 4 * 1024 * 1024) {
            return Err("part artwork is larger than 4 MiB".into());
        }
        if let Some(svg) = &j.svg {
            crate::fzpz::check_depth(svg)?;
        }
        let kind: Kind = serde_json::from_value(serde_json::Value::String(j.behavior.clone()))
            .map_err(|_| format!("unknown behavior {:?}", j.behavior))?;
        let kind = if kind == Kind::Mcu {
            Kind::Breakout
        } else {
            kind
        };
        let brand = j
            .brand
            .as_deref()
            .and_then(|b| {
                Brand::ALL
                    .into_iter()
                    .find(|x| x.label().eq_ignore_ascii_case(b))
            })
            .unwrap_or(Brand::Imported);
        let color = j
            .color
            .as_deref()
            .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
            .unwrap_or(0x455A64)
            & 0xFF_FFFF;
        Ok(PartDef {
            id: j.id,
            title: j.title,
            brand,
            description: j.description,
            kind,
            size: j.size,
            pins: j.pins,
            buses: j.buses,
            props: j.props,
            mcu: None,
            color,
            svg: j.svg.map(Arc::new),
            tags: j.tags,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_every_brand_and_unique_ids() {
        let parts = catalog();
        let mut ids: Vec<_> = parts.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), parts.len());
        for b in [
            Brand::Arduino,
            Brand::Seeed,
            Brand::Adafruit,
            Brand::SparkFun,
            Brand::Generic,
        ] {
            assert!(parts.iter().any(|p| p.brand == b), "{b:?}");
        }
        assert!(parts.len() >= 33, "{}", parts.len());
        for p in &parts {
            let mut pins: Vec<_> = p.pins.iter().map(|x| x.id.as_str()).collect();
            pins.sort_unstable();
            let n = pins.len();
            pins.dedup();
            assert_eq!(pins.len(), n, "duplicate pin in {}", p.id);
            for bus in &p.buses {
                for id in bus {
                    assert!(p.pin(id).is_some(), "{}: bus pin {id}", p.id);
                }
            }
            assert!(safe_id(&p.id));
        }
    }

    #[test]
    fn breadboard_strips_and_rails() {
        let bb = catalog()
            .into_iter()
            .find(|p| p.id == "breadboard-830")
            .unwrap();
        // 63 columns × 10 holes + 4 rails × 50 holes = 830
        assert_eq!(bb.pins.len(), 830);
        assert!(
            bb.buses
                .iter()
                .any(|b| b.contains(&"A1".to_string()) && b.contains(&"E1".to_string()))
        );
        assert!(
            !bb.buses
                .iter()
                .any(|b| b.contains(&"E1".to_string()) && b.contains(&"F1".to_string()))
        );
        let half = catalog()
            .into_iter()
            .find(|p| p.id == "breadboard-400")
            .unwrap();
        assert_eq!(half.pins.len(), 400);
    }

    #[test]
    fn json_part_round_trip_and_validation() {
        let led = catalog().into_iter().find(|p| p.id == "led").unwrap();
        let json = to_json_part(&led);
        let back = parse_json_part(&json).unwrap();
        assert_eq!(back.pins, led.pins);
        assert_eq!(back.kind, Kind::Led);
        assert_eq!(back.brand, Brand::Generic);
        let bad = json.replace("\"id\": \"led\"", "\"id\": \"../evil\"");
        assert!(parse_json_part(&bad).unwrap_err().contains("unsafe"));
        let bad = json.replace("lowlvl-part/1", "other/9");
        assert!(parse_json_part(&bad).is_err());
        assert!(parse_json_part("{").is_err());
        assert_eq!(Brand::guess("Seeed Studio XIAO"), Brand::Seeed);
        assert_eq!(Brand::guess("someone"), Brand::Imported);
    }
}
