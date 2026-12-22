// SPDX-License-Identifier: Apache-2.0
//! Fritzing `.fzpz` part importer.
//!
//! A `.fzpz` is a zip of one `.fzp` (XML module description) and its view
//! SVGs (`svg.breadboard.*.svg`, `svg.schematic.*.svg`, `svg.pcb.*.svg`,
//! `svg.icon.*.svg`). We read title, author, tags, properties, description,
//! connectors and buses from the `.fzp`, then locate every connector's
//! `svgId` (or `terminalId`) element in the breadboard SVG and convert its
//! centre from the SVG's viewBox to 0.1" units, so wires snap onto the
//! part's real pins. Connector elements are often invisible, so positions
//! come from the SVG geometry itself (with every ancestor transform), not
//! from a renderer that might drop them.
//!
//! Archives are untrusted: entries with path traversal, absolute paths or
//! drive letters are rejected, and entry count and sizes are capped.

use crate::part::{Brand, Kind, PartDef, PinDef, safe_id};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::sync::Arc;

pub const MAX_ENTRIES: usize = 256;
pub const MAX_FILE: u64 = 8 * 1024 * 1024;
pub const MAX_TOTAL: u64 = 32 * 1024 * 1024;

/// Every view of an imported part.
#[derive(Debug, Clone, Default)]
pub struct Views {
    pub breadboard: Option<String>,
    pub schematic: Option<String>,
    pub pcb: Option<String>,
    pub icon: Option<String>,
}

/// Import a `.fzpz` archive.
pub fn import(bytes: &[u8]) -> Result<(PartDef, Views), String> {
    let files = unzip(bytes)?;
    let (_, fzp) = files
        .iter()
        .find(|(name, _)| name.ends_with(".fzp"))
        .ok_or("the archive has no .fzp part description")?;
    let fzp = std::str::from_utf8(fzp).map_err(|_| "the .fzp file is not UTF-8")?;
    parse(fzp, &|image: &str| {
        // `breadboard/foo.svg` is stored as `svg.breadboard.foo.svg`
        let flat = format!("svg.{}", image.replace('/', "."));
        files
            .iter()
            .find(|(n, _)| {
                *n == flat
                    || *n == image
                    || n.ends_with(&format!("/{flat}"))
                    || n.ends_with(&format!("/{image}"))
            })
            .and_then(|(_, b)| String::from_utf8(b.clone()).ok())
    })
}

/// Safe in-memory unzip with caps on entry count and sizes.
pub fn unzip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("not a valid .fzpz (zip) archive: {e}"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!(
            "the archive has {} entries (limit {MAX_ENTRIES})",
            zip.len()
        ));
    }
    let mut out = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut f = zip
            .by_index(i)
            .map_err(|e| format!("broken archive entry: {e}"))?;
        let name = f
            .name()
            .map_err(|e| format!("unsafe path in archive: {e}"))?
            .to_string();
        if !safe_entry(&name) {
            return Err(format!("unsafe path in archive: {name:?}"));
        }
        if f.is_dir() {
            continue;
        }
        if f.size() > MAX_FILE {
            return Err(format!("{name} is larger than {} MiB", MAX_FILE >> 20));
        }
        let mut buf = Vec::new();
        (&mut f)
            .take(MAX_FILE + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("{name}: {e}"))?;
        if buf.len() as u64 > MAX_FILE {
            return Err(format!("{name} is larger than {} MiB", MAX_FILE >> 20));
        }
        total += buf.len() as u64;
        if total > MAX_TOTAL {
            return Err(format!(
                "the archive unpacks to more than {} MiB",
                MAX_TOTAL >> 20
            ));
        }
        out.push((name, buf));
    }
    Ok(out)
}

fn safe_entry(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.starts_with('\\')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.split('/').any(|c| c == "..")
}

fn text(node: Option<roxmltree::Node>) -> String {
    node.map(|n| {
        n.descendants()
            .filter(|d| d.is_text())
            .filter_map(|d| d.text())
            .collect::<String>()
            .trim()
            .to_string()
    })
    .unwrap_or_default()
}

fn child<'a, 'i>(n: roxmltree::Node<'a, 'i>, tag: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(tag))
}

/// Strip HTML tags from Fritzing descriptions.
fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parse a `.fzp` with a resolver for its view SVGs.
pub fn parse(
    fzp: &str,
    svg_for: &dyn Fn(&str) -> Option<String>,
) -> Result<(PartDef, Views), String> {
    let doc = roxmltree::Document::parse(fzp).map_err(|e| format!("malformed .fzp XML: {e}"))?;
    let module = doc.root_element();
    if !module.has_tag_name("module") {
        return Err("the .fzp has no <module> element".into());
    }
    let title = text(child(module, "title"));
    if title.is_empty() {
        return Err("the part has no <title>".into());
    }
    let author = text(child(module, "author"));
    let description = plain(&text(child(module, "description")));
    let tags: Vec<String> = child(module, "tags")
        .map(|t| {
            t.children()
                .filter(|c| c.has_tag_name("tag"))
                .map(|c| text(Some(c)))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut props = BTreeMap::new();
    if let Some(p) = child(module, "properties") {
        for prop in p.children().filter(|c| c.has_tag_name("property")) {
            if let Some(name) = prop.attribute("name") {
                props.insert(name.to_ascii_lowercase(), text(Some(prop)));
            }
        }
    }
    let views_node = child(module, "views");
    let image = |view: &str| -> Option<String> {
        let v = child(views_node?, view)?;
        let layers = child(v, "layers")?;
        layers.attribute("image").map(String::from)
    };
    let mut views = Views::default();
    let bb_image = image("breadboardView");
    views.breadboard = bb_image.as_deref().and_then(svg_for);
    views.schematic = image("schematicView").as_deref().and_then(svg_for);
    views.pcb = image("pcbView").as_deref().and_then(svg_for);
    views.icon = image("iconView").as_deref().and_then(svg_for);
    let bb = views
        .breadboard
        .as_deref()
        .ok_or("the part has no breadboard-view SVG")?;
    let geom = SvgGeometry::parse(bb)?;
    let mut pins = Vec::new();
    let connectors = child(module, "connectors").ok_or("the part has no <connectors>")?;
    for c in connectors
        .children()
        .filter(|c| c.has_tag_name("connector"))
    {
        let Some(id) = c.attribute("id") else {
            continue;
        };
        let name = c.attribute("name").unwrap_or(id).to_string();
        let p = child(c, "views")
            .and_then(|v| child(v, "breadboardView"))
            .and_then(|v| child(v, "p"));
        let Some(p) = p else { continue };
        let pos = p
            .attribute("terminalId")
            .and_then(|t| geom.center(t))
            .or_else(|| p.attribute("svgId").and_then(|s| geom.center(s)));
        let Some((x, y)) = pos else {
            return Err(format!(
                "connector {id} ({name}): its svgId is not in the breadboard SVG"
            ));
        };
        pins.push(PinDef {
            id: id.to_string(),
            name,
            x,
            y,
            description: text(child(c, "description")),
        });
    }
    if pins.is_empty() {
        return Err("the part has no connectors with breadboard positions".into());
    }
    let mut buses = Vec::new();
    if let Some(b) = child(module, "buses") {
        for bus in b.children().filter(|c| c.has_tag_name("bus")) {
            let members: Vec<String> = bus
                .children()
                .filter(|c| c.has_tag_name("nodeMember"))
                .filter_map(|m| m.attribute("connectorId").map(String::from))
                .filter(|m| pins.iter().any(|p| &p.id == m))
                .collect();
            if members.len() > 1 {
                buses.push(members);
            }
        }
    }
    let hint = format!("{author} {} {title}", tags.join(" "));
    let family = props
        .get("family")
        .cloned()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = if family.contains("sensor") || hint.to_ascii_lowercase().contains("sensor") {
        Kind::Sensor
    } else if ["resistor", "capacitor", "diode", "led", "inductor"]
        .iter()
        .any(|k| family.contains(k))
    {
        Kind::Passive
    } else {
        Kind::Breakout
    };
    let module_id = module.attribute("moduleId").unwrap_or(&title);
    let id = format!(
        "fz-{}-{:08x}",
        lowlvl_core::paths::slugify(&title),
        fnv(module_id)
    );
    let id: String = id.chars().take(64).collect();
    if !safe_id(&id) {
        return Err("could not derive a safe part id".into());
    }
    let mut all_tags = tags;
    all_tags.push("imported".into());
    all_tags.push("fritzing".into());
    Ok((
        PartDef {
            id,
            title,
            brand: Brand::guess(&hint),
            description,
            kind,
            size: geom.size,
            pins,
            buses,
            props,
            mcu: None,
            color: 0x455A64,
            svg: Some(Arc::new(bb.to_string())),
            tags: all_tags,
        },
        views,
    ))
}

fn fnv(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    })
}

/// Affine transform `[a b c d e f]` (SVG matrix order).
type Mat = [f64; 6];
const IDENTITY: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(m: Mat, n: Mat) -> Mat {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

fn apply(m: Mat, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn numbers(s: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<f64>| {
        if let Ok(v) = cur.parse() {
            out.push(v);
        }
        cur.clear();
    };
    let mut prev = ' ';
    for c in s.chars() {
        let starts_new = (c == '-' || c == '+') && !matches!(prev, 'e' | 'E');
        if c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || c == '-' || c == '+' {
            if starts_new || (c == '.' && cur.contains('.') && !cur.contains(['e', 'E'])) {
                flush(&mut cur, &mut out);
            }
            cur.push(c);
        } else {
            flush(&mut cur, &mut out);
        }
        prev = c;
    }
    flush(&mut cur, &mut out);
    out
}

fn parse_transform(s: &str) -> Mat {
    let mut m = IDENTITY;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else {
            continue;
        };
        let a = numbers(args);
        let get = |i: usize, d: f64| a.get(i).copied().unwrap_or(d);
        let t = match name.trim().trim_start_matches(',').trim() {
            "matrix" if a.len() == 6 => [a[0], a[1], a[2], a[3], a[4], a[5]],
            "translate" => [1.0, 0.0, 0.0, 1.0, get(0, 0.0), get(1, 0.0)],
            "scale" => [get(0, 1.0), 0.0, 0.0, get(1, get(0, 1.0)), 0.0, 0.0],
            "rotate" => {
                let r = get(0, 0.0).to_radians();
                let (s, c) = r.sin_cos();
                let (cx, cy) = (get(1, 0.0), get(2, 0.0));
                let rot = [c, s, -s, c, 0.0, 0.0];
                mul(
                    mul([1.0, 0.0, 0.0, 1.0, cx, cy], rot),
                    [1.0, 0.0, 0.0, 1.0, -cx, -cy],
                )
            }
            "skewX" => [1.0, 0.0, get(0, 0.0).to_radians().tan(), 1.0, 0.0, 0.0],
            "skewY" => [1.0, get(0, 0.0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => IDENTITY,
        };
        m = mul(m, t);
    }
    m
}

/// Length in inches from an SVG length (`0.4in`, `10.16mm`, `28.8px`, `36pt`).
fn inches(s: &str) -> Option<f64> {
    let s = s.trim();
    let split = s
        .find(|c: char| c.is_ascii_alphabetic() || c == '%')
        .unwrap_or(s.len());
    let v: f64 = s[..split].trim().parse().ok()?;
    let unit = &s[split..];
    Some(match unit {
        "in" => v,
        "mm" => v / 25.4,
        "cm" => v / 2.54,
        "pt" => v / 72.0,
        "pc" => v / 6.0,
        // Fritzing treats unitless sizes as 90 dpi (older Illustrator: 72)
        "px" | "" => v / 90.0,
        _ => return None,
    })
}

/// Deepest nesting accepted in part artwork (real parts stay below 20):
/// drawing walks the groups recursively.
const MAX_DEPTH: usize = 128;

/// Refuse artwork nested so deeply that it could exhaust the stack.
pub fn check_depth(svg: &str) -> Result<(), String> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    // malformed artwork is reported by whoever uses it
    let Ok(doc) = roxmltree::Document::parse_with_options(svg, opts) else {
        return Ok(());
    };
    let mut stack = vec![(doc.root(), 0)];
    while let Some((n, depth)) = stack.pop() {
        if depth > MAX_DEPTH {
            return Err(format!(
                "the artwork nests elements more than {MAX_DEPTH} deep"
            ));
        }
        stack.extend(n.children().map(|c| (c, depth + 1)));
    }
    Ok(())
}

/// Element geometry of an SVG, mapped into 0.1" units.
pub struct SvgGeometry {
    pub size: (f32, f32),
    to_units: Mat,
    centers: HashMap<String, (f64, f64)>,
}

impl SvgGeometry {
    pub fn parse(svg: &str) -> Result<Self, String> {
        if svg.len() as u64 > MAX_FILE {
            return Err("the breadboard SVG is too large".into());
        }
        check_depth(svg)?;
        let opts = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let doc = roxmltree::Document::parse_with_options(svg, opts)
            .map_err(|e| format!("malformed breadboard SVG: {e}"))?;
        let root = doc.root_element();
        let vb = root
            .attribute("viewBox")
            .map(numbers)
            .filter(|v| v.len() == 4);
        let w_in = root.attribute("width").and_then(inches);
        let h_in = root.attribute("height").and_then(inches);
        let (vx, vy, vw, vh) = match &vb {
            Some(v) => (v[0], v[1], v[2], v[3]),
            None => (
                0.0,
                0.0,
                w_in.unwrap_or(1.0) * 90.0,
                h_in.unwrap_or(1.0) * 90.0,
            ),
        };
        if !(vw > 0.0
            && vh > 0.0
            && vw.is_finite()
            && vh.is_finite()
            && vx.is_finite()
            && vy.is_finite())
        {
            return Err("the breadboard SVG has an empty or invalid viewBox".into());
        }
        let w_in = w_in.unwrap_or(vw / 90.0);
        let h_in = h_in.unwrap_or(vh / 90.0);
        // 0.05" to 40": anything else is not a breadboard part
        if !((0.05..=40.0).contains(&w_in) && (0.05..=40.0).contains(&h_in)) {
            return Err(format!(
                "the breadboard SVG is {w_in:.2}\" × {h_in:.2}\" (expected 0.05\"–40\")"
            ));
        }
        let (sx, sy) = (w_in * 10.0 / vw, h_in * 10.0 / vh);
        let to_units = [sx, 0.0, 0.0, sy, -vx * sx, -vy * sy];
        // one depth-first pass, composing each element's transform with its parent's
        let mut centers = HashMap::new();
        let mut stack = vec![(root, IDENTITY)];
        while let Some((node, parent)) = stack.pop() {
            let m = match node.attribute("transform") {
                Some(t) => mul(parent, parse_transform(t)),
                None => parent,
            };
            if let (Some(id), Some(bbox)) = (node.attribute("id"), local_bbox(node)) {
                let corners = [
                    apply(m, bbox.0, bbox.1),
                    apply(m, bbox.2, bbox.1),
                    apply(m, bbox.0, bbox.3),
                    apply(m, bbox.2, bbox.3),
                ];
                let cx = corners.iter().map(|c| c.0).sum::<f64>() / 4.0;
                let cy = corners.iter().map(|c| c.1).sum::<f64>() / 4.0;
                if cx.is_finite() && cy.is_finite() {
                    centers.insert(id.to_string(), (cx, cy));
                }
            }
            stack.extend(node.children().filter(|c| c.is_element()).map(|c| (c, m)));
        }
        Ok(Self {
            size: ((w_in * 10.0) as f32, (h_in * 10.0) as f32),
            to_units,
            centers,
        })
    }

    /// Centre of element `id` in 0.1" units.
    pub fn center(&self, id: &str) -> Option<(f32, f32)> {
        let (x, y) = self.centers.get(id)?;
        let (ux, uy) = apply(self.to_units, *x, *y);
        (ux.is_finite() && uy.is_finite()).then_some((ux as f32, uy as f32))
    }
}

/// Untransformed bounding box `(x0, y0, x1, y1)` of a shape element.
fn local_bbox(n: roxmltree::Node) -> Option<(f64, f64, f64, f64)> {
    let f = |a: &str| {
        n.attribute(a)
            .and_then(|v| numbers(v).first().copied())
            .unwrap_or(0.0)
    };
    let tag = n.tag_name().name();
    let points = |pts: Vec<f64>| -> Option<(f64, f64, f64, f64)> {
        let xs = pts.iter().step_by(2);
        let ys = pts.iter().skip(1).step_by(2);
        let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        (x0 <= x1 && y0 <= y1).then_some((x0, y0, x1, y1))
    };
    match tag {
        "rect" | "image" | "use" => {
            let (x, y) = (f("x"), f("y"));
            Some((x, y, x + f("width"), y + f("height")))
        }
        "circle" => {
            let (cx, cy, r) = (f("cx"), f("cy"), f("r"));
            Some((cx - r, cy - r, cx + r, cy + r))
        }
        "ellipse" => {
            let (cx, cy, rx, ry) = (f("cx"), f("cy"), f("rx"), f("ry"));
            Some((cx - rx, cy - ry, cx + rx, cy + ry))
        }
        "line" => Some((
            f("x1").min(f("x2")),
            f("y1").min(f("y2")),
            f("x1").max(f("x2")),
            f("y1").max(f("y2")),
        )),
        "polygon" | "polyline" => points(numbers(n.attribute("points")?)),
        "path" => path_bbox(n.attribute("d")?),
        "g" => {
            // a group's box: union of its children's (untransformed) boxes
            let boxes: Vec<_> = n
                .children()
                .filter(|c| c.is_element())
                .filter_map(|c| {
                    let b = local_bbox(c)?;
                    let m = c
                        .attribute("transform")
                        .map(parse_transform)
                        .unwrap_or(IDENTITY);
                    let a = apply(m, b.0, b.1);
                    let z = apply(m, b.2, b.3);
                    Some((a.0.min(z.0), a.1.min(z.1), a.0.max(z.0), a.1.max(z.1)))
                })
                .collect();
            let first = *boxes.first()?;
            Some(boxes.iter().fold(first, |a, b| {
                (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
            }))
        }
        _ => None,
    }
}

/// Bounding box of a path's end points (good enough for connector pads).
fn path_bbox(d: &str) -> Option<(f64, f64, f64, f64)> {
    let mut pts = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let (mut sx, mut sy) = (0.0, 0.0);
    let mut cmd = 'M';
    let mut nums: Vec<f64> = Vec::new();
    let mut tokens: Vec<(char, Vec<f64>)> = Vec::new();
    let mut buf = String::new();
    for c in d.chars() {
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            nums.extend(numbers(&buf));
            buf.clear();
            tokens.push((cmd, std::mem::take(&mut nums)));
            cmd = c;
        } else {
            buf.push(c);
        }
    }
    nums.extend(numbers(&buf));
    tokens.push((cmd, nums));
    for (c, a) in tokens {
        let rel = c.is_ascii_lowercase();
        let step = match c.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'S' | 'Q' => 4,
            'C' => 6,
            'A' => 7,
            'Z' => {
                x = sx;
                y = sy;
                continue;
            }
            _ => continue,
        };
        for (i, chunk) in a.chunks(step).enumerate() {
            if chunk.len() < step {
                break;
            }
            let (nx, ny) = match c.to_ascii_uppercase() {
                'H' => (if rel { x + chunk[0] } else { chunk[0] }, y),
                'V' => (x, if rel { y + chunk[0] } else { chunk[0] }),
                _ => {
                    let (px, py) = (chunk[step - 2], chunk[step - 1]);
                    if rel { (x + px, y + py) } else { (px, py) }
                }
            };
            x = nx;
            y = ny;
            if c.eq_ignore_ascii_case(&'M') && i == 0 {
                sx = x;
                sy = y;
            }
            pts.push(x);
            pts.push(y);
        }
    }
    if pts.len() < 2 {
        return None;
    }
    let xs = pts.iter().step_by(2);
    let ys = pts.iter().skip(1).step_by(2);
    let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    Some((x0, y0, x1, y1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const FZP: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<module fritzingVersion="0.9.3" moduleId="SeeedGroveLightSensorModuleID">
  <version>4</version>
  <author>Seeed Studio</author>
  <title>Grove Light Sensor</title>
  <tags><tag>grove</tag><tag>light</tag></tags>
  <properties><property name="family">Light Sensor</property><property name="variant">v1.2</property></properties>
  <description>&lt;p&gt;Analog &lt;b&gt;light&lt;/b&gt; sensor&lt;/p&gt;</description>
  <views>
    <iconView><layers image="icon/grove_light.svg"><layer layerId="icon"/></layers></iconView>
    <breadboardView><layers image="breadboard/grove_light.svg"><layer layerId="breadboard"/></layers></breadboardView>
    <schematicView><layers image="schematic/grove_light.svg"><layer layerId="schematic"/></layers></schematicView>
    <pcbView><layers image="pcb/grove_light.svg"><layer layerId="copper0"/></layers></pcbView>
  </views>
  <connectors>
    <connector id="connector0" name="SIG" type="male">
      <description>Signal</description>
      <views><breadboardView><p layer="breadboard" svgId="connector0pin" terminalId="connector0terminal"/></breadboardView></views>
    </connector>
    <connector id="connector1" name="NC" type="male">
      <views><breadboardView><p layer="breadboard" svgId="connector1pin"/></breadboardView></views>
    </connector>
    <connector id="connector2" name="VCC" type="male">
      <views><breadboardView><p layer="breadboard" svgId="connector2pin"/></breadboardView></views>
    </connector>
    <connector id="connector3" name="GND" type="male">
      <views><breadboardView><p layer="breadboard" svgId="connector3pin"/></breadboardView></views>
    </connector>
  </connectors>
  <buses><bus id="g"><nodeMember connectorId="connector1"/><nodeMember connectorId="connector3"/></bus></buses>
</module>"#;

    /// 0.8 x 0.4 in, viewBox in 1/1000 in; pins on a 0.1" grid.
    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="0.8in" height="0.4in" viewBox="0 0 800 400">
  <rect x="0" y="0" width="800" height="400" fill="#2a6"/>
  <g transform="translate(100,300)">
    <rect id="connector0pin" x="-25" y="-25" width="50" height="50" fill="none"/>
    <rect id="connector0terminal" x="-5" y="70" width="10" height="10" fill="none" stroke="none"/>
  </g>
  <circle id="connector1pin" cx="300" cy="300" r="25" fill="none"/>
  <g transform="matrix(1 0 0 1 500 300)"><path id="connector2pin" d="M-25-25h50v50h-50z" fill="none"/></g>
  <g transform="scale(2)"><ellipse id="connector3pin" cx="350" cy="150" rx="10" ry="10"/></g>
</svg>"##;

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in files {
                z.start_file(*name, opts).unwrap();
                z.write_all(data).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn imports_fzpz_with_exact_connector_positions() {
        let bytes = archive(&[
            ("part.grove_light.fzp", FZP.as_bytes()),
            ("svg.breadboard.grove_light.svg", SVG.as_bytes()),
            ("svg.icon.grove_light.svg", SVG.as_bytes()),
        ]);
        let (part, views) = import(&bytes).unwrap();
        assert_eq!(part.title, "Grove Light Sensor");
        assert_eq!(part.brand, Brand::Seeed);
        assert_eq!(part.kind, Kind::Sensor);
        assert_eq!(part.description, "Analog light sensor");
        assert_eq!(part.prop("variant"), Some("v1.2"));
        assert_eq!(part.size, (8.0, 4.0));
        assert!(views.icon.is_some() && views.schematic.is_none());
        let at = |id: &str| {
            let p = part.pin(id).unwrap();
            (p.x, p.y)
        };
        let close =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4;
        // connector0 uses its terminal (translate + rect): (100, 375) → (1.0, 3.75)
        assert!(
            close(at("connector0"), (1.0, 3.75)),
            "{:?}",
            at("connector0")
        );
        assert!(
            close(at("connector1"), (3.0, 3.0)),
            "{:?}",
            at("connector1")
        );
        assert!(
            close(at("connector2"), (5.0, 3.0)),
            "{:?}",
            at("connector2")
        );
        // scale(2) of (350, 150) = (700, 300)
        assert!(
            close(at("connector3"), (7.0, 3.0)),
            "{:?}",
            at("connector3")
        );
        assert_eq!(part.pin("connector0").unwrap().name, "SIG");
        assert_eq!(
            part.buses,
            vec![vec!["connector1".to_string(), "connector3".to_string()]]
        );
        assert!(part.tags.contains(&"imported".to_string()));
        assert!(safe_id(&part.id));
        assert!(part.svg.is_some());
    }

    #[test]
    fn rejects_path_traversal() {
        for evil in [
            "../evil.fzp",
            "a/../../evil.fzp",
            "/etc/passwd",
            "C:\\x.fzp",
            "a\\b.fzp",
        ] {
            let bytes = archive(&[(evil, FZP.as_bytes())]);
            let err = import(&bytes).unwrap_err();
            assert!(err.contains("unsafe path"), "{evil}: {err}");
        }
    }

    #[test]
    fn malformed_inputs_fail_gracefully() {
        assert!(import(b"not a zip").unwrap_err().contains("not a valid"));
        let no_fzp = archive(&[("readme.txt", b"hi")]);
        assert!(import(&no_fzp).unwrap_err().contains("no .fzp"));
        let bad_xml = archive(&[("p.fzp", b"<module><title>x</title")]);
        assert!(import(&bad_xml).unwrap_err().contains("malformed"));
        let no_svg = archive(&[("p.fzp", FZP.as_bytes())]);
        assert!(import(&no_svg).unwrap_err().contains("breadboard-view SVG"));
        let missing_pin = SVG.replace("connector2pin", "other");
        let bytes = archive(&[
            ("p.fzp", FZP.as_bytes()),
            ("svg.breadboard.grove_light.svg", missing_pin.as_bytes()),
        ]);
        assert!(import(&bytes).unwrap_err().contains("connector2"));
    }

    #[test]
    fn deeply_nested_artwork_is_refused() {
        let nest = |n: usize| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="1in" height="1in" viewBox="0 0 1 1">{}<rect id="r" width="1" height="1"/>{}</svg>"#,
                r#"<g id="g">"#.repeat(n),
                "</g>".repeat(n)
            )
        };
        assert!(SvgGeometry::parse(&nest(100)).is_ok());
        let err = SvgGeometry::parse(&nest(100_000)).err().unwrap();
        assert!(err.contains("nests"), "{err}");
    }

    #[test]
    fn caps_oversized_entries() {
        let big = vec![b' '; (MAX_FILE + 10) as usize];
        let bytes = archive(&[("p.fzp", &big)]);
        assert!(import(&bytes).unwrap_err().contains("larger than"));
    }

    #[test]
    fn svg_units_and_transforms() {
        assert_eq!(inches("0.4in"), Some(0.4));
        assert!((inches("25.4mm").unwrap() - 1.0).abs() < 1e-9);
        assert!((inches("90").unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(numbers("1-2.5.5e1"), vec![1.0, -2.5, 5.0]);
        let m = parse_transform("translate(10,20) rotate(90)");
        let (x, y) = apply(m, 1.0, 0.0);
        assert!((x - 10.0).abs() < 1e-9 && (y - 21.0).abs() < 1e-9);
    }
}
