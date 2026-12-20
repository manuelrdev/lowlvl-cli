// SPDX-License-Identifier: Apache-2.0
//! Built-In Examples: a few bundled starter sketches plus the examples of
//! installed libraries. An example opens unmodified (not dirty) and runs from
//! a managed copy under `<LOWLVL_HOME>/cache/example-runs/`, so it never asks
//! to be saved first and never writes into a library folder.

use std::path::{Path, PathBuf};

/// The sketch a new, empty Code Studio tab starts with.
pub const BLANK_SKETCH: &str = "void setup() {\n  // put your setup code here, to run once:\n\n}\n\nvoid loop() {\n  // put your main code here, to run repeatedly:\n\n}\n";

/// Bundled examples: (category, name, source).
pub const BUNDLED: &[(&str, &str, &str)] = &[
    (
        "Basics",
        "Blink",
        "// Toggle the on-board LED once a second.\nvoid setup() {\n  pinMode(LED_BUILTIN, OUTPUT);\n}\n\nvoid loop() {\n  digitalWrite(LED_BUILTIN, HIGH);\n  delay(500);\n  digitalWrite(LED_BUILTIN, LOW);\n  delay(500);\n}\n",
    ),
    (
        "Basics",
        "ReadAnalogPin",
        "// Print the raw value of analog pin A0 ten times a second.\nvoid setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  int raw = analogRead(A0);\n  Serial.print(\"A0:\");\n  Serial.println(raw);\n  delay(100);\n}\n",
    ),
    (
        "Communication",
        "SerialEcho",
        "// Send back every line typed in the Serial Monitor.\nvoid setup() {\n  Serial.begin(115200);\n  Serial.println(\"type a line and press Enter\");\n}\n\nvoid loop() {\n  if (Serial.available()) {\n    String line = Serial.readStringUntil('\\n');\n    Serial.print(\"echo: \");\n    Serial.println(line);\n  }\n}\n",
    ),
    (
        "Plotter",
        "SineAndCosinePlot",
        "// Two labelled traces for the Braille Plotter ([4: Plotter]).\nfloat phase = 0.0;\n\nvoid setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  Serial.print(\"sin:\");\n  Serial.print(sin(phase), 3);\n  Serial.print(\" cos:\");\n  Serial.println(cos(phase), 3);\n  phase += 0.1;\n  delay(20);\n}\n",
    ),
    (
        "Plotter",
        "CommaSeparatedSensors",
        "// Comma-separated key:value pairs, one sample per line.\nvoid setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  float t = millis() / 1000.0;\n  Serial.print(\"temp:\");\n  Serial.print(21.5 + sin(t / 4.0), 2);\n  Serial.print(\",hum:\");\n  Serial.println(40.0 + 5.0 * cos(t / 7.0), 1);\n  delay(100);\n}\n",
    ),
    (
        "Plotter",
        "UnlabelledValues",
        "// Plain space-separated numbers: traces are named by position.\nvoid setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  int a = analogRead(A0);\n  int b = analogRead(A1);\n  Serial.print(a);\n  Serial.print(' ');\n  Serial.println(b);\n  delay(50);\n}\n",
    ),
];

/// Most library examples listed, and how deep to look below `examples/`.
const MAX_LIBRARY_EXAMPLES: usize = 400;
const MAX_DEPTH: usize = 4;

/// One entry of the examples picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    pub label: String,
    pub detail: String,
    /// `builtin:<index>` or the `.ino` path.
    pub value: String,
}

pub fn catalog(library_dirs: &[PathBuf]) -> Vec<Example> {
    let mut out: Vec<Example> = BUNDLED
        .iter()
        .enumerate()
        .map(|(i, (cat, name, _))| Example {
            label: (*name).to_string(),
            detail: format!("Built-in · {cat}"),
            value: format!("builtin:{i}"),
        })
        .collect();
    let mut found = Vec::new();
    for dir in library_dirs {
        let Ok(libs) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut libs: Vec<PathBuf> = libs.flatten().map(|e| e.path()).collect();
        libs.sort();
        for lib in libs {
            let lib_name = lib
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            walk(&lib.join("examples"), &lib_name, 0, &mut found);
            if found.len() >= MAX_LIBRARY_EXAMPLES {
                break;
            }
        }
    }
    found.truncate(MAX_LIBRARY_EXAMPLES);
    out.extend(found);
    out
}

fn walk(dir: &Path, lib: &str, depth: usize, out: &mut Vec<Example>) {
    if depth > MAX_DEPTH || out.len() >= MAX_LIBRARY_EXAMPLES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for d in dirs {
        let Some(name) = d.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        let ino = d.join(format!("{name}.ino"));
        if ino.is_file() {
            out.push(Example {
                label: name,
                detail: format!("Library · {lib}"),
                value: ino.to_string_lossy().into_owned(),
            });
        } else {
            walk(&d, lib, depth + 1, out);
        }
    }
}

/// Name and source for a picker value.
pub fn load(value: &str) -> Result<(String, String), String> {
    if let Some(i) = value.strip_prefix("builtin:") {
        let i: usize = i.parse().map_err(|_| "unknown example".to_string())?;
        let (_, name, src) = BUNDLED.get(i).ok_or("unknown example")?;
        return Ok(((*name).to_string(), (*src).to_string()));
    }
    let path = Path::new(value);
    let meta = std::fs::metadata(path).map_err(|e| format!("{value}: {e}"))?;
    if meta.len() > 1 << 20 {
        return Err(format!("{value} is larger than 1 MiB"));
    }
    let src = std::fs::read_to_string(path).map_err(|e| format!("{value}: {e}"))?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "example".into());
    Ok((name, src))
}

/// A sketch name arduino-cli accepts (letters, digits, `_`; not starting with a digit).
pub fn sketch_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(60)
        .collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert_str(0, "sketch_");
    }
    s
}

/// Write `src` to `<cache>/example-runs/<name>/<name>.ino` (replacing an
/// earlier run) and return the `.ino` path.
pub fn stage(cache_dir: &Path, name: &str, src: &str) -> Result<PathBuf, String> {
    let name = sketch_name(name);
    let dir = cache_dir.join("example-runs").join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let ino = dir.join(format!("{name}.ino"));
    let tmp = dir.join(format!(".{name}.ino.tmp"));
    std::fs::write(&tmp, src).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &ino).map_err(|e| format!("{}: {e}", ino.display()))?;
    Ok(ino)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_examples_use_serial_begin_where_they_print() {
        for (_, name, src) in BUNDLED {
            if src.contains("Serial.print") {
                assert_eq!(
                    lowlvl_core::serial::baud::sketch_baud(src),
                    Some(115_200),
                    "{name}"
                );
            }
            assert!(src.contains("void setup()") && src.contains("void loop()"));
        }
    }

    #[test]
    fn catalog_lists_library_examples_and_staging_is_isolated() {
        let d = tempfile::tempdir().unwrap();
        let lib = d.path().join("libraries").join("Servo");
        let ex = lib.join("examples").join("Sweep");
        std::fs::create_dir_all(&ex).unwrap();
        std::fs::write(ex.join("Sweep.ino"), "void setup(){}\nvoid loop(){}\n").unwrap();
        // a folder whose .ino does not match is skipped
        std::fs::create_dir_all(lib.join("examples").join("Odd")).unwrap();
        std::fs::write(lib.join("examples/Odd/x.ino"), "").unwrap();
        let all = catalog(&[d.path().join("libraries"), d.path().join("missing")]);
        assert_eq!(all.len(), BUNDLED.len() + 1);
        let sweep = all.last().unwrap();
        assert_eq!(sweep.label, "Sweep");
        assert_eq!(sweep.detail, "Library · Servo");
        let (name, src) = load(&sweep.value).unwrap();
        assert_eq!(name, "Sweep");
        assert!(src.contains("loop"));
        assert_eq!(load("builtin:3").unwrap().0, "SineAndCosinePlot");
        assert!(load("builtin:99").is_err());

        let cache = d.path().join("cache");
        let ino = stage(&cache, "Sine And-Cosine", "void setup(){}").unwrap();
        assert_eq!(
            ino,
            cache.join("example-runs/Sine_And_Cosine/Sine_And_Cosine.ino")
        );
        stage(&cache, "Sine And-Cosine", "void loop(){}").unwrap();
        assert_eq!(std::fs::read_to_string(&ino).unwrap(), "void loop(){}");
        assert_eq!(sketch_name("1x"), "sketch_1x");
        assert!(
            std::fs::read_to_string(ex.join("Sweep.ino"))
                .unwrap()
                .contains("setup"),
            "the library copy is never touched"
        );
    }
}
