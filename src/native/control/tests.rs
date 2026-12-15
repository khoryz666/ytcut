//! The socket: a crashed player's file, one player at a time, and handing
//! the music over in both directions.

use super::*;
use crate::app::{update, Init, Msg, Settings};
use crate::keys::{Key, KeyPress};
use std::sync::{Arc, Mutex};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ytcut-ctl-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
fn address(dir: &std::path::Path) -> Address {
    Address(dir.join("ytcut.sock"))
}

#[cfg(windows)]
fn address(dir: &std::path::Path) -> Address {
    Address(PathBuf::from(format!(
        "ytcut-test-{}",
        dir.file_name().unwrap().to_string_lossy()
    )))
}

fn init() -> Init {
    Init {
        settings: Settings {
            library_dir: PathBuf::from("/m"),
            library_label: "/m".into(),
            sign_in: None,
        },
        state: SavedState::default(),
        handover: None,
        seed: 3,
        no_color: true,
        width: 80,
        height: 24,
    }
}

fn library() -> Msg {
    Msg::Library {
        dir: PathBuf::from("/m"),
        files: (0..6)
            .map(|i| PathBuf::from(format!("/m/Song {i}.m4a")))
            .collect(),
    }
}

type Calls = Arc<Mutex<Vec<String>>>;

/// A player that answers like the background player does, without sound.
fn player(addr: &Address) -> (Server, Arc<Mutex<App>>, Calls) {
    let mut app = App::new(init());
    update(&mut app, library());
    update(&mut app, Msg::Key(KeyPress::plain(Key::Enter)));
    update(&mut app, Msg::Key(KeyPress::ch('n')));
    update(&mut app, Msg::Position(61.0));
    let app = Arc::new(Mutex::new(app));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let (a, c) = (app.clone(), calls.clone());
    let server = serve(addr, move |call| {
        c.lock().unwrap().push(call.cmd.clone());
        let app = a.lock().unwrap();
        let answer = match call.cmd.as_str() {
            "status" => status(&app, true),
            "handover" => json!({"ok": true, "handover": to_json(&app.handover())}),
            _ => json!({"ok": true}),
        };
        let _ = call.reply.send(answer);
    })
    .unwrap();
    (server, app, calls)
}

#[cfg(unix)]
#[test]
fn a_socket_left_by_a_crash_is_replaced() {
    let dir = temp("stale");
    let addr = address(&dir);
    // A socket file nobody listens on, as a crashed player leaves it.
    drop(std::os::unix::net::UnixListener::bind(&addr.0).unwrap());
    assert!(addr.0.exists());
    // A process that another test starts at this moment can hold the
    // listener open until it has started, so give it a moment to let go.
    for _ in 0..100 {
        if !running(&addr) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!running(&addr));
    assert_eq!(call(&addr, "status").unwrap(), None);
    let (server, _, _) = player(&addr);
    assert!(running(&addr));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&addr.0).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "only its owner can open it");
    drop(server);
    assert!(!addr.0.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn one_player_at_a_time_and_status_for_the_shell() {
    let dir = temp("one");
    let addr = address(&dir);
    let (_server, _, calls) = player(&addr);
    let second = serve(&addr, |_| {});
    assert_eq!(
        second.err().map(|e| e.kind()),
        Some(io::ErrorKind::AddrInUse)
    );
    let v = call(&addr, "status").unwrap().unwrap();
    assert_eq!(v["title"], "Song 1");
    assert_eq!(v["playing"], true);
    assert_eq!(v["position"], 61.0);
    assert_eq!(status_line(&v), "▶ 1:01  Song 1");
    assert_eq!(call(&addr, "next").unwrap().unwrap()["ok"], true);
    assert_eq!(*calls.lock().unwrap(), ["status", "next"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_interface_takes_over_and_the_player_stops_only_when_released() {
    let dir = temp("take");
    let addr = address(&dir);
    let (_server, old, calls) = player(&addr);
    let (h, takeover) = take_over(&addr).unwrap();
    assert_eq!(*calls.lock().unwrap(), ["handover"]);
    let mut app = App::new(Init {
        state: h.state.clone(),
        handover: Some(h),
        ..init()
    });
    let fx = update(&mut app, library());
    assert!(fx.iter().any(|e| matches!(e,
        crate::app::Effect::Play { path, from }
            if path.ends_with("Song 1.m4a") && (61.0..61.5).contains(from))));
    let old = old.lock().unwrap().handover();
    assert_eq!(app.handover().queue, old.queue);
    takeover.release();
    assert_eq!(*calls.lock().unwrap(), ["handover", "release"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_handover_file_from_the_interface_carries_the_queue() {
    let mut app = App::new(init());
    update(&mut app, library());
    update(&mut app, Msg::Key(KeyPress::ch('s')));
    update(&mut app, Msg::Key(KeyPress::plain(Key::Enter)));
    update(&mut app, Msg::Position(12.0));
    let h = app.handover();
    let text = to_json(&h).to_string();
    // What the new background player reads.
    let back = from_json(serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(back.queue, h.queue);
    assert_eq!(back.playing, h.playing);
    assert!((12.0..12.5).contains(&back.state.position));
    assert_eq!(back.state.repeat, h.state.repeat);
    assert!(back.state.shuffle);
}
