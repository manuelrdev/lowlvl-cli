// SPDX-License-Identifier: Apache-2.0
//! Look up libraries in arduino-cli's cached `library_index.json` (the
//! Arduino Library Registry, ~10,000 libraries) without downloading anything.
//!
//! The index is ~60 MB, so it is never loaded whole: one release at a time is
//! read from a buffered file and dropped unless it matches.

use serde::Deserialize;
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::path::Path;

/// Everything the Details pane shows for one registry library (latest release).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LibraryMeta {
    pub name: String,
    pub version: String,
    pub author: String,
    pub maintainer: String,
    pub sentence: String,
    pub paragraph: String,
    pub website: String,
    pub category: String,
    pub architectures: Vec<String>,
    pub repository: String,
    pub provides_includes: Vec<String>,
    #[serde(deserialize_with = "dependency_names")]
    pub dependencies: Vec<String>,
    pub size: u64,
}

fn dependency_names<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    struct Dep {
        name: String,
    }
    Ok(Option::<Vec<Dep>>::deserialize(d)?
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.name)
        .collect())
}

/// Compare dotted versions numerically (`1.10.0` > `1.9.2`).
pub fn version_cmp(a: &str, b: &str) -> Ordering {
    let parts = |s: &str| -> Vec<u64> {
        s.split(['.', '-', '+'])
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parts(a).cmp(&parts(b))
}

/// What to look for: free text, or a fixed set of exact names.
pub enum Query {
    Text(String),
    Names(BTreeSet<String>),
}

fn score(meta: &LibraryMeta, terms: &[String], full: &str) -> Option<u32> {
    let name = meta.name.to_lowercase();
    let hay = format!(
        "{name} {} {} {} {} {}",
        meta.sentence.to_lowercase(),
        meta.author.to_lowercase(),
        meta.category.to_lowercase(),
        meta.provides_includes.join(" ").to_lowercase(),
        meta.paragraph.to_lowercase(),
    );
    if !terms.iter().all(|t| hay.contains(t.as_str())) {
        return None;
    }
    let squash = |s: &str| s.replace([' ', '_', '-'], "");
    Some(if name == full || squash(&name) == squash(full) {
        0
    } else if name.starts_with(full) {
        1
    } else if name.contains(full) {
        2
    } else if terms.iter().all(|t| name.contains(t.as_str())) {
        3
    } else {
        4
    })
}

struct Hits {
    query: Query,
    terms: Vec<String>,
    full: String,
    limit: usize,
    found: HashMap<String, (u32, LibraryMeta)>,
}

impl Hits {
    fn offer(&mut self, meta: LibraryMeta) {
        let rank = match &self.query {
            Query::Names(names) => names.contains(&meta.name).then_some(0),
            Query::Text(_) => score(&meta, &self.terms, &self.full),
        };
        let Some(rank) = rank else { return };
        match self.found.get_mut(&meta.name) {
            Some((_, old)) => {
                if version_cmp(&meta.version, &old.version) == Ordering::Greater {
                    *old = meta;
                }
            }
            None => {
                self.found.insert(meta.name.clone(), (rank, meta));
                // Keep memory flat on broad queries: drop the weakest matches.
                if self.found.len() > self.limit * 4 {
                    let mut ranked: Vec<_> = self
                        .found
                        .iter()
                        .map(|(k, (r, _))| (*r, k.clone()))
                        .collect();
                    ranked.sort();
                    for (_, k) in ranked.into_iter().skip(self.limit * 2) {
                        self.found.remove(&k);
                    }
                }
            }
        }
    }

    fn finish(self) -> Vec<LibraryMeta> {
        let mut v: Vec<_> = self.found.into_values().collect();
        v.sort_by(|(ra, a), (rb, b)| {
            ra.cmp(rb)
                .then_with(|| a.name.len().cmp(&b.name.len()))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        v.into_iter().take(self.limit).map(|(_, m)| m).collect()
    }
}

struct Releases<'a>(&'a mut Hits);

impl<'de> Visitor<'de> for Releases<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an array of library releases")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(meta) = seq.next_element::<LibraryMeta>()? {
            self.0.offer(meta);
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Releases<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

struct Root<'a>(&'a mut Hits);

impl<'de> Visitor<'de> for Root<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a library index object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if key == "libraries" {
                map.next_value_seed(Releases(self.0))?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

/// Search an index stream. At most `limit` libraries, best matches first.
pub fn search_reader(
    reader: impl std::io::Read,
    query: Query,
    limit: usize,
) -> Result<Vec<LibraryMeta>, String> {
    let (terms, full) = match &query {
        Query::Text(q) => {
            let full = q.trim().to_lowercase();
            (full.split_whitespace().map(str::to_owned).collect(), full)
        }
        Query::Names(_) => (Vec::new(), String::new()),
    };
    let mut hits = Hits {
        query,
        terms,
        full,
        limit: limit.max(1),
        found: HashMap::new(),
    };
    let mut de = serde_json::Deserializer::from_reader(reader);
    de.deserialize_map(Root(&mut hits))
        .map_err(|e| format!("library index: {e}"))?;
    Ok(hits.finish())
}

/// The cached index inside an arduino-cli data directory, if present.
pub fn index_path(data_dir: &Path) -> Option<std::path::PathBuf> {
    let p = data_dir.join("library_index.json");
    (p.is_file() && !p.is_symlink()).then_some(p)
}

/// Search the cached index file (never touches the network).
pub fn search(path: &Path, query: Query, limit: usize) -> Result<Vec<LibraryMeta>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    search_reader(
        std::io::BufReader::with_capacity(64 * 1024, file),
        query,
        limit,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{"libraries":[
      {"name":"Servo","version":"1.1.8","author":"Michael Margolis","sentence":"Control servo motors.",
       "category":"Device Control","architectures":["avr","sam"],"providesIncludes":["Servo.h"],"size":10},
      {"name":"Servo","version":"1.2.2","author":"Michael Margolis, Arduino","sentence":"Allows Arduino boards to control a variety of servo motors.",
       "paragraph":"Can drive up to 12 motors.","category":"Device Control","architectures":["avr","megaavr","sam","samd","renesas"],
       "repository":"https://github.com/arduino-libraries/Servo.git","providesIncludes":["Servo.h"],"size":62000,
       "dependencies":[{"name":"Wire"}]},
      {"name":"ESP32Servo","version":"3.0.6","author":"Kevin Harrington","sentence":"Servo for ESP32",
       "category":"Device Control","architectures":["esp32"],"providesIncludes":["ESP32Servo.h"]},
      {"name":"FastLED","version":"3.9.0","author":"Daniel Garcia","sentence":"Multi-platform LED library",
       "category":"Display","architectures":["*"],"providesIncludes":["FastLED.h"]}
    ],"signature":"x"}"#;

    #[test]
    fn finds_latest_release_and_ranks_exact_names_first() {
        let hits = search_reader(INDEX.as_bytes(), Query::Text("servo".into()), 10).unwrap();
        assert_eq!(
            hits.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["Servo", "ESP32Servo"]
        );
        let servo = &hits[0];
        assert_eq!(servo.version, "1.2.2");
        assert_eq!(servo.dependencies, ["Wire"]);
        assert_eq!(servo.provides_includes, ["Servo.h"]);
        assert!(servo.architectures.contains(&"renesas".to_string()));
    }

    #[test]
    fn multi_word_queries_and_exact_name_sets() {
        let hits = search_reader(INDEX.as_bytes(), Query::Text("led platform".into()), 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "FastLED");
        let names = ["FastLED".to_string()].into();
        let hits = search_reader(INDEX.as_bytes(), Query::Names(names), 10).unwrap();
        assert_eq!(hits[0].name, "FastLED");
        assert!(
            search_reader(
                INDEX.as_bytes(),
                Query::Text("nothing-like-this".into()),
                10
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(version_cmp("1.10.0", "1.9.9"), Ordering::Greater);
    }

    #[test]
    fn limits_results_and_rejects_garbage() {
        let hits = search_reader(INDEX.as_bytes(), Query::Text("e".into()), 2).unwrap();
        assert_eq!(hits.len(), 2);
        assert!(search_reader(&b"{not json"[..], Query::Text("x".into()), 5).is_err());
    }
}
