//! The page: drawing with ratzilla's DomBackend, keys and taps, the clock,
//! and sound through Web Audio. Everything else happens in `Core`.

use std::cell::RefCell;
use std::path::PathBuf;

use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};
use ratzilla::DomBackend;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState, AudioScheduledSourceNode,
    Document, Element, GainNode, HtmlElement, HtmlInputElement, KeyboardEvent,
};
use ytcut::app::{Mouse, MouseKind, Msg, Overlay};
use ytcut::keys::{Key, KeyPress};

use crate::sim::{File, Sound};
use crate::synth::{self, PIECES};
use crate::Core;

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

/// Call `f` with the page, unless it is already in use.
fn with<R>(f: impl FnOnce(&mut Page) -> R) -> Option<R> {
    PAGE.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

const TICK_MS: i32 = 250;
/// A link the phone's Add button fills in, as if pasted.
const SAMPLE_LINK: &str = "https://youtu.be/sample-song";

struct Page {
    core: Core,
    term: Option<Terminal<DomBackend>>,
    audio: Audio,
    /// performance.now() at the start, in milliseconds.
    t0: f64,
    doc: Document,
    screen: HtmlElement,
    /// A size asked for in the address, such as ?size=100x30, for tests.
    forced: Option<(u16, u16)>,
    hidden: bool,
    in_view: bool,
    notice: String,
}

impl Page {
    fn now(&self) -> f64 {
        (performance_now() - self.t0) / 1000.0
    }

    /// Build the terminal for the container's present size.
    fn build(&mut self) {
        self.term = None;
        self.screen.set_inner_html("");
        let mut backend = match DomBackend::new_by_id("screen") {
            Ok(b) => b,
            Err(e) => {
                web_sys::console::warn_1(&format!("ytcut demo: {e}").into());
                return;
            }
        };
        // The grid the backend measured in its container.
        let measured = ratatui::backend::Backend::window_size(&mut backend)
            .map(|s| (s.columns_rows.width, s.columns_rows.height))
            .unwrap_or((80, 24));
        let (w, h) = self.forced.unwrap_or(measured);
        let (w, h) = (w.max(20), h.max(8));
        let term = Terminal::with_options(
            backend,
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, w, h)),
            },
        );
        match term {
            Ok(t) => self.term = Some(t),
            Err(e) => web_sys::console::warn_1(&format!("ytcut demo: {e}").into()),
        }
        let now = self.now();
        self.core.resize(w, h, now);
        self.core.dirty = true;
    }

    /// Carry out what the world asked of the sound, then draw.
    fn settle(&mut self) {
        let now = self.now();
        for s in std::mem::take(&mut self.core.world.sounds) {
            let msgs = self.audio.run(s, &mut self.core);
            for m in msgs {
                self.core.send(m, now);
            }
        }
        // Sound commands caused by those messages.
        if !self.core.world.sounds.is_empty() {
            return self.settle();
        }
        self.announce();
        self.paint();
    }

    fn paint(&mut self) {
        if self.hidden || !self.in_view || !self.core.dirty {
            return;
        }
        let Some(term) = self.term.as_mut() else {
            return;
        };
        let core = &mut self.core;
        if let Err(e) = term.draw(|f| core.draw(f.buffer_mut())) {
            web_sys::console::warn_1(&format!("ytcut demo: {e}").into());
        }
    }

    /// Notices also go to a live region, for screen readers.
    fn announce(&mut self) {
        let text = self
            .core
            .app
            .notice
            .as_ref()
            .map(|n| n.text.clone())
            .unwrap_or_default();
        if text != self.notice {
            self.notice = text.clone();
            if !text.is_empty() {
                if let Some(live) = self.doc.get_element_by_id("demo-live") {
                    live.set_text_content(Some(&text));
                }
            }
        }
    }

    fn tick(&mut self) {
        let now = self.now();
        if let Some(p) = self.audio.position() {
            self.core.send(Msg::Position(p), now);
        }
        self.core.tick(now);
        self.settle();
    }

    /// A key from the visitor.
    fn key(&mut self, k: KeyPress) {
        let now = self.now();
        self.core.key(k, now);
        self.settle();
    }

    /// Nothing is open: Esc would do nothing in the program.
    fn nothing_open(&self) -> bool {
        let app = &self.core.app;
        self.core.left.is_none()
            && matches!(app.overlay, Overlay::None)
            && app.search.text.is_empty()
            && !app.show_next
    }

    fn cell_at(&self, x: f64, y: f64) -> Option<(u16, u16)> {
        self.term.as_ref()?;
        let area = Rect::new(0, 0, self.core.app.width, self.core.app.height);
        let grid = self.screen.first_element_child()?;
        let r = grid.get_bounding_client_rect();
        if r.width() <= 0.0 || r.height() <= 0.0 {
            return None;
        }
        let col = ((x - r.left()) / r.width() * area.width as f64).floor();
        let row = ((y - r.top()) / r.height() * area.height as f64).floor();
        (col >= 0.0 && row >= 0.0 && col < area.width as f64 && row < area.height as f64)
            .then_some((col as u16, row as u16))
    }
}

/// Sound through Web Audio: one looping source per song, with its fades
/// and the volume as gain.
struct Audio {
    ctx: Option<AudioContext>,
    failed: bool,
    master: Option<GainNode>,
    buffers: Vec<Option<AudioBuffer>>,
    playing: Option<Playing>,
    volume: f32,
    /// Counts sources, so that a source we stopped is not taken for one
    /// that reached its end.
    generation: u32,
}

struct Playing {
    source: AudioBufferSourceNode,
    path: PathBuf,
    file: File,
    /// Context time at which the song's position was 0.
    zero: f64,
    until: Option<f64>,
}

impl Audio {
    fn new() -> Audio {
        Audio {
            ctx: None,
            failed: false,
            master: None,
            buffers: (0..PIECES).map(|_| None).collect(),
            playing: None,
            volume: 0.7,
            generation: 0,
        }
    }

    /// The audio context, made on the first press so that the page makes
    /// no sound on its own.
    fn context(&mut self) -> Option<AudioContext> {
        if self.ctx.is_none() && !self.failed {
            match AudioContext::new() {
                Ok(ctx) => {
                    let master = ctx.create_gain().ok();
                    if let Some(m) = &master {
                        m.gain().set_value(self.volume);
                        let _ = m.connect_with_audio_node(&ctx.destination());
                    }
                    self.master = master;
                    self.ctx = Some(ctx);
                }
                Err(_) => self.failed = true,
            }
        }
        self.ctx.clone()
    }

    fn buffer(&mut self, ctx: &AudioContext, core: &mut Core, n: usize) -> Option<AudioBuffer> {
        if self.buffers[n].is_none() {
            let piece = core.world.piece(n);
            let buf = ctx
                .create_buffer(1, piece.samples.len() as u32, synth::RATE as f32)
                .ok()?;
            buf.copy_to_channel(&piece.samples, 0).ok()?;
            self.buffers[n] = Some(buf);
        }
        self.buffers[n].clone()
    }

    fn stop_source(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(p) = self.playing.take() {
            let _ = AudioScheduledSourceNode::stop(&p.source);
        }
    }

    fn position(&self) -> Option<f64> {
        let p = self.playing.as_ref()?;
        let ctx = self.ctx.as_ref()?;
        if ctx.state() != AudioContextState::Running {
            return None;
        }
        Some((ctx.current_time() - p.zero).clamp(0.0, p.file.len))
    }

    fn run(&mut self, s: Sound, core: &mut Core) -> Vec<Msg> {
        match s {
            Sound::Play {
                path,
                file,
                from,
                until,
            } => self.play(path, file, from, until, core),
            Sound::Pause => {
                if let Some(ctx) = &self.ctx {
                    let _ = ctx.suspend();
                }
                Vec::new()
            }
            Sound::Resume => {
                if let Some(ctx) = &self.ctx {
                    let _ = ctx.resume();
                }
                Vec::new()
            }
            Sound::Stop => {
                self.stop_source();
                Vec::new()
            }
            Sound::Seek(t) => {
                if let Some(p) = self.playing.take() {
                    let (path, file, until) = (p.path.clone(), p.file.clone(), p.until);
                    self.playing = Some(p);
                    let state = self.ctx.as_ref().map(|c| c.state());
                    let mut out = self.start(path, file, t, until, core);
                    // A seek while paused stays paused.
                    if state == Some(AudioContextState::Suspended) {
                        if let Some(ctx) = &self.ctx {
                            let _ = ctx.suspend();
                        }
                    }
                    out.retain(|m| !matches!(m, Msg::Started { .. }));
                    out.push(Msg::Position(t));
                    out
                } else {
                    vec![Msg::Position(t)]
                }
            }
            Sound::Volume(v) => {
                self.volume = v;
                if let Some(m) = &self.master {
                    m.gain().set_value(v);
                }
                Vec::new()
            }
        }
    }

    fn play(
        &mut self,
        path: PathBuf,
        file: File,
        from: f64,
        until: Option<f64>,
        core: &mut Core,
    ) -> Vec<Msg> {
        let out = self.start(path, file, from, until, core);
        if let Some(ctx) = &self.ctx {
            let _ = ctx.resume();
        }
        out
    }

    fn start(
        &mut self,
        path: PathBuf,
        file: File,
        from: f64,
        until: Option<f64>,
        core: &mut Core,
    ) -> Vec<Msg> {
        self.stop_source();
        let Some(ctx) = self.context() else {
            return vec![Msg::NoDevice(
                "This browser cannot play sound here, so the demo is silent.".into(),
            )];
        };
        let Some(buffer) = self.buffer(&ctx, core, file.piece) else {
            return vec![Msg::PlayFailed {
                path,
                reason: "the browser could not make its sound".into(),
            }];
        };
        let made = (|| -> Result<(AudioBufferSourceNode, f64), JsValue> {
            let source = ctx.create_buffer_source()?;
            source.set_buffer(Some(&buffer));
            source.set_loop(true);
            let env = ctx.create_gain()?;
            source.connect_with_audio_node(&env)?;
            if let Some(m) = &self.master {
                env.connect_with_audio_node(m)?;
            }
            let t0 = ctx.current_time();
            let len = file.len;
            let end = until.unwrap_or(len).min(len).max(from);
            let g = env.gain();
            g.set_value_at_time(file.fades.gain(from, len) as f32, t0)?;
            if from < file.fades.fade_in {
                g.linear_ramp_to_value_at_time(
                    file.fades.gain(file.fades.fade_in, len) as f32,
                    t0 + file.fades.fade_in - from,
                )?;
            }
            let fade_from = (len - file.fades.fade_out).max(from);
            if fade_from < end {
                g.set_value_at_time(
                    file.fades.gain(fade_from, len) as f32,
                    t0 + fade_from - from,
                )?;
                g.linear_ramp_to_value_at_time(file.fades.gain(end, len) as f32, t0 + end - from)?;
            }
            let offset = (file.offset + from).rem_euclid(buffer.duration());
            source.start_with_when_and_grain_offset(t0, offset)?;
            AudioScheduledSourceNode::stop_with_when(&source, t0 + end - from)?;
            Ok((source, t0 - from))
        })();
        let (source, zero) = match made {
            Ok(v) => v,
            Err(_) => {
                return vec![Msg::PlayFailed {
                    path,
                    reason: "the browser could not play it".into(),
                }]
            }
        };
        let generation = self.generation;
        let ended = Closure::once_into_js(move || {
            let _ = with(|page| {
                if page.audio.generation == generation && page.audio.playing.is_some() {
                    page.audio.playing = None;
                    let now = page.now();
                    page.core.send(Msg::Ended, now);
                    page.settle();
                }
            });
        });
        AudioScheduledSourceNode::set_onended(&source, Some(ended.unchecked_ref()));
        let len = file.len;
        self.playing = Some(Playing {
            source,
            path: path.clone(),
            file,
            zero,
            until,
        });
        vec![Msg::Started {
            path,
            duration: Some(len),
        }]
    }
}

fn performance_now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now())
        .unwrap_or(0.0)
}

/// The program's key for a browser key, or `None` for keys left to the
/// browser: anything with Ctrl or Cmd, function keys, and keys that
/// compose text.
fn key_press(e: &KeyboardEvent) -> Option<KeyPress> {
    if e.ctrl_key() || e.meta_key() || e.is_composing() {
        return None;
    }
    let shift = e.shift_key();
    let k = match e.key().as_str() {
        "Enter" => Key::Enter,
        "Escape" | "Esc" => Key::Esc,
        "Tab" if shift => Key::BackTab,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" | "Del" => Key::Delete,
        "ArrowLeft" | "Left" => Key::Left,
        "ArrowRight" | "Right" => Key::Right,
        "ArrowUp" | "Up" => Key::Up,
        "ArrowDown" | "Down" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Spacebar" => Key::Char(' '),
        s => {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::Char(c),
                _ => return None,
            }
        }
    };
    Some(KeyPress {
        key: k,
        shift: shift && !matches!(k, Key::BackTab),
        ctrl: false,
        alt: e.alt_key(),
    })
}

fn listen<E: wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    kind: &str,
    f: impl FnMut(E) + 'static,
) {
    let cb = Closure::<dyn FnMut(E)>::new(f);
    let _ = target.add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn say(doc: &Document, text: &str) {
    if let Some(n) = doc.get_element_by_id("demo-note") {
        n.set_text_content(Some(text));
    }
}

const FOCUSED: &str =
    "The player has the keyboard. Press x to play something, ? for all keys, Esc to give the keyboard back.";
const RELEASED: &str =
    "The keyboard is back with the page. Click the player or press Try it to use it again.";

/// Read `?size=100x30` from the address.
fn forced_size() -> Option<(u16, u16)> {
    let search = web_sys::window()?.location().search().ok()?;
    let params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    let v = params.get("size")?;
    let (w, h) = v.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

pub fn start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else { return };
    let Some(screen) = doc
        .get_element_by_id("screen")
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let seed = (js_sys::Math::random() * u32::MAX as f64) as u64;
    let page = Page {
        core: Core::new(80, 24, seed, 0.0),
        term: None,
        audio: Audio::new(),
        t0: performance_now(),
        doc: doc.clone(),
        screen: screen.clone(),
        forced: forced_size(),
        hidden: doc.hidden(),
        in_view: true,
        notice: String::new(),
    };
    PAGE.with(|p| *p.borrow_mut() = Some(page));
    if let Some(root) = doc.document_element() {
        let _ = root.class_list().add_1("demo-on");
    }
    let _ = with(|p| {
        p.build();
        p.settle();
    });

    // Keys, while the player has the focus.
    listen(&screen, "keydown", |e: KeyboardEvent| {
        let Some(k) = key_press(&e) else { return };
        e.prevent_default();
        let release = k.key == Key::Esc && with(|p| p.nothing_open()).unwrap_or(false);
        if release {
            give_back();
            return;
        }
        let _ = with(|p| p.key(k));
    });
    listen(&screen, "paste", |e: web_sys::ClipboardEvent| {
        let text = e
            .clipboard_data()
            .and_then(|d| d.get_data("text").ok())
            .unwrap_or_default();
        if !text.is_empty() {
            e.prevent_default();
            let _ = with(|p| {
                let now = p.now();
                p.core.send(Msg::Paste(text), now);
                p.settle();
            });
        }
    });
    listen(&screen, "mousedown", |e: web_sys::MouseEvent| {
        let _ = with(|p| {
            if let Some((column, row)) = p.cell_at(e.client_x() as f64, e.client_y() as f64) {
                let now = p.now();
                p.core.send(
                    Msg::Mouse(Mouse {
                        kind: MouseKind::Down,
                        column,
                        row,
                    }),
                    now,
                );
                p.settle();
            }
        });
    });
    listen(&screen, "wheel", |e: web_sys::WheelEvent| {
        // Only while the player has the keyboard, so the page still
        // scrolls past it.
        let focused = with(|p| {
            p.doc
                .active_element()
                .is_some_and(|a| a == *p.screen.as_ref())
        })
        .unwrap_or(false);
        if !focused || e.delta_y() == 0.0 {
            return;
        }
        e.prevent_default();
        let _ = with(|p| {
            if let Some((column, row)) = p.cell_at(e.client_x() as f64, e.client_y() as f64) {
                let kind = if e.delta_y() < 0.0 {
                    MouseKind::ScrollUp
                } else {
                    MouseKind::ScrollDown
                };
                let now = p.now();
                p.core.send(Msg::Mouse(Mouse { kind, column, row }), now);
                p.settle();
            }
        });
    });
    {
        let doc2 = doc.clone();
        listen(&screen, "focus", move |_: web_sys::FocusEvent| {
            say(&doc2, FOCUSED)
        });
    }

    // The Try it button gives the player the keyboard.
    if let Some(b) = doc.get_element_by_id("try") {
        let screen = screen.clone();
        listen(&b, "click", move |_: web_sys::MouseEvent| {
            let _ = screen.focus();
        });
    }

    // The buttons for phones press keys; search and add bring up the
    // phone's keyboard through a hidden text box.
    if let Ok(buttons) = doc.query_selector_all("[data-key]") {
        for i in 0..buttons.length() {
            let Some(b) = buttons.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                continue;
            };
            let b2 = b.clone();
            listen(&b, "click", move |_: web_sys::MouseEvent| {
                let key = b2.get_attribute("data-key").unwrap_or_default();
                let Some(c) = key.chars().next() else { return };
                let _ = with(|p| p.key(KeyPress::ch(c)));
                match c {
                    '/' => type_box(),
                    'a' => {
                        let _ = with(|p| {
                            let now = p.now();
                            p.core.send(Msg::Paste(SAMPLE_LINK.into()), now);
                            p.settle();
                        });
                        type_box();
                    }
                    _ => {}
                }
            });
        }
    }
    if let Some(input) = doc
        .get_element_by_id("type")
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
    {
        let i2 = input.clone();
        listen(&input, "keydown", |e: KeyboardEvent| {
            let Some(k) = key_press(&e) else { return };
            // Letters arrive as input below, so that phone keyboards work.
            if matches!(k.key, Key::Char(_)) {
                return;
            }
            e.prevent_default();
            let _ = with(|p| p.key(k));
        });
        listen(&input, "input", move |e: web_sys::InputEvent| {
            let kind = e.input_type();
            let text = e.data().unwrap_or_else(|| i2.value());
            i2.set_value("");
            let _ = with(|p| {
                let now = p.now();
                match kind.as_str() {
                    "deleteContentBackward" => p.core.key(KeyPress::plain(Key::Backspace), now),
                    "insertFromPaste" => p.core.send(Msg::Paste(text), now),
                    _ => {
                        for c in text.chars() {
                            p.core.key(KeyPress::ch(c), now);
                        }
                    }
                }
                p.settle();
            });
        });
    }

    // The clock.
    let tick = Closure::<dyn FnMut()>::new(|| {
        let _ = with(|p| p.tick());
    });
    let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(
        tick.as_ref().unchecked_ref(),
        TICK_MS,
    );
    tick.forget();

    // A new size makes a new grid.
    listen(&window, "resize", |_: web_sys::UiEvent| {
        let _ = with(|p| {
            if p.forced.is_none() {
                p.build();
                p.settle();
            }
        });
    });

    // No drawing while the tab is hidden or the player is out of view.
    {
        let doc2 = doc.clone();
        listen(&doc, "visibilitychange", move |_: web_sys::Event| {
            let hidden = doc2.hidden();
            let _ = with(|p| {
                p.hidden = hidden;
                p.paint();
            });
        });
    }
    let seen = Closure::<dyn FnMut(js_sys::Array)>::new(|entries: js_sys::Array| {
        let visible = entries.iter().any(|e| {
            e.dyn_into::<web_sys::IntersectionObserverEntry>()
                .is_ok_and(|e| e.is_intersecting())
        });
        let _ = with(|p| {
            p.in_view = visible;
            p.paint();
        });
    });
    if let Ok(observer) = web_sys::IntersectionObserver::new(seen.as_ref().unchecked_ref()) {
        observer.observe(&screen);
    }
    seen.forget();

    // The typeface may arrive after the first measure.
    if let Ok(ready) = doc.fonts().ready() {
        let again = Closure::<dyn FnMut(JsValue)>::new(|_| {
            let _ = with(|p| {
                if p.forced.is_none() {
                    p.build();
                    p.settle();
                }
            });
        });
        let _ = ready.then(&again);
        again.forget();
    }
}

/// Esc with nothing open: the keyboard goes back to the page.
fn give_back() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    say(&doc, RELEASED);
    if let Some(note) = doc
        .get_element_by_id("demo-note")
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    {
        let _ = note.focus();
    }
}

fn type_box() {
    if let Some(input) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("type"))
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    {
        let _ = input.focus();
    }
}
