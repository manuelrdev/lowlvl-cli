// SPDX-License-Identifier: Apache-2.0
//! The parts palette's library: built-in parts plus imported ones, which
//! are stored as `<home>/sim-parts/<id>/part.lowlvl-part.json` and reloaded
//! on every launch.

use lowlvl_sim_core::fzpz;
use lowlvl_sim_core::part::{self, Brand, PartDef};
use std::path::{Path, PathBuf};

pub struct Library {
    pub parts: Vec<PartDef>,
    dir: Option<PathBuf>,
    pub warnings: Vec<String>,
}

impl Library {
    pub fn load(dir: Option<PathBuf>) -> Self {
        let mut lib = Self {
            parts: part::catalog(),
            dir,
            warnings: Vec::new(),
        };
        let Some(dir) = lib.dir.clone() else {
            return lib;
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return lib;
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("part.lowlvl-part.json"))
            .filter(|p| p.is_file())
            .collect();
        found.sort();
        for p in found.into_iter().take(1024) {
            match std::fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| part::parse_json_part(&s))
            {
                Ok(mut d) => {
                    if !d.tags.iter().any(|t| t == "imported") {
                        d.tags.push("imported".into());
                    }
                    lib.add(d);
                }
                Err(e) => lib.warnings.push(format!("{}: {e}", p.display())),
            }
        }
        lib
    }

    pub fn get(&self, id: &str) -> Option<&PartDef> {
        self.parts.iter().find(|p| p.id == id)
    }

    fn add(&mut self, d: PartDef) {
        if let Some(old) = self.parts.iter_mut().find(|p| p.id == d.id) {
            *old = d;
        } else {
            self.parts.push(d);
        }
    }

    pub fn is_imported(d: &PartDef) -> bool {
        d.tags.iter().any(|t| t == "imported")
    }

    /// Parts for the palette: matching the search and the brand filter
    /// (`None` = All; `Some(Imported)` = every imported part).
    pub fn filtered(&self, query: &str, brand: Option<Brand>) -> Vec<&PartDef> {
        self.parts
            .iter()
            .filter(|p| p.matches(query))
            .filter(|p| match brand {
                None => true,
                Some(Brand::Imported) => Self::is_imported(p),
                Some(b) => p.brand == b,
            })
            .collect()
    }

    /// Import a `.fzpz` or `.lowlvl-part.json` file and persist it.
    pub fn import(&mut self, path: &Path) -> Result<PartDef, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.len() > fzpz::MAX_TOTAL {
            return Err(format!("{} is too large", path.display()));
        }
        let name = path.to_string_lossy().to_ascii_lowercase();
        let mut def = if name.ends_with(".fzpz") {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            fzpz::import(&bytes)?.0
        } else if name.ends_with(".json") {
            let src = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            part::parse_json_part(&src)?
        } else {
            return Err("import a Fritzing .fzpz or a .lowlvl-part.json file".into());
        };
        if !def.tags.iter().any(|t| t == "imported") {
            def.tags.push("imported".into());
        }
        if part::catalog().iter().any(|b| b.id == def.id) {
            def.id = format!("{}-imported", def.id);
        }
        if let Some(dir) = &self.dir {
            let d = dir.join(&def.id);
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            std::fs::write(d.join("part.lowlvl-part.json"), part::to_json_part(&def))
                .map_err(|e| e.to_string())?;
        }
        self.add(def.clone());
        Ok(def)
    }

    /// Brands that have at least one part, in palette order.
    pub fn brands(&self) -> Vec<Brand> {
        Brand::ALL
            .into_iter()
            .filter(|b| {
                *b == Brand::Imported && self.parts.iter().any(Self::is_imported)
                    || self.parts.iter().any(|p| p.brand == *b)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_parts_persist_and_filter() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("knob.lowlvl-part.json");
        let led = part::catalog().into_iter().find(|p| p.id == "led").unwrap();
        let json = part::to_json_part(&led)
            .replace("\"id\": \"led\"", "\"id\": \"my-knob\"")
            .replace("\"brand\": \"Generic\"", "\"brand\": \"Adafruit\"");
        std::fs::write(&src, json).unwrap();
        let parts_dir = dir.path().join("sim-parts");
        let mut lib = Library::load(Some(parts_dir.clone()));
        let n = lib.parts.len();
        let d = lib.import(&src).unwrap();
        assert_eq!(d.brand, Brand::Adafruit);
        assert_eq!(lib.parts.len(), n + 1);
        assert!(parts_dir.join("my-knob/part.lowlvl-part.json").is_file());
        let again = Library::load(Some(parts_dir));
        assert!(again.get("my-knob").is_some());
        assert_eq!(again.filtered("", Some(Brand::Imported)).len(), 1);
        assert!(
            again
                .filtered("", Some(Brand::Adafruit))
                .iter()
                .any(|p| p.id == "my-knob")
        );
        assert!(again.filtered("xiao", None).len() >= 4);
        assert!(again.brands().contains(&Brand::Imported));
        assert!(lib.import(&dir.path().join("x.txt")).is_err());
    }
}
