//! The ytcut interface in a web page. The app and its drawing are the real
//! ones from the ytcut crate; this crate only adds the world around them:
//! a folder in memory, pretend downloads, generated music and the page.

pub mod sim;
pub mod synth;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::start;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Widget, Wrap};
use ytcut::app::{self, App, Init, Msg, SavedState};
use ytcut::keys::{Key, KeyPress};
use ytcut::ui::{self, theme};

use sim::{Leave, World};

/// The app, the world around it, and whether it has been left.
pub struct Core {
    pub app: App,
    pub world: World,
    /// Set after `q`: the page shows a shell prompt instead.
    pub left: Option<Leave>,
    seed: u64,
    /// Something changed on screen since the last drawing.
    pub dirty: bool,
}

impl Core {
    pub fn new(width: u16, height: u16, seed: u64, now: f64) -> Core {
        let mut core = Core {
            app: new_app(width, height, seed),
            world: World::new(),
            left: None,
            seed,
            dirty: true,
        };
        core.begin(now);
        core
    }

    fn begin(&mut self, now: f64) {
        let fx = self.app.start();
        let msgs = self.world.run(fx, now);
        // There are no helper programs to fetch here.
        self.send_all(msgs, now);
        self.send(Msg::ToolsReady, now);
    }

    /// Give the app a message and carry out what follows from it.
    pub fn send(&mut self, msg: Msg, now: f64) {
        if self.left.is_some() {
            return;
        }
        let mut queue = vec![msg];
        while !queue.is_empty() {
            let mut next = Vec::new();
            for m in queue {
                let fx = app::update(&mut self.app, m);
                next.extend(self.world.run(fx, now));
            }
            queue = next;
        }
        if self.app.dirty {
            self.dirty = true;
        }
        if let Some(leave) = self.world.leave.take() {
            self.left = Some(leave);
            self.dirty = true;
        }
    }

    fn send_all(&mut self, msgs: Vec<Msg>, now: f64) {
        for m in msgs {
            self.send(m, now);
        }
    }

    /// A key. After leaving, Enter starts the program again.
    pub fn key(&mut self, k: KeyPress, now: f64) {
        if self.left.is_some() {
            if k.key == Key::Enter {
                self.restart(now);
            }
            return;
        }
        self.send(Msg::Key(k), now);
    }

    /// The clock: messages that were waiting, then a tick.
    pub fn tick(&mut self, now: f64) {
        let due = self.world.due(now);
        self.send_all(due, now);
        self.send(Msg::Tick(now), now);
    }

    pub fn resize(&mut self, width: u16, height: u16, now: f64) {
        if (width, height) != (self.app.width, self.app.height) {
            self.send(Msg::Resize(width, height), now);
            self.dirty = true;
        }
    }

    /// Start again after `q`, with the folder as it was left.
    fn restart(&mut self, now: f64) {
        let (w, h) = (self.app.width, self.app.height);
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.app = new_app(w, h, self.seed);
        self.left = None;
        self.world.leave = None;
        self.dirty = true;
        self.begin(now);
    }

    /// Draw the screen into `buf`.
    pub fn draw(&mut self, buf: &mut Buffer) {
        let area = buf.area;
        match self.left {
            None => ui::draw(&self.app, buf, area),
            Some(how) => shell(how, buf, area),
        }
        self.app.dirty = false;
        self.dirty = false;
    }
}

fn new_app(width: u16, height: u16, seed: u64) -> App {
    App::new(Init {
        settings: sim::settings(),
        state: SavedState::default(),
        handover: None,
        seed,
        no_color: false,
        width,
        height,
    })
}

/// What the terminal shows after ytcut has ended.
fn shell(how: Leave, buf: &mut Buffer, area: Rect) {
    let text = Style::new().fg(theme::TEXT).bg(theme::BG);
    let muted = Style::new().fg(theme::MUTED).bg(theme::BG);
    buf.set_style(area, text);
    let mut lines = vec![Line::styled("~ $ ytcut", text)];
    if how == Leave::Detach {
        lines.push(Line::styled(
            "In a terminal the music would keep playing in the background. \
             A web page cannot do that, so it stopped.",
            muted,
        ));
    }
    lines.push(Line::styled("~ $ ", text));
    lines.push(Line::raw(""));
    lines.push(Line::styled("Press Enter to start again.", text));
    let inner = Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(1),
    };
    Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .render(inner, buf);
}

/// The text of a drawn screen, one line per row, as the snapshot tests
/// store it.
pub fn text_of(buf: &Buffer) -> String {
    let area = buf.area;
    let mut out = String::new();
    for y in 0..area.height {
        let mut line = String::new();
        let mut skip = 0;
        for x in 0..area.width {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let s = buf[(x, y)].symbol();
            line.push_str(s);
            skip = symbol_width(s).saturating_sub(1);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// Columns a cell's symbol takes.
pub fn symbol_width(s: &str) -> usize {
    use ratatui::text::Span;
    Span::raw(s).width()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn screen(core: &mut Core) -> String {
        let mut buf = Buffer::empty(Rect::new(0, 0, core.app.width, core.app.height));
        core.draw(&mut buf);
        text_of(&buf)
    }

    /// The first screen of the demo is the snapshot `demo` of the native
    /// tests, so that the page and the program cannot drift apart.
    #[test]
    fn the_first_screen_is_the_native_snapshot() {
        for (w, h) in [(60, 16), (80, 24), (100, 30), (200, 50)] {
            let mut core = Core::new(w, h, 7, 0.0);
            let snap = std::fs::read_to_string(format!(
                "{}/../src/ui/snapshots/ytcut__ui__tests__snapshot__demo_{w}x{h}.snap",
                env!("CARGO_MANIFEST_DIR")
            ))
            .expect("the native snapshot of the demo");
            let body = snap.splitn(3, "---\n").nth(2).expect("a snapshot body");
            assert_eq!(screen(&mut core).trim_end(), body.trim_end(), "{w}x{h}");
        }
    }

    #[test]
    fn q_leaves_and_enter_starts_again_with_the_same_folder() {
        let mut core = Core::new(100, 30, 7, 0.0);
        let first = core.world.listing()[0].clone();
        core.world.run(vec![app::Effect::DeleteFile(first)], 0.0);
        core.key(KeyPress::ch('q'), 1.0);
        assert_eq!(core.left, Some(Leave::Quit));
        assert!(screen(&mut core).contains("Press Enter to start again."));
        core.key(KeyPress::ch('x'), 2.0);
        assert!(core.left.is_some());
        core.key(KeyPress::plain(Key::Enter), 2.0);
        assert!(core.left.is_none());
        assert_eq!(core.app.songs.len(), 11);
    }

    #[test]
    fn x_plays_a_song_with_sound() {
        let mut core = Core::new(100, 30, 7, 0.0);
        core.world.sounds.clear();
        core.key(KeyPress::ch('x'), 1.0);
        assert!(core.app.playing);
        assert!(core
            .world
            .sounds
            .iter()
            .any(|s| matches!(s, sim::Sound::Play { .. })));
    }
}
