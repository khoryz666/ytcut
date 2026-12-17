//! The interface in a terminal: events in, frames out.

use std::io::{self, stdout, Stdout};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::app::{self, App, Init, Mouse, MouseKind, Msg, Settings};
use crate::keys::{Key, KeyPress};
use crate::native::{background, control, store, update, Exit, Outside};
use crate::ui;

/// How often the clock ticks, for notices and the saved volume.
const TICK: Duration = Duration::from_millis(250);

pub fn key(k: event::KeyEvent) -> Option<KeyPress> {
    if k.kind == KeyEventKind::Release {
        return None;
    }
    let key = match k.code {
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::F(n) => Key::F(n),
        _ => return None,
    };
    Some(KeyPress {
        key,
        shift: k.modifiers.contains(KeyModifiers::SHIFT),
        ctrl: k.modifiers.contains(KeyModifiers::CONTROL),
        alt: k.modifiers.contains(KeyModifiers::ALT),
    })
}

fn message(e: Event) -> Option<Msg> {
    Some(match e {
        Event::Key(k) => Msg::Key(key(k)?),
        Event::Paste(s) => Msg::Paste(s),
        Event::Resize(w, h) => Msg::Resize(w, h),
        Event::Mouse(m) => Msg::Mouse(Mouse {
            kind: match m.kind {
                MouseEventKind::Down(MouseButton::Left) => MouseKind::Down,
                MouseEventKind::ScrollUp => MouseKind::ScrollUp,
                MouseEventKind::ScrollDown => MouseKind::ScrollDown,
                _ => return None,
            },
            column: m.column,
            row: m.row,
        }),
        _ => return None,
    })
}

fn events(tx: Sender<Msg>) {
    thread::Builder::new()
        .name("terminal".into())
        .spawn(move || loop {
            match event::read() {
                Ok(e) => {
                    if let Some(m) = message(e) {
                        if tx.send(m).is_err() {
                            return;
                        }
                    }
                }
                Err(_) => return,
            }
        })
        .expect("could not start the terminal thread");
}

fn restore() {
    let _ = disable_raw_mode();
    let _ = execute!(
        stdout(),
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen,
        crossterm::cursor::Show
    );
}

fn setup() -> io::Result<Terminal<CrosstermBackend<Stdout>>> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        hook(info);
    }));
    enable_raw_mode()?;
    execute!(
        stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste,
        crossterm::cursor::Hide
    )?;
    Terminal::new(CrosstermBackend::new(stdout()))
}

/// Terminals that cannot show 24-bit colour get the nearest of 256.
fn truecolor() -> bool {
    std::env::var("COLORTERM").is_ok_and(|v| v.contains("truecolor") || v.contains("24bit"))
        || std::env::var("TERM_PROGRAM").is_ok_and(|v| v == "iTerm.app" || v == "WezTerm")
}

pub fn seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
        ^ std::process::id() as u64
}

/// Run the interface until the person quits or leaves it playing.
pub fn run(settings: Settings) -> Result<()> {
    // The interface takes over from a background player: it keeps playing
    // until this one has started the same song at the same place.
    let addr = control::Address::for_user();
    let (handover, mut takeover) = match control::take_over(&addr) {
        Some((h, t)) => (Some(h), Some(t)),
        None => {
            // A player that would not hand over is stopped, so that only one plays.
            let _ = control::stop(&addr);
            (None, None)
        }
    };
    crate::native::downloads::clean_stale_temp(&settings.library_dir);
    let (w, h) = crossterm::terminal::size().unwrap_or((80, 24));
    let state = handover
        .as_ref()
        .map(|h| h.state.clone())
        .unwrap_or_else(store::load_state);
    let mut app = App::new(Init {
        settings: settings.clone(),
        state,
        handover,
        seed: seed(),
        no_color: std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
        width: w,
        height: h,
    });
    let (tx, rx) = mpsc::channel();
    let mut outside = Outside::start(tx.clone(), &settings);
    let mut terminal = setup()?;
    {
        let tx = tx.clone();
        update::check_background(store::check_updates(), move |notice| {
            let _ = tx.send(Msg::Info(notice));
        });
    }
    events(tx);
    let deep = truecolor();
    let started = Instant::now();
    let mut last_tick = Instant::now();
    let mut exit = outside.run(app.start());
    while exit.is_none() {
        if app.dirty {
            terminal.draw(|f| {
                ui::render(&app, f);
                if !deep {
                    for cell in f.buffer_mut().content.iter_mut() {
                        cell.fg = ui::theme::to_256(cell.fg);
                        cell.bg = ui::theme::to_256(cell.bg);
                    }
                }
            })?;
            app.dirty = false;
        }
        let wait = TICK.saturating_sub(last_tick.elapsed());
        let msg = match rx.recv_timeout(wait) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => {
                last_tick = Instant::now();
                Msg::Tick(started.elapsed().as_secs_f64())
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // The background player lets go once this one plays, or after a while
        // when nothing here starts.
        if takeover.is_some()
            && (matches!(msg, Msg::Started { .. } | Msg::PlayFailed { .. })
                || (app.loaded && !app.playing)
                || started.elapsed() > Duration::from_secs(3))
        {
            if let Some(t) = takeover.take() {
                t.release();
            }
        }
        let fx = app::update(&mut app, msg);
        exit = outside.run(fx);
    }
    if let Some(t) = takeover.take() {
        t.release();
    }
    restore();
    drop(terminal);
    match exit {
        Some(Exit::Detach(handover)) => {
            save_on_quit(&handover.state);
            if detach(&settings, &addr, &handover) {
                println!("Still playing. Run ytcut to come back, or ytcut stop to stop.");
            } else {
                println!("The background player did not start, so the music stopped.");
            }
        }
        Some(Exit::Quit(state)) => save_on_quit(&state),
        None => {}
    }
    drop(outside);
    Ok(())
}

/// Save the song and place for next time, and say so when that fails:
/// otherwise ytcut would just open at the start with no reason given.
fn save_on_quit(state: &app::SavedState) {
    if let Err(e) = store::save_state(state) {
        eprintln!(
            "ytcut: could not save where you were in {} ({}), so it will open at the start next time.",
            store::label(&store::state_dir()),
            store::plain_io(&e)
        );
    }
}

/// Hand the music to a new background player and wait until it plays, so
/// that there is no gap. Returns whether it took over.
fn detach(settings: &Settings, addr: &control::Address, h: &app::Handover) -> bool {
    let file = store::state_dir().join(format!("handover-{}.json", std::process::id()));
    let text = control::to_json(h).to_string();
    if store::write_private(&file, &text).is_err()
        || background::spawn_handover(settings, &file).is_err()
    {
        let _ = std::fs::remove_file(&file);
        return false;
    }
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        if let Ok(Some(v)) = control::call(addr, "status") {
            if v["playing"] == true {
                return true;
            }
        }
        thread::sleep(Duration::from_millis(30));
    }
    let _ = std::fs::remove_file(&file);
    let _ = control::stop(addr);
    false
}
