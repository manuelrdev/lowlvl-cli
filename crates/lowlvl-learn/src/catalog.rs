// SPDX-License-Identifier: Apache-2.0
//! Every exercise with its files, from the program itself or from a checkout.

use crate::manifest::Exercise;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;

mod content {
    include!(concat!(env!("OUT_DIR"), "/content.rs"));
}

pub struct Catalog {
    /// `exercises/<id>/…`, `support/…` and `lessons/…`.
    files: BTreeMap<String, Cow<'static, [u8]>>,
    pub exercises: Vec<Exercise>,
}

impl Catalog {
    pub fn embedded() -> Result<Self, String> {
        Self::new(
            content::FILES
                .iter()
                .map(|(k, v)| (k.to_string(), Cow::Borrowed(*v)))
                .collect(),
        )
    }

    /// Read a checkout, so exercises can be written without rebuilding.
    pub fn from_checkout(root: &Path) -> Result<Self, String> {
        let mut files = BTreeMap::new();
        for (dir, prefix) in [
            ("learn/exercises", "exercises"),
            ("learn/support", "support"),
            ("docs/wiki/roadmap", "lessons"),
        ] {
            read_tree(&root.join(dir), prefix, &mut files)?;
        }
        Self::new(files)
    }

    fn new(files: BTreeMap<String, Cow<'static, [u8]>>) -> Result<Self, String> {
        let mut exercises = Vec::new();
        for (path, bytes) in &files {
            let Some(dir) = path
                .strip_prefix("exercises/")
                .and_then(|p| p.strip_suffix("/exercise.toml"))
            else {
                continue;
            };
            let src = std::str::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))?;
            let e = Exercise::parse(src).map_err(|e| format!("{path}: {e}"))?;
            if e.id != dir {
                return Err(format!("{path}: the folder must be named {}", e.id));
            }
            for f in &e.starter_files {
                if !files.contains_key(&format!("exercises/{dir}/starter/{f}")) {
                    return Err(format!("{path}: starter/{f} is missing"));
                }
            }
            exercises.push(e);
        }
        exercises.sort_by(|a, b| (a.level, a.order, &a.id).cmp(&(b.level, b.order, &b.id)));
        Ok(Self { files, exercises })
    }

    pub fn get(&self, id: &str) -> Option<&Exercise> {
        self.exercises.iter().find(|e| e.id == id)
    }

    pub fn level(&self, level: u8) -> impl Iterator<Item = &Exercise> {
        self.exercises.iter().filter(move |e| e.level == level)
    }

    pub fn starter(&self, id: &str, file: &str) -> Option<&[u8]> {
        self.file(&format!("exercises/{id}/starter/{file}"))
    }

    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(|b| b.as_ref())
    }

    /// Write every file below `prefix` into `to`.
    pub fn extract(&self, prefix: &str, to: &Path) -> Result<(), String> {
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        for (path, bytes) in &self.files {
            if let Some(rel) = path.strip_prefix(prefix) {
                write_file(&to.join(rel), bytes)?;
            }
        }
        Ok(())
    }
}

pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    std::fs::write(path, bytes).map_err(err)
}

fn read_tree(
    dir: &Path,
    prefix: &str,
    out: &mut BTreeMap<String, Cow<'static, [u8]>>,
) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", dir.display());
    for entry in std::fs::read_dir(dir).map_err(err)? {
        let path = entry.map_err(err)?.path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        let key = format!("{prefix}/{name}");
        if path.is_dir() {
            read_tree(&path, &key, out)?;
        } else {
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            out.insert(key, Cow::Owned(bytes));
        }
    }
    Ok(())
}
