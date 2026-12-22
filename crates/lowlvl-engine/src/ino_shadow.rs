// SPDX-License-Identifier: Apache-2.0
//! Clean-room `.ino` → C++ "shadow" translation so clangd can analyse
//! Arduino sketches (no code from arduino-language-server is used).
//!
//! The shadow is `#include <Arduino.h>` + the sketch, with auto-generated
//! prototypes inserted before the first function definition (as the Arduino
//! builder does). [`LineMap`] converts positions both ways.

use serde_json::Value;
use std::path::{Path, PathBuf};

pub use lowlvl_core::ino::{LineMap, Shadow, build};

/// Shadow file path for a sketch inside the project's `.lowlvl/clangd/`.
pub fn shadow_path(project_root: &Path, ino: &Path) -> PathBuf {
    let name = ino
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "sketch.ino".into());
    project_root
        .join(".lowlvl")
        .join("clangd")
        .join(format!("{name}.cpp"))
}

/// Rewrite arduino-cli's `compile_commands.json` (from `build_dir`) so the
/// entry for `<build>/sketch/<name>.ino.cpp` points at our shadow file and
/// other sketch sources point back at the real files. Returns the new DB.
pub fn rewrite_compile_db(
    db: &Value,
    build_dir: &Path,
    sketch_root: &Path,
    shadow: &Path,
) -> Value {
    Value::Array(
        db.as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| rewrite_entry(entry.clone(), build_dir, sketch_root, shadow))
            .collect(),
    )
}
fn rewrite_entry(
    mut e: Value,
    build_dir: &Path,
    sketch_root: &Path,
    shadow: &Path,
) -> Option<Value> {
    let bs = build_dir
        .join("sketch")
        .to_string_lossy()
        .replace('\\', "/");
    let file = e.get("file")?.as_str()?.replace('\\', "/");
    let rel = file.strip_prefix(&bs)?.strip_prefix('/')?.to_string();
    let target = if rel.ends_with(".ino.cpp") {
        shadow.to_string_lossy().into_owned()
    } else {
        sketch_root.join(&rel).to_string_lossy().into_owned()
    };
    let orig = e.get("file")?.as_str()?.to_string();
    if let Some(args) = e.get_mut("arguments").and_then(Value::as_array_mut) {
        for a in args.iter_mut() {
            if a.as_str() == Some(orig.as_str()) {
                *a = Value::String(target.clone());
            }
        }
    }
    if let Some(cmd) = e
        .get("command")
        .and_then(Value::as_str)
        .map(|c| c.replace(&orig, &target))
    {
        e["command"] = Value::String(cmd);
    }
    e["file"] = Value::String(target);
    Some(e)
}

/// Keep at most one command in memory. Arduino's database includes every
/// core file and repeats the full compiler argument list for each of them.
pub fn write_shadow_db(
    source: &Path,
    build: &Path,
    root: &Path,
    shadow: &Path,
) -> Result<(), String> {
    use serde::{
        Deserializer,
        de::{Error, SeqAccess, Visitor},
    };
    use std::io::{BufReader, BufWriter, Write};
    struct Commands<'a> {
        build: &'a Path,
        root: &'a Path,
        shadow: &'a Path,
        writer: BufWriter<&'a mut std::fs::File>,
    }
    impl<'de> Visitor<'de> for Commands<'_> {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an array of compiler commands")
        }
        fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<(), A::Error> {
            let w = &mut self.writer;
            w.write_all(b"[").map_err(A::Error::custom)?;
            let mut first = true;
            while let Some(row) = seq.next_element::<Value>()? {
                if let Some(command) = rewrite_entry(row, self.build, self.root, self.shadow) {
                    if !first {
                        w.write_all(b",").map_err(A::Error::custom)?;
                    }
                    serde_json::to_writer(&mut *w, &command).map_err(A::Error::custom)?;
                    first = false;
                }
            }
            w.write_all(b"]")
                .and_then(|_| w.flush())
                .map_err(A::Error::custom)
        }
    }
    let dir = shadow.parent().ok_or("bad shadow path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let file = std::fs::File::open(source).map_err(|e| e.to_string())?;
    let mut de = serde_json::Deserializer::from_reader(BufReader::new(file));
    de.deserialize_seq(Commands {
        build,
        root,
        shadow,
        writer: BufWriter::new(tmp.as_file_mut()),
    })
    .map_err(|e| e.to_string())?;
    de.end().map_err(|e| e.to_string())?;
    tmp.persist(dir.join("compile_commands.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKETCH: &str = "#define LED 13\nint count = 0;\n\nvoid setup() {\n  blinkTimes(3);\n}\n\nvoid loop()\n{\n  if (x) {\n  }\n}\n\nstatic int blinkTimes(int n) {\n  return n; // }\n}\n";

    #[test]
    fn prototypes_and_map() {
        let s = build(SKETCH);
        let lines: Vec<&str> = s.text.lines().collect();
        assert_eq!(lines[0], "#include <Arduino.h>");
        // inserted before `void setup()` (sketch line 3)
        assert_eq!(lines[4], "void setup();");
        assert_eq!(lines[5], "void loop();");
        assert_eq!(lines[6], "static int blinkTimes(int n);");
        assert_eq!(s.map.to_shadow(0), 1);
        assert_eq!(s.map.to_shadow(3), 7);
        assert_eq!(lines[7], "void setup() {");
        assert_eq!(s.map.to_sketch(7), Some(3));
        assert_eq!(s.map.to_sketch(5), None);
        assert_eq!(s.map.to_sketch(0), None);
        assert_eq!(s.map.to_sketch(2), Some(1));
        for l in 0..SKETCH.lines().count() {
            assert_eq!(s.map.to_sketch(s.map.to_shadow(l)), Some(l));
        }
    }

    #[test]
    fn no_functions() {
        let s = build("int x;\n");
        assert_eq!(s.map.to_shadow(0), 1);
        assert!(s.text.starts_with("#include <Arduino.h>\nint x;"));
    }

    #[test]
    fn streamed_database_drops_core_commands_and_preserves_last_good_file() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("db.json");
        let shadow = dir.path().join("demo.ino.cpp");
        let db = serde_json::json!([{"file":"/b/core/x.c"},{"file":"/b/sketch/demo.ino.cpp","command":"cc /b/sketch/demo.ino.cpp"},{"file":"/b/sketch/foo.cpp"}]);
        let rewrite = || write_shadow_db(&source, Path::new("/b"), Path::new("/s"), &shadow);
        std::fs::write(&source, db.to_string()).unwrap();
        rewrite().unwrap();
        let output = dir.path().join("compile_commands.json");
        let saved = std::fs::read(&output).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&saved).unwrap(),
            rewrite_compile_db(&db, Path::new("/b"), Path::new("/s"), &shadow)
        );
        std::fs::write(&source, "[{}").unwrap();
        assert!(rewrite().is_err());
        assert_eq!(std::fs::read(output).unwrap(), saved);
    }
    #[test]
    fn rewrite_db() {
        let db = serde_json::json!([
            {"directory": "/b", "file": "/b/sketch/Blink.ino.cpp", "arguments": ["avr-g++", "-c", "/b/sketch/Blink.ino.cpp", "-o", "/b/x.o"]},
            {"directory": "/b", "file": "/b/sketch/util.cpp", "arguments": ["avr-g++", "-c", "/b/sketch/util.cpp"]},
            {"directory": "/b", "file": "/b/core/wiring.c", "arguments": ["avr-gcc"]}
        ]);
        let out = rewrite_compile_db(
            &db,
            Path::new("/b"),
            Path::new("/s/Blink"),
            Path::new("/s/Blink/.lowlvl/clangd/Blink.ino.cpp"),
        );
        let arr = out.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["file"], "/s/Blink/.lowlvl/clangd/Blink.ino.cpp");
        assert_eq!(
            arr[0]["arguments"][2],
            "/s/Blink/.lowlvl/clangd/Blink.ino.cpp"
        );
        assert!(arr[1]["file"].as_str().unwrap().ends_with("util.cpp"));
    }
}
