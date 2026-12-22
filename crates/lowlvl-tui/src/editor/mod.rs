// SPDX-License-Identifier: Apache-2.0
//! Rope-backed text editor state: cursor/selection, grouped undo/redo,
//! auto-indent, find/replace, and an incremental highlight cache.

pub mod view;

use lowlvl_core::lex::{LexState, Token, tokenize_line};
use ropey::Rope;
use std::borrow::Cow;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Files larger than this are not opened in the built-in editor.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Edit {
    at: usize,
    removed: String,
    inserted: String,
}

/// Most undo steps kept per document; the oldest are dropped first.
pub const MAX_UNDO_GROUPS: usize = 2000;
/// Most text kept in the undo and redo history together. Whole-document
/// replacements (clang-format, Replace All) on a large file would otherwise
/// keep two copies of the file per step.
pub const MAX_HISTORY_BYTES: usize = 8 * 1024 * 1024;

impl Edit {
    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupKind {
    Typing,
    Deleting,
    Other,
}

#[derive(Debug, Clone)]
struct EditGroup {
    id: u64,
    edits: Vec<Edit>,
    cursor_before: usize,
    cursor_after: usize,
    kind: GroupKind,
    at: Instant,
}

impl EditGroup {
    fn bytes(&self) -> usize {
        self.edits.iter().map(Edit::bytes).sum()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindState {
    pub query: String,
    pub replacement: String,
    /// 0 = query field focused, 1 = replacement field.
    pub field: u8,
    pub replace_mode: bool,
    pub case_sensitive: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    CLike,
    Plain,
}

impl Language {
    pub fn for_path(p: Option<&Path>) -> Self {
        let ext = p
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        match ext.as_deref() {
            None
            | Some(
                "ino" | "pde" | "c" | "cc" | "cpp" | "cxx" | "c++" | "h" | "hh" | "hpp" | "hxx"
                | "tpp" | "ipp" | "s",
            ) => Language::CLike,
            _ => Language::Plain,
        }
    }
}

pub struct Editor {
    pub path: Option<PathBuf>,
    rope: Rope,
    cursor: usize,
    anchor: Option<usize>,
    pref_col: Option<usize>,
    pub scroll_top: usize,
    pub scroll_left: usize,
    undo: Vec<EditGroup>,
    redo: Vec<EditGroup>,
    /// Text held by `undo` and `redo` together, kept under `MAX_HISTORY_BYTES`.
    history_bytes: usize,
    group_seq: u64,
    saved_state: u64,
    /// After a save, the next edit must start a new undo group.
    sealed: bool,
    lex_cache: Vec<LexState>,
    pub find: Option<FindState>,
    pub tab_width: usize,
    pub insert_spaces: bool,
    pub language: Language,
    /// CRLF files are edited as LF and written back as CRLF.
    crlf: bool,
    /// Opened with invalid UTF-8: editing is blocked to avoid corrupting bytes.
    pub read_only: bool,
    /// Last rendered text height (for PageUp/PageDown).
    pub view_height: usize,
    /// Bumped on every change; used as the LSP document version.
    pub version: i32,
    pub untitled_id: u64,
    pub is_example_preview: bool,
    pub example_name: String,
    pub example_run: Option<std::sync::Arc<tempfile::TempDir>>,
}

impl Editor {
    pub fn untitled(id: u64, text: &str) -> Self {
        let mut ed = Self::from_text(Some("Untitled.ino".into()), text);
        ed.path = None;
        ed.untitled_id = id;
        ed.saved_state = u64::MAX;
        ed
    }
    pub fn from_text(path: Option<PathBuf>, text: &str) -> Self {
        let crlf = text.contains("\r\n");
        let normalized: Cow<str> = if crlf {
            Cow::Owned(text.replace("\r\n", "\n"))
        } else {
            Cow::Borrowed(text)
        };
        let language = Language::for_path(path.as_deref());
        Self {
            path,
            rope: Rope::from_str(&normalized),
            cursor: 0,
            anchor: None,
            pref_col: None,
            scroll_top: 0,
            scroll_left: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            history_bytes: 0,
            group_seq: 0,
            saved_state: 0,
            sealed: false,
            lex_cache: vec![LexState::Normal],
            find: None,
            tab_width: 2,
            insert_spaces: true,
            language,
            crlf,
            read_only: false,
            view_height: 20,
            version: 1,
            untitled_id: 0,
            is_example_preview: false,
            example_name: String::new(),
            example_run: None,
        }
    }

    /// Open a file from disk (size-capped; invalid UTF-8 opens read-only).
    pub fn open(path: &Path) -> Result<Self, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!("{} is larger than 16 MiB", path.display()));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (text, lossy) = match String::from_utf8(bytes) {
            Ok(s) => (s, false),
            Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), true),
        };
        let mut ed = Self::from_text(Some(path.to_path_buf()), &text);
        ed.read_only = lossy;
        Ok(ed)
    }

    pub fn stage_example(&mut self, home: &std::path::Path) -> std::io::Result<PathBuf> {
        if self.example_run.is_none() {
            let root = home.join("cache/example-runs");
            std::fs::create_dir_all(&root)?;
            let slug: String = self
                .example_name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .take(48)
                .collect();
            let slug = if slug.is_empty() { "Example" } else { &slug };
            let dir = tempfile::Builder::new()
                .prefix(slug)
                .rand_bytes(0)
                .tempdir_in(&root)
                .or_else(|err| {
                    if err.kind() == std::io::ErrorKind::AlreadyExists {
                        tempfile::Builder::new().prefix(slug).tempdir_in(&root)
                    } else {
                        Err(err)
                    }
                })?;
            self.example_run = Some(std::sync::Arc::new(dir));
        }
        let dir = self.example_run.as_ref().unwrap().path();
        let file = dir.join(dir.file_name().unwrap()).with_extension("ino");
        std::fs::write(&file, self.text())?;
        Ok(file)
    }
    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                if self.is_example_preview {
                    format!("{}.ino [Example]", self.example_name)
                } else {
                    format!("Untitled-{}.ino", self.untitled_id)
                }
            });
        if self.is_dirty() {
            format!("{name} ●")
        } else {
            name
        }
    }

    fn state_id(&self) -> u64 {
        self.undo.last().map_or(0, |g| g.id)
    }

    /// Treat the current text as what is on disk (after an external reload).
    pub fn mark_saved(&mut self) {
        self.saved_state = self.state_id();
        self.sealed = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.state_id() != self.saved_state
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// Line text without its trailing newline.
    pub fn line(&self, i: usize) -> Cow<'_, str> {
        if i >= self.rope.len_lines() {
            return Cow::Borrowed("");
        }
        let l: Cow<str> = self.rope.line(i).into();
        match l {
            Cow::Borrowed(s) => Cow::Borrowed(s.strip_suffix('\n').unwrap_or(s)),
            Cow::Owned(s) => Cow::Owned(s.strip_suffix('\n').unwrap_or(&s).to_string()),
        }
    }

    fn line_len(&self, i: usize) -> usize {
        self.line(i).chars().count()
    }

    pub(crate) fn drag_to(&mut self, line: usize, col: usize) {
        let anchor = self.anchor.unwrap_or(self.cursor);
        self.set_cursor_line_col(line, col);
        self.anchor = Some(anchor);
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// (line, column) both 0-based, column in chars.
    pub fn cursor_line_col(&self) -> (usize, usize) {
        self.line_col(self.cursor)
    }

    fn line_col(&self, pos: usize) -> (usize, usize) {
        let pos = pos.min(self.rope.len_chars());
        let line = self.rope.char_to_line(pos);
        (line, pos - self.rope.line_to_char(line))
    }

    fn pos_of(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.rope.len_lines().saturating_sub(1));
        self.rope.line_to_char(line) + col.min(self.line_len(line))
    }

    pub fn set_cursor_line_col(&mut self, line: usize, col: usize) {
        self.cursor = self.pos_of(line, col);
        self.anchor = None;
        self.pref_col = None;
        self.scroll_to_cursor();
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        self.anchor
            .filter(|a| *a != self.cursor)
            .map(|a| (a.min(self.cursor), a.max(self.cursor)))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection()
            .map(|(s, e)| self.rope.slice(s..e).to_string())
    }

    // ---- low-level edit primitive ---------------------------------------

    fn apply(&mut self, at: usize, end: usize, text: &str) -> Edit {
        let removed = self.rope.slice(at..end).to_string();
        self.rope.remove(at..end);
        self.rope.insert(at, text);
        let line = self.rope.char_to_line(at.min(self.rope.len_chars()));
        self.lex_cache.truncate(line + 1);
        self.version = self.version.wrapping_add(1);
        Edit {
            at,
            removed,
            inserted: text.to_string(),
        }
    }

    fn replace(&mut self, start: usize, end: usize, text: &str, kind: GroupKind) {
        if self.read_only {
            return;
        }
        let before = self.cursor;
        let edit = self.apply(start, end, text);
        self.cursor = start + text.chars().count();
        self.anchor = None;
        self.pref_col = None;
        for g in self.redo.drain(..) {
            self.history_bytes -= g.bytes();
        }
        self.history_bytes += edit.bytes();
        let now = Instant::now();
        let merge = match self.undo.last() {
            Some(g)
                if g.kind == kind
                    && kind != GroupKind::Other
                    && now.duration_since(g.at) < Duration::from_secs(2) =>
            {
                let last = g.edits.last();
                match (kind, last) {
                    (GroupKind::Typing, Some(l)) => {
                        l.at + l.inserted.chars().count() == start
                            && !text.contains('\n')
                            && !(text.starts_with(' ') && !l.inserted.ends_with(' '))
                    }
                    (GroupKind::Deleting, Some(l)) => l.at == end || l.at == start,
                    _ => false,
                }
            }
            _ => false,
        };
        let merge = merge && !self.sealed;
        self.sealed = false;
        if merge && let Some(g) = self.undo.last_mut() {
            g.edits.push(edit);
            g.cursor_after = self.cursor;
            g.at = now;
        } else {
            self.group_seq += 1;
            self.undo.push(EditGroup {
                id: self.group_seq,
                edits: vec![edit],
                cursor_before: before,
                cursor_after: self.cursor,
                kind,
                at: now,
            });
        }
        // Drop the oldest steps; the newest one is always kept so the edit
        // just made can be undone however large it is.
        let excess = self.undo.len().saturating_sub(MAX_UNDO_GROUPS);
        let mut drop = excess;
        let mut bytes = self.history_bytes;
        for g in &self.undo[..excess] {
            bytes -= g.bytes();
        }
        while bytes > MAX_HISTORY_BYTES && drop + 1 < self.undo.len() {
            bytes -= self.undo[drop].bytes();
            drop += 1;
        }
        if drop > 0 {
            self.undo.drain(..drop);
            self.history_bytes = bytes;
        }
        self.scroll_to_cursor();
    }

    /// Replace the whole document (e.g. after clang-format) as one undo step.
    pub fn replace_all_text(&mut self, text: &str) {
        let (line, col) = self.cursor_line_col();
        let end = self.rope.len_chars();
        self.replace(0, end, text, GroupKind::Other);
        self.set_cursor_line_col(line, col);
    }

    pub fn undo(&mut self) -> bool {
        let Some(g) = self.undo.pop() else {
            return false;
        };
        for e in g.edits.iter().rev() {
            let end = e.at + e.inserted.chars().count();
            self.apply(e.at, end, &e.removed);
        }
        self.cursor = g.cursor_before.min(self.rope.len_chars());
        self.anchor = None;
        self.redo.push(g);
        self.sealed = true;
        self.scroll_to_cursor();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(g) = self.redo.pop() else {
            return false;
        };
        for e in &g.edits {
            let end = e.at + e.removed.chars().count();
            self.apply(e.at, end, &e.inserted);
        }
        self.cursor = g.cursor_after.min(self.rope.len_chars());
        self.anchor = None;
        self.undo.push(g);
        self.sealed = true;
        self.scroll_to_cursor();
        true
    }

    // ---- typing ----------------------------------------------------------

    pub fn insert_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let (s, e) = self.selection().unwrap_or((self.cursor, self.cursor));
        let kind = if text.chars().count() == 1 {
            GroupKind::Typing
        } else {
            GroupKind::Other
        };
        self.replace(s, e, &text, kind);
    }

    fn indent_unit(&self) -> String {
        if self.insert_spaces {
            " ".repeat(self.tab_width.max(1))
        } else {
            "\t".into()
        }
    }

    pub fn insert_char(&mut self, c: char) {
        if c == '}' && self.selection().is_none() {
            let (line, col) = self.cursor_line_col();
            let text = self.line(line).to_string();
            let before: String = text.chars().take(col).collect();
            if !before.is_empty() && before.chars().all(|ch| ch == ' ' || ch == '\t') {
                // Dedent a lone closing brace by one level.
                let unit = self.indent_unit();
                let new_before = before
                    .strip_suffix(unit.as_str())
                    .unwrap_or(before.trim_end_matches(['\t']).trim_end_matches(' '));
                let start = self.rope.line_to_char(line);
                let replacement = format!("{new_before}}}");
                self.replace(start, start + col, &replacement, GroupKind::Other);
                return;
            }
        }
        self.insert_text(&c.to_string());
    }

    pub fn newline(&mut self) {
        let (line, col) = self.cursor_line_col();
        let text = self.line(line).to_string();
        let indent: String = text
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let before: String = text.chars().take(col).collect();
        let after: String = text.chars().skip(col).collect();
        let opens =
            self.language == Language::CLike && before.trim_end().ends_with(['{', '(', '[']);
        let closes = after.trim_start().starts_with(['}', ')', ']']);
        let unit = self.indent_unit();
        let (s, e) = self.selection().unwrap_or((self.cursor, self.cursor));
        if opens && closes {
            let ins = format!("\n{indent}{unit}\n{indent}");
            self.replace(s, e, &ins, GroupKind::Other);
            self.cursor -= indent.chars().count() + 1;
        } else if opens {
            self.replace(s, e, &format!("\n{indent}{unit}"), GroupKind::Other);
        } else {
            // Trim trailing whitespace left behind on the current line.
            self.replace(s, e, &format!("\n{indent}"), GroupKind::Other);
        }
        self.scroll_to_cursor();
    }

    pub fn tab(&mut self) {
        if let Some((s, e)) = self.selection() {
            let (l1, _) = self.line_col(s);
            let (l2, c2) = self.line_col(e);
            let last = if c2 == 0 && l2 > l1 { l2 - 1 } else { l2 };
            if l1 != last || (s == self.rope.line_to_char(l1) && e >= self.pos_of(l1, usize::MAX)) {
                self.indent_lines(l1, last, true);
                return;
            }
        }
        if self.insert_spaces {
            let (_, col) = self.cursor_line_col();
            let n = self.tab_width.max(1) - col % self.tab_width.max(1);
            self.insert_text(&" ".repeat(n));
        } else {
            self.insert_text("\t");
        }
    }

    pub fn backtab(&mut self) {
        let (l1, l2) = match self.selection() {
            Some((s, e)) => (self.line_col(s).0, self.line_col(e).0),
            None => {
                let l = self.cursor_line_col().0;
                (l, l)
            }
        };
        self.indent_lines(l1, l2, false);
    }

    fn indent_lines(&mut self, l1: usize, l2: usize, indent: bool) {
        let unit = self.indent_unit();
        let start = self.rope.line_to_char(l1);
        let end = self.pos_of(l2, usize::MAX);
        let mut out = Vec::new();
        for l in l1..=l2 {
            let t = self.line(l).to_string();
            if indent {
                out.push(if t.is_empty() {
                    t
                } else {
                    format!("{unit}{t}")
                });
            } else {
                let stripped = t
                    .strip_prefix(unit.as_str())
                    .or_else(|| t.strip_prefix('\t'))
                    .map(str::to_string)
                    .unwrap_or_else(|| t.trim_start_matches(' ').to_string());
                out.push(stripped);
            }
        }
        let joined = out.join("\n");
        self.replace(start, end, &joined, GroupKind::Other);
        self.anchor = Some(start);
        self.cursor = start + joined.chars().count();
    }

    pub fn toggle_comment(&mut self) {
        if self.language != Language::CLike {
            return;
        }
        let (l1, l2) = match self.selection() {
            Some((s, e)) => {
                let (a, _) = self.line_col(s);
                let (b, c) = self.line_col(e);
                (a, if c == 0 && b > a { b - 1 } else { b })
            }
            None => {
                let l = self.cursor_line_col().0;
                (l, l)
            }
        };
        let lines: Vec<String> = (l1..=l2).map(|l| self.line(l).to_string()).collect();
        let all_commented = lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .all(|l| l.trim_start().starts_with("//"));
        let out: Vec<String> = lines
            .iter()
            .map(|l| {
                if l.trim().is_empty() {
                    l.clone()
                } else if all_commented {
                    let ws = l.len() - l.trim_start().len();
                    let rest = &l[ws + 2..];
                    format!("{}{}", &l[..ws], rest.strip_prefix(' ').unwrap_or(rest))
                } else {
                    let ws = l.len() - l.trim_start().len();
                    format!("{}// {}", &l[..ws], &l[ws..])
                }
            })
            .collect();
        let start = self.rope.line_to_char(l1);
        let end = self.pos_of(l2, usize::MAX);
        let joined = out.join("\n");
        self.replace(start, end, &joined, GroupKind::Other);
    }

    pub fn backspace(&mut self) {
        if let Some((s, e)) = self.selection() {
            self.replace(s, e, "", GroupKind::Other);
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let (line, col) = self.cursor_line_col();
        let text = self.line(line);
        let before: String = text.chars().take(col).collect();
        let tw = self.tab_width.max(1);
        let n = if self.insert_spaces && col > 0 && before.chars().all(|c| c == ' ') {
            let r = col % tw;
            if r == 0 { tw.min(col) } else { r }
        } else {
            1
        };
        self.replace(self.cursor - n, self.cursor, "", GroupKind::Deleting);
    }

    pub fn delete(&mut self) {
        if let Some((s, e)) = self.selection() {
            self.replace(s, e, "", GroupKind::Other);
        } else if self.cursor < self.rope.len_chars() {
            self.replace(self.cursor, self.cursor + 1, "", GroupKind::Deleting);
        }
    }

    pub fn cut(&mut self) -> Option<String> {
        let t = self.selected_text().or_else(|| {
            // Whole line when nothing is selected.
            let (l, _) = self.cursor_line_col();
            let s = self.rope.line_to_char(l);
            let e = if l + 1 < self.rope.len_lines() {
                self.rope.line_to_char(l + 1)
            } else {
                self.rope.len_chars()
            };
            self.anchor = Some(s);
            self.cursor = e;
            self.selected_text()
        })?;
        if let Some((s, e)) = self.selection() {
            self.replace(s, e, "", GroupKind::Other);
        }
        Some(t)
    }

    // ---- movement --------------------------------------------------------

    fn begin_move(&mut self, select: bool) {
        if select {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
    }

    pub fn move_left(&mut self, select: bool, word: bool) {
        if !select && let Some((s, _)) = self.selection() {
            self.cursor = s;
            self.anchor = None;
            return;
        }
        self.begin_move(select);
        if word {
            self.cursor = self.word_boundary(false);
        } else {
            self.cursor = self.cursor.saturating_sub(1);
        }
        self.pref_col = None;
        self.scroll_to_cursor();
    }

    pub fn move_right(&mut self, select: bool, word: bool) {
        if !select && let Some((_, e)) = self.selection() {
            self.cursor = e;
            self.anchor = None;
            return;
        }
        self.begin_move(select);
        if word {
            self.cursor = self.word_boundary(true);
        } else {
            self.cursor = (self.cursor + 1).min(self.rope.len_chars());
        }
        self.pref_col = None;
        self.scroll_to_cursor();
    }

    fn word_boundary(&self, forward: bool) -> usize {
        let len = self.rope.len_chars();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let mut p = self.cursor;
        if forward {
            while p < len && !is_word(self.rope.char(p)) {
                p += 1;
            }
            while p < len && is_word(self.rope.char(p)) {
                p += 1;
            }
        } else {
            while p > 0 && !is_word(self.rope.char(p - 1)) {
                p -= 1;
            }
            while p > 0 && is_word(self.rope.char(p - 1)) {
                p -= 1;
            }
        }
        p
    }

    pub fn move_vertical(&mut self, delta: isize, select: bool) {
        self.begin_move(select);
        let (line, col) = self.cursor_line_col();
        let want = *self.pref_col.get_or_insert(col);
        let max = self.rope.len_lines().saturating_sub(1) as isize;
        let target = (line as isize + delta).clamp(0, max) as usize;
        self.cursor = self.pos_of(target, want);
        self.scroll_to_cursor();
    }

    pub fn page(&mut self, down: bool, select: bool) {
        let h = self.view_height.max(2) as isize - 1;
        self.move_vertical(if down { h } else { -h }, select);
    }

    pub fn home(&mut self, select: bool, doc: bool) {
        self.begin_move(select);
        self.pref_col = None;
        if doc {
            self.cursor = 0;
        } else {
            let (line, col) = self.cursor_line_col();
            let indent = self
                .line(line)
                .chars()
                .take_while(|c| c.is_whitespace())
                .count();
            let target = if col == indent { 0 } else { indent };
            self.cursor = self.rope.line_to_char(line) + target;
        }
        self.scroll_to_cursor();
    }

    pub fn end(&mut self, select: bool, doc: bool) {
        self.begin_move(select);
        self.pref_col = None;
        self.cursor = if doc {
            self.rope.len_chars()
        } else {
            let line = self.cursor_line_col().0;
            self.pos_of(line, usize::MAX)
        };
        self.scroll_to_cursor();
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.rope.len_chars();
    }

    pub fn clear_selection(&mut self) {
        self.anchor = None;
    }

    /// Keep the cursor inside the visible area.
    pub fn scroll_to_cursor(&mut self) {
        let (line, _) = self.cursor_line_col();
        let h = self.view_height.max(1);
        if line < self.scroll_top {
            self.scroll_top = line;
        } else if line >= self.scroll_top + h {
            self.scroll_top = line + 1 - h;
        }
    }

    pub fn goto_line(&mut self, line_1based: usize) {
        let l = line_1based.saturating_sub(1);
        self.set_cursor_line_col(l, 0);
        let indent = self
            .line(self.cursor_line_col().0)
            .chars()
            .take_while(|c| c.is_whitespace())
            .count();
        self.cursor += indent;
        let h = self.view_height.max(1);
        self.scroll_top = l.saturating_sub(h / 3);
    }

    // ---- find / replace --------------------------------------------------

    fn find_from(&self, query: &str, from: usize, forward: bool, case: bool) -> Option<usize> {
        if query.is_empty() {
            return None;
        }
        let hay = self.rope.to_string();
        let (hay, q) = if case {
            (hay, query.to_string())
        } else {
            (hay.to_lowercase(), query.to_lowercase())
        };
        // Lowercasing can change byte lengths for some scripts; work in chars.
        let hay_chars: Vec<char> = hay.chars().collect();
        let q_chars: Vec<char> = q.chars().collect();
        let n = q_chars.len();
        if n == 0 || hay_chars.len() < n {
            return None;
        }
        let last = hay_chars.len() - n;
        let matches_at = |i: usize| hay_chars[i..i + n] == q_chars[..];
        if forward {
            (from.min(last + 1)..=last)
                .chain(0..from.min(last + 1))
                .find(|&i| matches_at(i))
        } else {
            let start = from.min(last + 1);
            (0..start)
                .rev()
                .chain((start..=last).rev())
                .find(|&i| matches_at(i))
        }
    }

    /// Select the next (or previous) match. Returns false when none.
    pub fn find_next(&mut self, forward: bool) -> bool {
        let Some(fs) = &self.find else { return false };
        let (q, case) = (fs.query.clone(), fs.case_sensitive);
        let from = if forward {
            self.selection().map_or(self.cursor, |(_, e)| e)
        } else {
            self.selection().map_or(self.cursor, |(s, _)| s)
        };
        match self.find_from(&q, from, forward, case) {
            Some(p) => {
                self.anchor = Some(p);
                self.cursor = p + q.chars().count();
                self.scroll_to_cursor();
                if let Some(f) = &mut self.find {
                    f.message = None;
                }
                true
            }
            None => {
                if let Some(f) = &mut self.find {
                    f.message = Some("no matches".into());
                }
                false
            }
        }
    }

    pub fn replace_current(&mut self) -> bool {
        let Some(fs) = self.find.clone() else {
            return false;
        };
        let sel_matches = self.selected_text().is_some_and(|t| {
            if fs.case_sensitive {
                t == fs.query
            } else {
                t.to_lowercase() == fs.query.to_lowercase()
            }
        });
        if sel_matches && let Some((s, e)) = self.selection() {
            self.replace(s, e, &fs.replacement, GroupKind::Other);
        }
        self.find_next(true)
    }

    /// Replace every match as a single undo step. Returns the count.
    pub fn replace_all(&mut self) -> usize {
        let Some(fs) = self.find.clone() else {
            return 0;
        };
        if fs.query.is_empty() {
            return 0;
        }
        let text = self.rope.to_string();
        let (count, out) = if fs.case_sensitive {
            (
                text.matches(&fs.query).count(),
                text.replace(&fs.query, &fs.replacement),
            )
        } else {
            replace_case_insensitive(&text, &fs.query, &fs.replacement)
        };
        if count > 0 {
            self.replace_all_text(&out);
        }
        count
    }

    // ---- highlighting ----------------------------------------------------

    /// Tokens for line `i`, using (and extending) the lexer-state cache.
    pub fn tokens(&mut self, i: usize) -> Vec<Token> {
        if self.language != Language::CLike || i >= self.rope.len_lines() {
            return Vec::new();
        }
        while self.lex_cache.len() <= i {
            let l = self.lex_cache.len() - 1;
            let st = self.lex_cache[l].clone();
            let (_, next) = tokenize_line(&self.line(l), &st);
            self.lex_cache.push(next);
        }
        let st = self.lex_cache[i].clone();
        tokenize_line(&self.line(i), &st).0
    }

    // ---- persistence -----------------------------------------------------

    /// Save atomically to `path` (or the current path). Keeps CRLF endings.
    pub fn save(&mut self, path: Option<&Path>) -> Result<PathBuf, String> {
        if self.read_only {
            return Err("file contains invalid UTF-8 and was opened read-only".into());
        }
        let target = path
            .map(Path::to_path_buf)
            .or_else(|| self.path.clone())
            .ok_or("no file name")?;
        let mut text = self.rope.to_string();
        if self.crlf {
            text = text.replace('\n', "\r\n");
        }
        // Write through a symlink instead of replacing it with a plain file.
        let real = std::fs::canonicalize(&target).unwrap_or_else(|_| target.clone());
        let dir = real
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let name = real
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tmp = dir.join(format!(".{name}.lowlvl-tmp"));
        let write = || -> std::io::Result<()> {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            // an executable script stays executable
            if let Ok(meta) = std::fs::metadata(&real) {
                f.set_permissions(meta.permissions())?;
            }
            f.sync_all()?;
            std::fs::rename(&tmp, &real)
        };
        write().map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", target.display())
        })?;
        self.saved_state = self.state_id();
        self.sealed = true;
        if self.path.as_deref() != Some(target.as_path()) {
            self.language = Language::for_path(Some(&target));
            self.lex_cache.truncate(1);
            self.path = Some(target.clone());
            self.is_example_preview = false;
            self.example_run = None;
        }
        Ok(target)
    }
}

fn replace_case_insensitive(text: &str, q: &str, rep: &str) -> (usize, String) {
    let chars: Vec<char> = text.chars().collect();
    let ql: Vec<char> = q.chars().flat_map(char::to_lowercase).collect();
    let n = q.chars().count();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut count = 0;
    while i < chars.len() {
        if i + n <= chars.len() {
            let window: Vec<char> = chars[i..i + n]
                .iter()
                .flat_map(|c| c.to_lowercase())
                .collect();
            if window == ql {
                out.push_str(rep);
                i += n;
                count += 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    (count, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn saving_keeps_the_symlink_and_the_file_mode() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.sh");
        let link = dir.path().join("link.sh");
        std::fs::write(&real, "old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o750)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut e = Editor::from_text(Some(link.clone()), "new");
        assert_eq!(e.save(None).unwrap(), link);
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o750);
    }

    fn ed(t: &str) -> Editor {
        Editor::from_text(Some("/t/a.cpp".into()), t)
    }

    #[test]
    fn undo_history_keeps_a_bounded_number_of_steps() {
        let mut e = ed("");
        for i in 0..MAX_UNDO_GROUPS + 50 {
            e.replace_all_text(&format!("v{i}"));
        }
        assert_eq!(e.undo.len(), MAX_UNDO_GROUPS);
        assert_eq!(
            e.history_bytes,
            e.undo.iter().map(EditGroup::bytes).sum::<usize>()
        );
        let mut steps = 0;
        while e.undo() {
            steps += 1;
        }
        assert_eq!(steps, MAX_UNDO_GROUPS);
        assert_eq!(
            e.text(),
            "v49",
            "the oldest kept step restores its own text"
        );
    }

    #[test]
    fn undo_history_stays_under_the_byte_budget() {
        let big = "x".repeat(MAX_HISTORY_BYTES / 8);
        let mut e = ed("");
        for i in 0..20 {
            e.replace_all_text(&format!("{i}{big}"));
            assert!(
                e.history_bytes <= MAX_HISTORY_BYTES,
                "step {i}: {} bytes",
                e.history_bytes
            );
            assert!(!e.undo.is_empty(), "the newest step is always undoable");
        }
        assert!(e.undo.len() < 20);
        // Undo then a new edit drops the redo history and its bytes.
        e.undo();
        assert!(!e.redo.is_empty());
        e.replace_all_text("small");
        assert!(e.redo.is_empty());
        let held: usize = e.undo.iter().chain(&e.redo).map(EditGroup::bytes).sum();
        assert_eq!(e.history_bytes, held);
    }

    #[test]
    fn a_single_huge_edit_stays_undoable() {
        let huge = "y".repeat(MAX_HISTORY_BYTES + 1);
        let mut e = ed("a");
        e.replace_all_text(&huge);
        assert_eq!(e.undo.len(), 1);
        assert!(e.undo());
        assert_eq!(e.text(), "a");
    }

    #[test]
    fn typing_groups_into_one_undo() {
        let mut e = ed("");
        for c in "hello".chars() {
            e.insert_char(c);
        }
        e.insert_char(' ');
        for c in "world".chars() {
            e.insert_char(c);
        }
        assert_eq!(e.text(), "hello world");
        assert!(e.is_dirty());
        e.undo();
        assert_eq!(e.text(), "hello");
        e.undo();
        assert_eq!(e.text(), "");
        assert!(!e.is_dirty());
        e.redo();
        e.redo();
        assert_eq!(e.text(), "hello world");
    }

    #[test]
    fn auto_indent_and_brace_pair() {
        let mut e = ed("void loop() {}");
        e.set_cursor_line_col(0, 13);
        e.newline();
        assert_eq!(e.text(), "void loop() {\n  \n}");
        assert_eq!(e.cursor_line_col(), (1, 2));
        e.insert_text("x;");
        e.newline();
        e.insert_char('}');
        assert_eq!(e.line(2), "}");
    }

    #[test]
    fn backspace_removes_soft_tab() {
        let mut e = ed("    x");
        e.set_cursor_line_col(0, 4);
        e.backspace();
        assert_eq!(e.text(), "  x");
    }

    #[test]
    fn indent_and_comment_lines() {
        let mut e = ed("a\nb\nc");
        e.select_all();
        e.tab();
        assert_eq!(e.text(), "  a\n  b\n  c");
        e.backtab();
        assert_eq!(e.text(), "a\nb\nc");
        e.select_all();
        e.toggle_comment();
        assert_eq!(e.text(), "// a\n// b\n// c");
        e.select_all();
        e.toggle_comment();
        assert_eq!(e.text(), "a\nb\nc");
    }

    #[test]
    fn movement_and_selection() {
        let mut e = ed("foo bar_baz qux\nsecond");
        e.move_right(false, true);
        assert_eq!(e.cursor(), 3);
        e.move_right(true, true);
        assert_eq!(e.selected_text().as_deref(), Some(" bar_baz"));
        e.move_vertical(1, false);
        assert_eq!(e.cursor_line_col(), (1, 6));
        e.home(false, false);
        assert_eq!(e.cursor_line_col(), (1, 0));
        e.end(false, true);
        assert_eq!(e.cursor(), e.rope().len_chars());
        let mut u = ed("héllo wörld");
        u.end(false, false);
        u.move_left(false, true);
        assert_eq!(u.cursor_line_col(), (0, 6));
    }

    #[test]
    fn find_and_replace() {
        let mut e = ed("Led led LED");
        e.find = Some(FindState {
            query: "led".into(),
            replacement: "pin".into(),
            ..Default::default()
        });
        assert!(e.find_next(true));
        assert_eq!(e.selection(), Some((0, 3)));
        assert!(e.find_next(true));
        assert_eq!(e.selection(), Some((4, 7)));
        assert_eq!(e.replace_all(), 3);
        assert_eq!(e.text(), "pin pin pin");
        e.undo();
        assert_eq!(e.text(), "Led led LED");
        e.find.as_mut().unwrap().query = "zzz".into();
        assert!(!e.find_next(true));
    }

    #[test]
    fn cut_line_and_paste() {
        let mut e = ed("one\ntwo\nthree");
        e.set_cursor_line_col(1, 1);
        let t = e.cut().unwrap();
        assert_eq!(t, "two\n");
        assert_eq!(e.text(), "one\nthree");
        e.insert_text(&t);
        assert_eq!(e.text(), "one\ntwo\nthree");
    }

    #[test]
    fn highlight_cache_tracks_block_comments() {
        let mut e = ed("/* a\nb */ int x;\nint y;");
        assert_eq!(e.tokens(1)[0].kind, lowlvl_core::lex::TokenKind::Comment);
        e.set_cursor_line_col(0, 0);
        e.delete();
        e.delete();
        // no longer a comment
        assert_ne!(e.tokens(1)[0].kind, lowlvl_core::lex::TokenKind::Comment);
    }

    #[test]
    fn save_keeps_crlf_and_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.ino");
        std::fs::write(&p, "a\r\nb\r\n").unwrap();
        let mut e = Editor::open(&p).unwrap();
        assert_eq!(e.text(), "a\nb\n");
        e.end(false, true);
        e.insert_text("c");
        e.save(None).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "a\r\nb\r\nc");
        assert!(!e.is_dirty());
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn invalid_utf8_is_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("bin.c");
        std::fs::write(&p, [0x66, 0xff, 0x6f]).unwrap();
        let mut e = Editor::open(&p).unwrap();
        assert!(e.read_only);
        e.insert_text("x");
        assert!(!e.is_dirty());
        assert!(e.save(None).is_err());
    }
}
