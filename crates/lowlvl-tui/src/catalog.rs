// SPDX-License-Identifier: Apache-2.0
//! Lookup-only catalogs for the Library & Package Manager and the shared
//! Details pane. Nothing here downloads or installs anything.

use crate::style::Palette;
use lowlvl_core::theme::Slot;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

/// Where an item comes from (the coloured badge in Details).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    ArduinoIndex,
    Github,
    ThirdParty,
    LowlvlPkg,
}

impl Source {
    pub fn badge(self) -> &'static str {
        match self {
            Source::ArduinoIndex => "[ARDUINO INDEX]",
            Source::Github => "[GITHUB]",
            Source::ThirdParty => "[3RD-PARTY]",
            Source::LowlvlPkg => "[LOWLVL PKG]",
        }
    }
}

/// Structured details for one library, board platform or package.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meta {
    pub name: String,
    pub source: Source,
    pub summary: String,
    pub description: String,
    pub author: String,
    pub category: String,
    pub version: String,
    pub architectures: String,
    pub dependencies: String,
    pub footprint: String,
    pub url: String,
    pub usage_title: &'static str,
    pub usage: Vec<String>,
}

pub struct Starter {
    pub name: &'static str,
    pub header: &'static str,
    pub author: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub architectures: &'static str,
    pub url: &'static str,
    pub usage: &'static str,
}

impl Starter {
    pub fn meta(&self) -> Meta {
        let mut usage = vec![format!("#include <{}>", self.header), String::new()];
        usage.extend(self.usage.split('|').map(str::to_owned));
        Meta {
            name: self.name.into(),
            source: Source::ArduinoIndex,
            summary: self.summary.into(),
            author: self.author.into(),
            category: self.category.into(),
            version: "latest from the Arduino Library Registry".into(),
            architectures: self.architectures.replace('*', "all (*)"),
            dependencies: "Resolved by arduino-cli on install".into(),
            footprint: "On-demand · compiled into your sketch only · 0 MB idle RAM".into(),
            url: self.url.into(),
            usage_title: "Usage",
            usage,
            ..Meta::default()
        }
    }
}

/// Registry metadata (from the cached library index) as Details.
pub fn library_meta(l: &lowlvl_engine::library_index::LibraryMeta) -> Meta {
    let header = l
        .provides_includes
        .first()
        .cloned()
        .or_else(|| {
            STARTER
                .iter()
                .find(|s| s.name == l.name)
                .map(|s| s.header.to_owned())
        })
        .unwrap_or_else(|| format!("{}.h", l.name.replace(' ', "_")));
    let mut usage = vec![format!("#include <{header}>")];
    if l.provides_includes.len() > 1 {
        usage.push(format!(
            "Also provides: {}",
            l.provides_includes[1..].join(", ")
        ));
    }
    if let Some(s) = STARTER.iter().find(|s| s.name == l.name) {
        usage.push(String::new());
        usage.extend(s.usage.split('|').map(str::to_owned));
    } else {
        usage.push(format!(
            "Examples: Code Studio → Examples (Opt/Alt+E) after installing {}.",
            l.name
        ));
    }
    let author = if l.maintainer.is_empty() || l.maintainer == l.author {
        l.author.clone()
    } else {
        format!("{} · maintained by {}", l.author, l.maintainer)
    };
    let clean = |s: &str| {
        let mut out = String::new();
        let mut skip = false;
        for c in s.chars() {
            match c {
                '<' => skip = true,
                '>' => skip = false,
                _ if !skip => out.push(c),
                _ => {}
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    Meta {
        name: l.name.clone(),
        source: Source::ArduinoIndex,
        summary: l.sentence.trim().into(),
        description: if l.paragraph.trim() == l.sentence.trim() {
            String::new()
        } else {
            l.paragraph.trim().into()
        },
        author: clean(&author),
        category: l.category.clone(),
        version: l.version.clone(),
        architectures: l.architectures.join(", ").replace('*', "all (*)"),
        dependencies: if l.dependencies.is_empty() {
            "None".into()
        } else {
            l.dependencies.join(", ")
        },
        footprint: if l.size > 0 {
            format!("{} download · 0 MB idle RAM", human(l.size))
        } else {
            "On-demand · 0 MB idle RAM".into()
        },
        url: if l.repository.is_empty() {
            l.website.clone()
        } else {
            l.repository.trim_end_matches(".git").into()
        },
        usage_title: "Usage",
        usage,
    }
}

pub fn human(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} B"),
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThirdParty {
    pub id: String,
    pub name: String,
    pub maintainer: String,
    pub url: String,
    pub version: String,
    pub size: u64,
    pub website: String,
    pub description: String,
    pub board_count: usize,
    pub boards: Vec<String>,
}

impl ThirdParty {
    pub fn meta(&self) -> Meta {
        let mut usage = vec![format!("Platform id: {}", self.id)];
        usage.push(format!(
            "Boards ({}): {}{}",
            self.board_count,
            self.boards.join(", "),
            if self.board_count > self.boards.len() {
                ", …"
            } else {
                ""
            }
        ));
        usage.push(format!(
            "arduino-cli core install {} --additional-urls {}",
            self.id, self.url
        ));
        Meta {
            name: self.name.clone(),
            source: Source::ThirdParty,
            summary: self.description.clone(),
            author: self.maintainer.clone(),
            category: "Board support platform".into(),
            version: format!("{} (catalog)", self.version),
            architectures: self.id.split(':').nth(1).unwrap_or("").into(),
            dependencies: "Toolchains are fetched by arduino-cli on install".into(),
            footprint: if self.size > 0 {
                format!("{} download · 0 MB idle RAM", human(self.size))
            } else {
                "On-demand · 0 MB idle RAM".into()
            },
            url: self.url.clone(),
            usage_title: "Included boards",
            usage,
            ..Meta::default()
        }
    }
    pub fn matches(&self, q: &str) -> bool {
        let q = q.to_lowercase();
        let hay = format!(
            "{} {} {} {} {}",
            self.id,
            self.name,
            self.maintainer,
            self.description,
            self.boards.join(" ")
        )
        .to_lowercase();
        q.split_whitespace().all(|t| hay.contains(t))
    }
}

/// The bundled 3rd-party board-support catalog (parsed once, ~30 KB).
pub fn third_party() -> &'static [ThirdParty] {
    static CATALOG: std::sync::OnceLock<Vec<ThirdParty>> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Doc {
            platforms: Vec<ThirdParty>,
        }
        serde_json::from_str::<Doc>(include_str!(
            "../../../assets/catalog/third-party-boards.json"
        ))
        .map(|d| d.platforms)
        .unwrap_or_default()
    })
}

/// Greedy word wrap (never splits inside a word unless it is too long).
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let mut word = word.to_owned();
            while word.chars().count() > width {
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                let head: String = word.chars().take(width).collect();
                word = word.chars().skip(width).collect();
                out.push(head);
            }
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        }
        out.push(line);
    }
    out
}

pub const LABEL: usize = 22;

/// The Details body: header + badges, wrapped summary and description, a
/// metadata grid and a usage box. Every field is on its own line(s).
pub fn details<'a>(m: &Meta, installed: Option<&str>, width: u16, p: &Palette) -> Vec<Line<'a>> {
    let w = width.saturating_sub(2).max(10) as usize;
    let mut lines = vec![Line::from(vec![
        Span::raw(" "),
        Span::styled(
            m.name.clone(),
            p.fg(Slot::UiAccent).add_modifier(Modifier::BOLD),
        ),
    ])];
    let mut badges = vec![
        Span::raw(" "),
        Span::styled(m.source.badge(), p.fg(Slot::UiAccent2)),
        Span::raw(" "),
    ];
    badges.push(match installed {
        Some(v) if !v.is_empty() => Span::styled(
            format!(
                "[INSTALLED {}]",
                if v == "local" {
                    v.into()
                } else {
                    format!("v{v}")
                }
            ),
            p.fg(Slot::UiOk),
        ),
        Some(_) => Span::styled("[INSTALLED]", p.fg(Slot::UiOk)),
        None => Span::styled("[AVAILABLE]", p.fg(Slot::UiMuted)),
    });
    lines.push(Line::from(badges));
    lines.push(Line::from(""));
    for (text, slot) in [(&m.summary, Slot::UiFg), (&m.description, Slot::UiMuted)] {
        if text.trim().is_empty() {
            continue;
        }
        for row in wrap(text, w) {
            lines.push(Line::styled(format!(" {row}"), p.fg(slot)));
        }
        lines.push(Line::from(""));
    }
    let version = match installed {
        Some(v) if !v.is_empty() && v != "local" && !m.version.is_empty() && v != m.version => {
            format!("{} (installed v{v})", m.version)
        }
        _ => m.version.clone(),
    };
    let grid = [
        ("Author / Maintainer", m.author.as_str()),
        ("Category", m.category.as_str()),
        ("Version", version.as_str()),
        ("Architectures", m.architectures.as_str()),
        ("Dependencies", m.dependencies.as_str()),
        ("Size / Footprint", m.footprint.as_str()),
    ];
    let value_w = w.saturating_sub(LABEL + 1).max(8);
    for (label, value) in grid {
        let value = if value.trim().is_empty() {
            "—"
        } else {
            value
        };
        for (i, row) in wrap(value, value_w).into_iter().enumerate() {
            let key = if i == 0 {
                format!(" {label:<width$}: ", width = LABEL - 3)
            } else {
                " ".repeat(LABEL)
            };
            lines.push(Line::from(vec![
                Span::styled(key, p.fg(Slot::UiMuted)),
                Span::styled(row, p.fg(Slot::UiFg)),
            ]));
        }
    }
    if !m.url.is_empty() {
        lines.push(Line::styled(
            format!(" {:<width$}:", "Source / URL", width = LABEL - 3),
            p.fg(Slot::UiMuted),
        ));
        for row in wrap(&m.url, w.saturating_sub(3)) {
            lines.push(Line::styled(format!("   {row}"), p.fg(Slot::UiAccent)));
        }
    }
    if !m.usage.is_empty() {
        lines.push(Line::from(""));
        let title = format!(" ┌ {} ", m.usage_title);
        let fill = w.saturating_sub(title.chars().count());
        lines.push(Line::styled(
            format!("{title}{}", "─".repeat(fill)),
            p.border(false),
        ));
        for u in &m.usage {
            for row in wrap(u, w.saturating_sub(4)) {
                lines.push(Line::from(vec![
                    Span::styled(" │ ", p.border(false)),
                    Span::styled(row, p.fg(Slot::SynKeyword)),
                ]));
            }
        }
        lines.push(Line::styled(
            format!(" └{}", "─".repeat(w.saturating_sub(2))),
            p.border(false),
        ));
    }
    lines
}

/// One row of clickable actions; returns their hitboxes with the key each sends.
pub fn action_bar(
    f: &mut ratatui::Frame,
    area: Rect,
    items: &[(&str, char)],
    p: &Palette,
) -> Vec<(Rect, char)> {
    let mut hits = Vec::new();
    let mut lines = vec![vec![Span::raw(" ")]];
    let (mut x, mut y) = (area.x + 1, area.y);
    for (label, key) in items {
        let w = label.chars().count() as u16;
        let first = lines.last().is_some_and(|l| l.len() == 1);
        if !first && x + 3 + w > area.right() {
            // Wrap onto the next row of the bar when there is one.
            if y + 1 >= area.bottom() {
                break;
            }
            y += 1;
            x = area.x + 1;
            lines.push(vec![Span::raw(" ")]);
        } else if !first {
            if let Some(l) = lines.last_mut() {
                l.push(Span::styled(" · ", p.fg(Slot::UiMuted)));
            }
            x += 3;
        }
        crate::hover::button(Rect::new(x, y, w, 1));
        hits.push((Rect::new(x, y, w, 1), *key));
        if let Some(l) = lines.last_mut() {
            l.push(Span::styled(label.to_string(), p.fg(Slot::UiAccent)));
        }
        x += w;
    }
    f.render_widget(
        ratatui::widgets::Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>()),
        area,
    );
    hits
}

pub const TITLE: &str = "Library & Package Manager";

/// Header row shared by both sections: title and the `[1: Libraries]` /
/// `[2: Packages]` switcher. Returns the switcher hitboxes and where the row
/// continues.
pub fn switcher(
    f: &mut ratatui::Frame,
    row: Rect,
    section: u8,
    p: &Palette,
) -> (Vec<(Rect, u8)>, u16) {
    let mut x = row.x;
    let mut spans = vec![Span::styled(
        format!(" {TITLE}  "),
        p.fg(Slot::UiAccent).add_modifier(Modifier::BOLD),
    )];
    x += TITLE.chars().count() as u16 + 3;
    let mut hits = Vec::new();
    for (n, label, on) in [
        (1u8, "[1: Libraries]", section == 1),
        (2, "[2: Packages]", section == 2),
        (3, "[3: RTOS]", section == 3),
    ] {
        let st = if on {
            p.bg(Slot::UiSelectionBg)
                .patch(p.fg(Slot::UiAccent))
                .add_modifier(Modifier::BOLD)
        } else {
            p.fg(Slot::UiTabInactiveFg)
        };
        let w = label.len() as u16;
        crate::hover::button(Rect::new(x, row.y, w, 1).intersection(row));
        hits.push((Rect::new(x, row.y, w, 1).intersection(row), n));
        spans.push(Span::styled(label, st));
        spans.push(Span::raw(" "));
        x += w + 1;
    }
    f.render_widget(ratatui::widgets::Paragraph::new(Line::from(spans)), row);
    (hits, x)
}

pub const STARTER: &[Starter] = &[
    Starter {
        name: "FastLED",
        header: "FastLED.h",
        author: "Daniel Garcia",
        category: "Display",
        summary: "Multi-platform library for controlling dozens of different types of LEDs along with optimized math, effect, and noise functions.",
        architectures: "*",
        url: "https://github.com/FastLED/FastLED",
        usage: "CRGB leds[N]; FastLED.addLeds<WS2812B, PIN, GRB>(leds, N);|leds[0] = CRGB::Red; FastLED.show();",
    },
    Starter {
        name: "ArduinoJson",
        header: "ArduinoJson.h",
        author: "Benoit Blanchon",
        category: "Data Processing",
        summary: "A simple and efficient JSON library for embedded C++.",
        architectures: "*",
        url: "https://github.com/bblanchon/ArduinoJson",
        usage: "JsonDocument doc; deserializeJson(doc, input);|int v = doc[\"value\"]; serializeJson(doc, Serial);",
    },
    Starter {
        name: "PubSubClient",
        header: "PubSubClient.h",
        author: "Nick O'Leary",
        category: "Communication",
        summary: "A client library for MQTT messaging.",
        architectures: "*",
        url: "https://github.com/knolleary/pubsubclient",
        usage: "PubSubClient mqtt(wifiClient); mqtt.setServer(host, 1883);|mqtt.connect(\"id\"); mqtt.publish(\"topic\", \"hello\");",
    },
    Starter {
        name: "Adafruit NeoPixel",
        header: "Adafruit_NeoPixel.h",
        author: "Adafruit",
        category: "Display",
        summary: "Arduino library for controlling single-wire-based LED pixels and strip.",
        architectures: "*",
        url: "https://github.com/adafruit/Adafruit_NeoPixel",
        usage: "Adafruit_NeoPixel strip(N, PIN, NEO_GRB + NEO_KHZ800);|strip.begin(); strip.setPixelColor(0, 255, 0, 0); strip.show();",
    },
    Starter {
        name: "lvgl",
        header: "lvgl.h",
        author: "kisvegabor",
        category: "Display",
        summary: "Full-featured Graphics Library for Embedded Systems",
        architectures: "*",
        url: "https://github.com/lvgl/lvgl",
        usage: "lv_init(); register a display driver, then call|lv_timer_handler() every few milliseconds in loop().",
    },
    Starter {
        name: "TFT_eSPI",
        header: "TFT_eSPI.h",
        author: "Bodmer",
        category: "Display",
        summary: "TFT graphics library for Arduino processors with performance optimisation for RP2040, STM32, ESP8266 and ESP32",
        architectures: "*",
        url: "https://github.com/Bodmer/TFT_eSPI",
        usage: "Configure pins in User_Setup.h, then: TFT_eSPI tft;|tft.init(); tft.fillScreen(TFT_BLACK); tft.drawString(\"Hi\", 10, 10);",
    },
    Starter {
        name: "RadioLib",
        header: "RadioLib.h",
        author: "Jan Gromes",
        category: "Communication",
        summary: "Universal wireless communication library",
        architectures: "*",
        url: "https://github.com/jgromes/RadioLib",
        usage: "SX1276 radio = new Module(cs, irq, rst, gpio);|radio.begin(915.0); radio.transmit(\"Hello\");",
    },
    Starter {
        name: "Async TCP",
        header: "AsyncTCP.h",
        author: "ESP32Async",
        category: "Other",
        summary: "Async TCP Library for ESP32",
        architectures: "*",
        url: "https://github.com/ESP32Async/AsyncTCP",
        usage: "Dependency of ESP Async WebServer on ESP32.|AsyncClient c; c.connect(host, port);",
    },
    Starter {
        name: "ESP Async WebServer",
        header: "ESPAsyncWebServer.h",
        author: "ESP32Async",
        category: "Other",
        summary: "Asynchronous HTTP and WebSocket Server Library for ESP32, ESP8266 and RP2040",
        architectures: "*",
        url: "https://github.com/ESP32Async/ESPAsyncWebServer",
        usage: "AsyncWebServer server(80);|server.on(\"/\", HTTP_GET, handler); server.begin();",
    },
    Starter {
        name: "ESP32Servo",
        header: "ESP32Servo.h",
        author: "Kevin Harrington,John K. Bennett",
        category: "Device Control",
        summary: "Allows ESP32 PWM library with MCPWM support for optimal servo performance.",
        architectures: "esp32",
        url: "https://github.com/madhephaestus/ESP32Servo",
        usage: "Servo s; s.attach(PIN, 500, 2400);|s.write(90);  // degrees",
    },
    Starter {
        name: "Servo",
        header: "Servo.h",
        author: "Michael Margolis, Arduino",
        category: "Device Control",
        summary: "Allows Arduino boards to control a variety of servo motors.",
        architectures: "avr, megaavr, sam, samd, nrf52, stm32f4, mbed, mbed_nano, mbed_portenta, mbed_rp2040, renesas, renesas_portenta, renesas_uno, zephyr",
        url: "https://github.com/arduino-libraries/Servo",
        usage: "Servo s; s.attach(9);|s.write(90);  // 0..180 degrees",
    },
    Starter {
        name: "U8g2",
        header: "U8g2lib.h",
        author: "oliver",
        category: "Display",
        summary: "Monochrome LCD, OLED and eInk Library. Display controller: SSD1305, SSD1306, SSD1309, SSD1312, SSD1316, SSD1318, SSD1320, SSD1322, SSD1325, SSD1327, SSD1329, SSD1362, SSD1363, SSD1606, SSD1607, SH1106, SH1107, SH1108, SH1122, T6963, RA8835, LC7981, PCD8544, PCF8812, HX1230, UC1601, UC1604, UC1608, UC1610, UC1611, UC1617, UC1628, UC1638, UC1701, ST7302, ST7511, ST7528, ST7539, ST7565, ST7567, ST7571, ST7586, ST7588, ST75160, ST75161, ST75256, ST75320, NT7534, ST7920, IST3020, IST3088, IST7920, LD7032, KS0108, KS0713, HD44102, T7932, SSD1312, SED1330, SED1520, SBN1661, IL3820, MAX7219, GP1287, GP1247, GP1294, GU800. Interfaces: I2C, SPI, Parallel.",
        architectures: "*",
        url: "https://github.com/olikraus/U8g2_Arduino",
        usage: "U8G2_SSD1306_128X64_NONAME_F_HW_I2C u8g2(U8G2_R0);|u8g2.begin(); u8g2.drawStr(0, 10, \"Hi\"); u8g2.sendBuffer();",
    },
    Starter {
        name: "OneWire",
        header: "OneWire.h",
        author: "Jim Studt, Tom Pollard, Robin James, Glenn Trewitt, Jason Dangel, Guillermo Lovato, Paul Stoffregen, Scott Roberts, Bertrik Sikken, Mark Tillotson, Ken Butcher, Roger Clark, Love Nystrom",
        category: "Communication",
        summary: "Access 1-wire temperature sensors, memory and other chips.",
        architectures: "*",
        url: "https://github.com/PaulStoffregen/OneWire",
        usage: "OneWire bus(PIN);|bus.reset(); bus.write(0xCC);  // used by DallasTemperature",
    },
    Starter {
        name: "DallasTemperature",
        header: "DallasTemperature.h",
        author: "Miles Burton, Tim Newsome, Guil Barros, Rob Tillaart",
        category: "Sensors",
        summary: "Arduino library for Dallas/Maxim temperature ICs",
        architectures: "*",
        url: "https://github.com/milesburton/Arduino-Temperature-Control-Library",
        usage: "OneWire bus(2); DallasTemperature temps(&bus);|temps.requestTemperatures(); float c = temps.getTempCByIndex(0);",
    },
    Starter {
        name: "WiFiManager",
        header: "WiFiManager.h",
        author: "tzapu",
        category: "Communication",
        summary: "WiFi Configuration manager with web configuration portal for Espressif ESPx boards, by tzapu",
        architectures: "esp8266, esp32",
        url: "https://github.com/tzapu/WiFiManager",
        usage: "WiFiManager wm;|wm.autoConnect(\"Setup-AP\");  // captive portal on first boot",
    },
    Starter {
        name: "Adafruit SSD1306",
        header: "Adafruit_SSD1306.h",
        author: "Adafruit",
        category: "Display",
        summary: "SSD1306 oled driver library for monochrome 128x64 and 128x32 displays",
        architectures: "*",
        url: "https://github.com/adafruit/Adafruit_SSD1306",
        usage: "Adafruit_SSD1306 oled(128, 64, &Wire);|oled.begin(SSD1306_SWITCHCAPVCC, 0x3C); oled.display();",
    },
    Starter {
        name: "Adafruit GFX Library",
        header: "Adafruit_GFX.h",
        author: "Adafruit",
        category: "Display",
        summary: "Adafruit GFX graphics core library, this is the 'core' class that all our other graphics libraries derive from.",
        architectures: "*",
        url: "https://github.com/adafruit/Adafruit-GFX-Library",
        usage: "Core graphics for Adafruit displays.|display.drawLine(0, 0, 50, 50, WHITE); display.print(\"Hi\");",
    },
    Starter {
        name: "MPU6050",
        header: "MPU6050.h",
        author: "Electronic Cats",
        category: "Sensors",
        summary: "MPU6050 Arduino Library.",
        architectures: "*",
        url: "https://github.com/ElectronicCats/mpu6050",
        usage: "MPU6050 imu; Wire.begin(); imu.initialize();|int16_t ax, ay, az; imu.getAcceleration(&ax, &ay, &az);",
    },
    Starter {
        name: "Adafruit MPU6050",
        header: "Adafruit_MPU6050.h",
        author: "Adafruit",
        category: "Sensors",
        summary: "Arduino library for the MPU6050 sensors in the Adafruit shop",
        architectures: "*",
        url: "https://github.com/adafruit/Adafruit_MPU6050",
        usage: "Adafruit_MPU6050 mpu; mpu.begin();|sensors_event_t a, g, t; mpu.getEvent(&a, &g, &t);",
    },
    Starter {
        name: "Blynk",
        header: "Blynk.h",
        author: "Blynk",
        category: "Communication",
        summary: "Build a smartphone app for your project in minutes!",
        architectures: "*",
        url: "https://github.com/Blynk-Technologies/blynk-library",
        usage: "Define BLYNK_TEMPLATE_ID and BLYNK_AUTH_TOKEN, then|Blynk.begin(auth, ssid, pass); call Blynk.run() in loop().",
    },
    Starter {
        name: "WebSockets",
        header: "WebSocketsClient.h",
        author: "Markus Sattler",
        category: "Communication",
        summary: "WebSockets for Arduino (Server + Client)",
        architectures: "*",
        url: "https://github.com/Links2004/arduinoWebSockets",
        usage: "WebSocketsClient ws; ws.begin(host, 81, \"/\");|ws.onEvent(handler); call ws.loop() in loop().",
    },
    Starter {
        name: "Adafruit Unified Sensor",
        header: "Adafruit_Sensor.h",
        author: "Adafruit",
        category: "Sensors",
        summary: "Required for all Adafruit Unified Sensor based libraries.",
        architectures: "*",
        url: "https://github.com/adafruit/Adafruit_Sensor",
        usage: "Common sensor types used by Adafruit drivers.|sensors_event_t e; sensor.getEvent(&e);",
    },
    Starter {
        name: "DHT sensor library",
        header: "DHT.h",
        author: "Adafruit",
        category: "Sensors",
        summary: "Arduino library for DHT11, DHT22, etc Temp & Humidity Sensors",
        architectures: "*",
        url: "https://github.com/adafruit/DHT-sensor-library",
        usage: "DHT dht(PIN, DHT22); dht.begin();|float t = dht.readTemperature(); float h = dht.readHumidity();",
    },
    Starter {
        name: "LiquidCrystal I2C",
        header: "LiquidCrystal_I2C.h",
        author: "Frank de Brabander",
        category: "Display",
        summary: "A library for I2C LCD displays.",
        architectures: "avr",
        url: "https://github.com/johnrickman/LiquidCrystal_I2C",
        usage: "LiquidCrystal_I2C lcd(0x27, 16, 2);|lcd.init(); lcd.backlight(); lcd.print(\"Hello\");",
    },
    Starter {
        name: "Adafruit BME280 Library",
        header: "Adafruit_BME280.h",
        author: "Adafruit",
        category: "Sensors",
        summary: "Arduino library for BME280 sensors.",
        architectures: "*",
        url: "https://github.com/adafruit/Adafruit_BME280_Library",
        usage: "Adafruit_BME280 bme; bme.begin(0x76);|float t = bme.readTemperature(); float p = bme.readPressure();",
    },
    Starter {
        name: "IRremote",
        header: "IRremote.hpp",
        author: "shirriff, z3t0, ArminJo",
        category: "Communication",
        summary: "Send and receive infrared signals with multiple protocols",
        architectures: "avr, megaavr, samd, esp8266, esp32, stm32, STM32F1, mbed, mbed_nano, rp2040, mbed_rp2040, renesas_uno, riscv, nRF5",
        url: "https://github.com/z3t0/Arduino-IRremote",
        usage: "IrReceiver.begin(PIN);|if (IrReceiver.decode()) { IrReceiver.printIRResultShort(&Serial); IrReceiver.resume(); }",
    },
    Starter {
        name: "AccelStepper",
        header: "AccelStepper.h",
        author: "Mike McCauley",
        category: "Device Control",
        summary: "Allows Arduino boards to control a variety of stepper motors.",
        architectures: "*",
        url: "https://github.com/waspinator/AccelStepper",
        usage: "AccelStepper m(AccelStepper::DRIVER, STEP, DIR);|m.setMaxSpeed(1000); m.moveTo(200); call m.run() in loop().",
    },
    Starter {
        name: "Bounce2",
        header: "Bounce2.h",
        author: "Thomas O Fredericks with contributions from Eric Lowry, Jim Schimpf, Tom Harkaway, Joachim Krüger and MrGradgrind.",
        category: "Signal Input/Output",
        summary: "Debouncing library for Arduino and Wiring.",
        architectures: "*",
        url: "https://github.com/thomasfredericks/Bounce2",
        usage: "Bounce2::Button b; b.attach(PIN, INPUT_PULLUP);|b.update(); if (b.pressed()) { ... }",
    },
    Starter {
        name: "Encoder",
        header: "Encoder.h",
        author: "Paul Stoffregen",
        category: "Signal Input/Output",
        summary: "Counts quadrature pulses from rotary & linear position encoders.",
        architectures: "*",
        url: "https://github.com/PaulStoffregen/Encoder",
        usage: "Encoder knob(2, 3);|long pos = knob.read();",
    },
    Starter {
        name: "SD",
        header: "SD.h",
        author: "Arduino, SparkFun",
        category: "Data Storage",
        summary: "Enables reading and writing on SD cards.",
        architectures: "*",
        url: "https://github.com/arduino-libraries/SD",
        usage: "SD.begin(CS_PIN); File f = SD.open(\"log.txt\", FILE_WRITE);|f.println(value); f.close();",
    },
    Starter {
        name: "ArduinoBLE",
        header: "ArduinoBLE.h",
        author: "Arduino",
        category: "Communication",
        summary: "Enables Bluetooth® Low Energy connectivity on the Arduino MKR WiFi 1010, Arduino UNO WiFi Rev2, Arduino Nano 33 IoT, Arduino Nano 33 BLE, Nicla Sense ME and UNO R4 WiFi.",
        architectures: "*",
        url: "https://github.com/arduino-libraries/ArduinoBLE",
        usage: "BLE.begin(); BLE.setLocalName(\"Sensor\");|BLE.advertise(); call BLE.poll() in loop().",
    },
    Starter {
        name: "NimBLE-Arduino",
        header: "NimBLEDevice.h",
        author: "h2zero",
        category: "Communication",
        summary: "Bluetooth low energy (BLE) library for Arduino based on NimBLE.",
        architectures: "esp32, arm-ble",
        url: "https://github.com/h2zero/NimBLE-Arduino",
        usage: "NimBLEDevice::init(\"ESP32\");|NimBLEServer* s = NimBLEDevice::createServer();",
    },
    Starter {
        name: "TinyGPSPlus",
        header: "TinyGPS++.h",
        author: "Mikal Hart",
        category: "Communication",
        summary: "TinyGPSPlus provides object-oriented parsing of GPS (NMEA) sentences",
        architectures: "*",
        url: "https://github.com/mikalhart/TinyGPSPlus",
        usage: "TinyGPSPlus gps; feed it: gps.encode(Serial1.read());|if (gps.location.isValid()) Serial.println(gps.location.lat(), 6);",
    },
    Starter {
        name: "Keypad",
        header: "Keypad.h",
        author: "Mark Stanley, Alexander Brevig",
        category: "Device Control",
        summary: "Keypad is a library for using matrix style keypads with the Arduino.",
        architectures: "*",
        url: "https://github.com/Chris--A/Keypad",
        usage: "Keypad k = Keypad(makeKeymap(keys), rowPins, colPins, 4, 4);|char key = k.getKey();",
    },
    Starter {
        name: "MFRC522",
        header: "MFRC522.h",
        author: "GithubCommunity",
        category: "Communication",
        summary: "Arduino RFID Library for MFRC522 (SPI)",
        architectures: "avr, megaavr, STM32F1, teensy, esp8266, esp32, samd, atmelsam, rp2040",
        url: "https://github.com/miguelbalboa/rfid",
        usage: "MFRC522 rfid(SS_PIN, RST_PIN); SPI.begin(); rfid.PCD_Init();|if (rfid.PICC_IsNewCardPresent() && rfid.PICC_ReadCardSerial()) { ... }",
    },
    Starter {
        name: "HX711",
        header: "HX711.h",
        author: "Rob Tillaart",
        category: "Signal Input/Output",
        summary: "Arduino library for HX711 load cell amplifier.",
        architectures: "*",
        url: "https://github.com/RobTillaart/HX711",
        usage: "HX711 scale; scale.begin(DOUT, SCK);|scale.set_scale(calibration); float g = scale.get_units(5);",
    },
    Starter {
        name: "Time",
        header: "TimeLib.h",
        author: "Michael Margolis",
        category: "Timing",
        summary: "Timekeeping functionality for Arduino",
        architectures: "*",
        url: "https://github.com/PaulStoffregen/Time",
        usage: "setTime(hh, mm, ss, d, m, y);|Serial.println(hour()); Serial.println(now());",
    },
    Starter {
        name: "Ethernet",
        header: "Ethernet.h",
        author: "Various (see AUTHORS file for details)",
        category: "Communication",
        summary: "Enables network connection (local and Internet) using the Arduino Ethernet Board or Shield.",
        architectures: "*",
        url: "https://github.com/arduino-libraries/Ethernet",
        usage: "Ethernet.begin(mac); EthernetClient c;|c.connect(host, 80);",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_parse_and_cover_the_major_vendors() {
        let all = third_party();
        assert!(all.len() >= 40, "{}", all.len());
        for id in [
            "esp32:esp32",
            "esp8266:esp8266",
            "Seeeduino:samd",
            "Seeeduino:nrf52",
            "rp2040:rp2040",
            "STMicroelectronics:stm32",
            "teensy:avr",
            "adafruit:samd",
            "SparkFun:apollo3",
            "MiniCore:avr",
            "megaTinyCore:megaavr",
            "WCH:ch32v",
            "m5stack:esp32",
        ] {
            let p = all.iter().find(|p| p.id == id).expect(id);
            assert!(
                p.url.starts_with("https://") && p.url.ends_with(".json"),
                "{id}"
            );
        }
        assert!(all.iter().any(|p| p.matches("xiao")));
        assert!(all.iter().any(|p| p.matches("blue pill")));
        assert!(include_str!("../../../assets/catalog/third-party-boards.json").len() < 80 * 1024);
        assert!(STARTER.len() >= 30);
        for name in [
            "FastLED",
            "ArduinoJson",
            "PubSubClient",
            "lvgl",
            "U8g2",
            "WiFiManager",
        ] {
            assert!(STARTER.iter().any(|s| s.name == name), "{name}");
        }
    }

    #[test]
    fn details_never_glue_fields_together() {
        let p = Palette::new(
            lowlvl_core::theme::ThemeRegistry::builtin()
                .resolve("Lowlvl Dark")
                .0,
        );
        let m = STARTER.iter().find(|s| s.name == "FastLED").unwrap().meta();
        let text: Vec<String> = details(&m, None, 60, &p)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        // URL, summary and #include each start their own line.
        let url = text
            .iter()
            .position(|l| l.contains("https://github.com/FastLED/FastLED"))
            .unwrap();
        assert_eq!(text[url].trim(), "https://github.com/FastLED/FastLED");
        let include = text
            .iter()
            .find(|l| l.contains("#include <FastLED.h>"))
            .unwrap();
        assert!(!include.contains("http") && !include.contains(&m.summary));
        assert!(
            text.iter()
                .any(|l| l.contains("[ARDUINO INDEX]") && l.contains("[AVAILABLE]"))
        );
        for label in [
            "Author / Maintainer",
            "Category",
            "Version",
            "Architectures",
            "Dependencies",
            "Size / Footprint",
            "Source / URL",
        ] {
            assert!(
                text.iter().any(|l| l.trim_start().starts_with(label)),
                "{label}"
            );
        }
        assert!(text.iter().all(|l| l.chars().count() <= 60), "{text:#?}");
        let installed: Vec<String> = details(&m, Some("3.9.0"), 60, &p)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(installed.iter().any(|l| l.contains("[INSTALLED v3.9.0]")));
    }

    #[test]
    fn wrapping_keeps_words_and_splits_long_tokens() {
        assert_eq!(wrap("one two three", 8), ["one two", "three"]);
        assert_eq!(wrap("abcdefghijkl", 8), ["abcdefgh", "ijkl"]);
    }
}
