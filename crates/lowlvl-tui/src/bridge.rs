// SPDX-License-Identifier: Apache-2.0
use crate::{app::App, editor::Editor, style::Palette, workspace::Content};
use lowlvl_core::theme::Slot;
use lowlvl_engine::{
    project::Project,
    serial::{SerialEvent, SerialSession},
};
use ratatui::{
    Frame,
    layout::Rect,
    text::Line,
    widgets::{Block, Paragraph},
};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
};
const IDS: [u64; 2] = [u64::MAX - 1, u64::MAX];
#[derive(Default)]
pub struct Bridge {
    pub open: bool,
    pub hex: bool,
    pub linked: bool,
    pub button: Rect,
    pub panel: Rect,
    pub ports: [Option<String>; 2],
    pub roots: [PathBuf; 2],
    sessions: [Option<SerialSession>; 2],
    log: VecDeque<(usize, String)>,
    contexts: BTreeMap<PathBuf, (Option<String>, Option<String>)>,
    last_header: Option<Vec<u8>>,
}
impl Bridge {
    pub fn root_for(&self, path: &Path) -> PathBuf {
        self.contexts
            .keys()
            .filter(|root| path.starts_with(root))
            .max_by_key(|p| p.components().count())
            .cloned()
            .unwrap_or_else(|| path.parent().unwrap_or(path).into())
    }
    pub fn remember(&mut self, root: &Path, env: Option<String>, port: Option<String>) {
        if self.contexts.len() >= 16 && !self.contexts.contains_key(root) {
            self.contexts.pop_first();
        }
        self.contexts.insert(root.into(), (env, port));
    }
    pub fn release(&mut self, port: &str) {
        for s in &mut self.sessions {
            if s.as_ref().is_some_and(|s| s.port == port) {
                s.take();
            }
        }
    }
    fn note(&mut self, n: usize, label: &str, data: &[u8]) {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            % 86400000;
        let data = &data[..data.len().min(256)];
        let s = if self.hex {
            format!("{data:02X?}")
        } else {
            String::from_utf8_lossy(data)
                .chars()
                .filter(|c| !c.is_control())
                .collect()
        };
        if self.log.len() == 128 {
            self.log.pop_front();
        }
        self.log.push_back((
            n,
            format!(
                " {:02}:{:02}:{:02}.{:03}  {} {label}  {s}",
                time / 3600000,
                time / 60000 % 60,
                time / 1000 % 60,
                time % 1000,
                ["A", "B"][n]
            ),
        ));
    }
    pub fn event(&mut self, ev: &SerialEvent) -> bool {
        let id = match ev {
            SerialEvent::Closed { session, .. }
            | SerialEvent::Dropped { session, .. }
            | SerialEvent::Plot { session, .. }
            | SerialEvent::Data { session, .. } => session,
        };
        let Some(n) = IDS.iter().position(|v| v == id) else {
            return false;
        };
        match ev {
            SerialEvent::Data { bytes, .. } => self.note(n, "← RX", bytes),
            SerialEvent::Plot { line, .. } => self.note(n, "← plot", line.as_bytes()),
            SerialEvent::Closed { .. } => {
                self.sessions[n] = None;
                self.note(n, "closed", &[]);
            }
            _ => self.note(n, "dropped bytes", &[]),
        }
        true
    }
    pub fn disconnect(&mut self) {
        self.sessions = [None, None];
    }
    pub fn pair(&mut self, roots: [PathBuf; 2], active: &Path, port: Option<String>) {
        let ports = roots.each_ref().map(|r| {
            if r == active {
                port.clone()
            } else {
                self.contexts.get(r).and_then(|v| v.1.clone())
            }
        });
        if self.roots != roots || self.ports != ports {
            self.disconnect();
        }
        if self.roots != roots {
            self.linked = false;
            self.last_header = None;
            self.log.clear();
        }
        self.ports = ports;
        self.roots = roots;
    }
    pub fn draw(&mut self, f: &mut Frame, p: &Palette, r: Rect) {
        self.panel = r;
        let action = format!(
            " [C] {}   [X] Hex {}   [A] A → B   [B] B → A   [H] shared_proto.h {}   [L] Close",
            if self.sessions.iter().any(Option::is_some) {
                "Stop"
            } else {
                "Open"
            },
            if self.hex { "on " } else { "off" },
            if self.linked { "on " } else { "off" }
        );
        let mut lines = vec![Line::styled(action, p.fg(Slot::UiAccent))];
        for (n, s) in self
            .log
            .iter()
            .rev()
            .take(r.height.saturating_sub(3) as usize)
            .rev()
        {
            lines.push(Line::styled(
                s.clone(),
                p.fg(if *n == 0 {
                    Slot::UiAccent
                } else {
                    Slot::UiAccent2
                }),
            ))
        }
        let title = format!(
            " Link A ↔ B   {} / {} · 115200  ·  {} + letter ",
            self.ports[0].as_deref().unwrap_or("select port A"),
            self.ports[1].as_deref().unwrap_or("select port B"),
            if cfg!(target_os = "macos") {
                "Opt"
            } else {
                "Alt"
            }
        );
        f.render_widget(
            Paragraph::new(lines)
                .block(Block::bordered().title(title).border_style(p.border(true)))
                .style(p.base()),
            r,
        );
    }
}
impl App {
    pub fn switch_context(&mut self) {
        let Some(path) = self.ws.active().content_path() else {
            return;
        };
        if !matches!(self.ws.active().content, Content::Editor(_)) {
            return;
        }
        let Ok((project, _)) = Project::detect(&path) else {
            return;
        };
        if self
            .project
            .as_ref()
            .is_some_and(|p| p.root == project.root)
        {
            return;
        }
        let (env, port) = self
            .desk
            .bridge
            .contexts
            .get(&project.root)
            .cloned()
            .unwrap_or_default();
        self.env_name = env.or_else(|| project.env(None).map(|e| e.0));
        self.selected_port = port;
        self.project = Some(project);
        self.lsp_restart();
    }
    pub fn link_action(&mut self, key: char) {
        let b = &mut self.desk.bridge;
        match key {
            'l' => {
                b.open = !b.open;
                if !b.open {
                    b.disconnect();
                    b.linked = false;
                }
            }
            'h' => {
                b.linked = !b.linked;
                b.last_header = None;
                if b.linked {
                    b.note(0,"Sync enabled. Save shared_proto.h in A. Different existing files are protected.",&[]);
                }
            }
            'x' => b.hex = !b.hex,
            'c' => {
                if self.boards.probing {
                    return;
                }
                if b.sessions.iter().any(Option::is_some) {
                    b.disconnect();
                    return;
                }
                if b.ports[0] == b.ports[1] || b.ports.iter().any(Option::is_none) {
                    b.note(0, "Choose distinct serial ports for both projects", &[]);
                    return;
                }
                for (n, id) in IDS.into_iter().enumerate() {
                    let port = b.ports[n].as_deref().unwrap_or_default();
                    match SerialSession::open(id, port, 115200, self.serial_tx.clone()) {
                        Ok(s) => b.sessions[n] = Some(s),
                        Err(e) => {
                            b.disconnect();
                            b.note(n, &e, &[]);
                            return;
                        }
                    }
                }
            }
            'a' | 'b' => {
                let n = usize::from(key == 'b');
                if let Some(s) = &b.sessions[n] {
                    let packet = if n == 0 { b"PING A\n" } else { b"PING B\n" };
                    s.write(packet.to_vec());
                    b.note(n, "TX →", packet);
                } else {
                    b.note(n, "Open ports first", &[]);
                }
            }
            _ => {}
        }
    }
    pub fn sync_header(&mut self, path: &Path) -> Result<(), String> {
        let b = &mut self.desk.bridge;
        if !b.linked
            || path != b.roots[0].join("shared_proto.h")
            || b.roots[0] == b.roots[1]
            || b.roots[1].as_os_str().is_empty()
        {
            return Ok(());
        }
        let dest = b.roots[1].join("shared_proto.h");
        if path.metadata().map_or(true, |m| m.len() > 262144) {
            return Err("Header exceeds 256 KiB".into());
        }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        if dest.is_symlink()
            || dest.exists()
                && (dest.metadata().map_or(true, |m| m.len() > 262144)
                    || std::fs::read(&dest).map_err(|e| e.to_string())?
                        != *b.last_header.as_ref().unwrap_or(&bytes))
        {
            return Err("Sync paused. Review the existing header in project B.".into());
        }
        let other = self
            .ws
            .windows_mut()
            .iter_mut()
            .find_map(|w| match &mut w.content {
                Content::Editor(e) if e.path.as_ref() == Some(&dest) => Some(e),
                _ => None,
            });
        if other.as_ref().is_some_and(|e| e.is_dirty()) {
            return Err("Sync paused. Save changes in B first.".into());
        }
        let mut copy = Editor::open(path)?;
        copy.save(Some(&dest))?;
        if let Some(e) = other {
            **e = copy;
        }
        b.last_header = Some(bytes);
        b.note(0, "shared_proto.h synced to B", &[]);
        Ok(())
    }
}
#[test]
fn bounded_bridge() {
    let mut b = Bridge::default();
    for _ in 0..1024 {
        b.note(0, "TX", &[0; 512]);
    }
    assert_eq!(b.log.len(), 128);
    b.remember(Path::new("a"), None, Some("COM11".into()));
    b.pair(
        ["a".into(), "b".into()],
        Path::new("b"),
        Some("COM12".into()),
    );
    assert_eq!(b.ports, [Some("COM11".into()), Some("COM12".into())]);
}
