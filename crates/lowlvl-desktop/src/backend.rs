// SPDX-License-Identifier: Apache-2.0
//! `SoftbufferBackend`: a Ratatui backend whose "terminal" is a cell grid
//! shared with the window thread. The app thread draws exactly as it does in
//! a terminal; `flush` hands the frame over and wakes the window, which paints
//! only the cells that changed into its CPU framebuffer.

use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::{Position, Rect, Size};
use std::io;
use std::sync::{Arc, Mutex};

/// The latest frame, as the app drew it.
pub struct Screen {
    pub buffer: Buffer,
    pub cursor: Option<(u16, u16)>,
    /// Bumped on every flush.
    pub frame: u64,
}

pub struct Shared {
    pub screen: Mutex<Screen>,
    /// Grid size in cells and the window size in pixels.
    pub size: Mutex<(Size, Size)>,
    notify: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn new(cols: u16, rows: u16, notify: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            screen: Mutex::new(Screen {
                buffer: Buffer::empty(Rect::new(0, 0, cols, rows)),
                cursor: None,
                frame: 0,
            }),
            size: Mutex::new((Size::new(cols, rows), Size::new(0, 0))),
            notify: Box::new(notify),
        })
    }
    pub fn set_size(&self, cells: Size, pixels: Size) {
        if let Ok(mut s) = self.size.lock() {
            *s = (cells, pixels);
        }
    }
    pub fn cells(&self) -> Size {
        self.size.lock().map_or(Size::new(80, 24), |s| s.0)
    }
}

pub struct SoftbufferBackend {
    shared: Arc<Shared>,
    cursor: Position,
    visible: bool,
}

impl SoftbufferBackend {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            cursor: Position::ORIGIN,
            visible: false,
        }
    }
    fn screen(&self) -> io::Result<std::sync::MutexGuard<'_, Screen>> {
        self.shared
            .screen
            .lock()
            .map_err(|_| io::Error::other("screen lock poisoned"))
    }
    fn clear_where(&mut self, keep: impl Fn(u16, u16) -> bool) -> io::Result<()> {
        let mut s = self.screen()?;
        let area = s.buffer.area;
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                if !keep(x, y) {
                    s.buffer[(x, y)].reset();
                }
            }
        }
        Ok(())
    }
}

impl Backend for SoftbufferBackend {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let size = self.shared.cells();
        let mut s = self.screen()?;
        if s.buffer.area.width != size.width || s.buffer.area.height != size.height {
            s.buffer.resize(Rect::new(0, 0, size.width, size.height));
        }
        let area = s.buffer.area;
        for (x, y, cell) in content {
            if x < area.width && y < area.height {
                s.buffer[(x, y)] = cell.clone();
            }
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.visible = false;
        Ok(())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.visible = true;
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.cursor = position.into();
        Ok(())
    }

    fn clear(&mut self) -> io::Result<()> {
        self.clear_where(|_, _| false)
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        let Position { x: cx, y: cy } = self.cursor;
        match clear_type {
            ClearType::All => self.clear(),
            ClearType::AfterCursor => self.clear_where(|x, y| y < cy || (y == cy && x < cx)),
            ClearType::BeforeCursor => self.clear_where(|x, y| y > cy || (y == cy && x > cx)),
            ClearType::CurrentLine => self.clear_where(|_, y| y != cy),
            ClearType::UntilNewLine => self.clear_where(|x, y| y != cy || x < cx),
        }
    }

    fn size(&self) -> io::Result<Size> {
        Ok(self.shared.cells())
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        let (columns_rows, pixels) = self
            .shared
            .size
            .lock()
            .map(|s| *s)
            .map_err(|_| io::Error::other("size lock poisoned"))?;
        Ok(WindowSize {
            columns_rows,
            pixels,
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        {
            let mut s = self.screen()?;
            s.cursor = self.visible.then_some((self.cursor.x, self.cursor.y));
            s.frame += 1;
        }
        (self.shared.notify)();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::widgets::Paragraph;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn frames_land_in_the_shared_grid_and_wake_the_window() {
        let woke = Arc::new(AtomicUsize::new(0));
        let w = woke.clone();
        let shared = Shared::new(20, 4, move || {
            w.fetch_add(1, Ordering::SeqCst);
        });
        let mut t = Terminal::new(SoftbufferBackend::new(shared.clone())).unwrap();
        t.draw(|f| f.render_widget(Paragraph::new("hello ⣿ │"), f.area()))
            .unwrap();
        let s = shared.screen.lock().unwrap();
        assert_eq!(s.buffer[(0, 0)].symbol(), "h");
        assert_eq!(s.buffer[(6, 0)].symbol(), "⣿");
        assert_eq!(s.frame, 1);
        drop(s);
        assert_eq!(woke.load(Ordering::SeqCst), 1);
        // A window resize is picked up by Terminal's autoresize on the next draw.
        shared.set_size(Size::new(30, 6), Size::new(300, 120));
        t.draw(|f| f.render_widget(Paragraph::new("x"), f.area()))
            .unwrap();
        let s = shared.screen.lock().unwrap();
        assert_eq!(s.buffer.area, Rect::new(0, 0, 30, 6));
        assert_eq!(s.buffer[(0, 0)].symbol(), "x");
    }
}
