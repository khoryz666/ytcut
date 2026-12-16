//! The background player's local socket: a Unix socket that only its owner
//! can open, or a named pipe for the current user on Windows. Each message
//! is one line of JSON, each answer too. A player that answers is alive; a
//! socket file nobody answers on is left over from a crash and is replaced.
//!
//! Requests: `{"cmd":"status"}`, `pause`, `play`, `next`, `stop`, and
//! `handover`, which answers with everything needed to carry on and keeps
//! playing until `release` comes on the same connection.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use interprocess::local_socket::{prelude::*, ListenerOptions, Stream};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::{App, Handover, SavedState};
use crate::queue::{Repeat, Snapshot};
use crate::text;

/// Where a player listens: a socket file, or a pipe name on Windows.
#[derive(Clone, Debug)]
pub struct Address(pub PathBuf);

impl Address {
    /// The one place for this user.
    pub fn for_user() -> Address {
        #[cfg(unix)]
        {
            // The runtime folder is the user's own; the state folder is the fallback.
            let dir = dirs::runtime_dir().unwrap_or_else(crate::native::store::state_dir);
            Address(dir.join("ytcut.sock"))
        }
        #[cfg(windows)]
        {
            let user = std::env::var("USERNAME").unwrap_or_default();
            Address(PathBuf::from(format!("ytcut-{user}")))
        }
    }

    fn name(&self) -> io::Result<interprocess::local_socket::Name<'_>> {
        #[cfg(unix)]
        {
            use interprocess::local_socket::GenericFilePath;
            self.0.as_path().to_fs_name::<GenericFilePath>()
        }
        #[cfg(windows)]
        {
            use interprocess::local_socket::GenericNamespaced;
            self.0.as_os_str().to_ns_name::<GenericNamespaced>()
        }
    }

    fn connect(&self) -> io::Result<Stream> {
        Stream::connect(self.name()?)
    }
}

/// A request from another ytcut, with the way to answer it.
pub struct Call {
    pub cmd: String,
    pub reply: mpsc::Sender<Value>,
}

/// Listening. Dropping it removes the socket file.
pub struct Server {
    #[cfg(unix)]
    path: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Start answering at `addr`; `deliver` passes each call to the player.
/// Fails when another player already answers there.
pub fn serve(addr: &Address, deliver: impl Fn(Call) + Send + Sync + 'static) -> io::Result<Server> {
    if addr.connect().is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            "another player is running",
        ));
    }
    #[cfg(unix)]
    let listener = {
        if let Some(dir) = addr.0.parent() {
            make_private_dir(dir)?;
        }
        // Nobody answered, so a file there is left over from a crash.
        let _ = std::fs::remove_file(&addr.0);
        let listener = ListenerOptions::new().name(addr.name()?).create_sync()?;
        // By path, since macOS cannot fchmod a socket; the folder is private meanwhile.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&addr.0, std::fs::Permissions::from_mode(0o600))?;
        listener
    };
    #[cfg(windows)]
    let listener = {
        use interprocess::os::windows::local_socket::ListenerOptionsExt;
        use interprocess::os::windows::security_descriptor::SecurityDescriptor;
        // Full access for the pipe's owner, nobody else.
        let sddl = widestring::U16CString::from_str("D:P(A;;GA;;;OW)")
            .map_err(|_| io::Error::other("bad security descriptor"))?;
        ListenerOptions::new()
            .name(addr.name()?)
            .security_descriptor(SecurityDescriptor::deserialize(&sddl)?)
            .create_sync()?
    };
    let deliver = std::sync::Arc::new(deliver);
    thread::Builder::new()
        .name("control".into())
        .spawn(move || {
            for conn in listener.incoming().flatten() {
                let deliver = deliver.clone();
                thread::spawn(move || answer(conn, &*deliver));
            }
        })?;
    Ok(Server {
        #[cfg(unix)]
        path: addr.0.clone(),
    })
}

#[cfg(unix)]
fn make_private_dir(dir: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if !dir.exists() {
        std::fs::create_dir_all(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn answer(conn: Stream, deliver: &dyn Fn(Call)) {
    let mut lines = BufReader::new(&conn).lines();
    while let Some(Ok(line)) = lines.next() {
        let cmd = serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|v| v.get("cmd")?.as_str().map(str::to_string))
            .unwrap_or_default();
        let (reply, answer) = mpsc::channel();
        deliver(Call { cmd, reply });
        let value = answer
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| json!({"ok": false, "error": "the player did not answer"}));
        if writeln!(&conn, "{value}").is_err() {
            return;
        }
    }
}

/// Ask the player at `addr`. `Ok(None)` when no player answers.
pub fn call(addr: &Address, cmd: &str) -> io::Result<Option<Value>> {
    let Ok(conn) = addr.connect() else {
        return Ok(None);
    };
    send(&conn, cmd).map(Some)
}

fn send(conn: &Stream, cmd: &str) -> io::Result<Value> {
    // Windows named pipes have no read timeout; there the read just waits.
    match conn.set_recv_timeout(Some(Duration::from_secs(5))) {
        Err(e) if e.kind() != io::ErrorKind::Unsupported => return Err(e),
        _ => {}
    }
    writeln!(&*conn, "{}", json!({ "cmd": cmd }))?;
    let mut line = String::new();
    BufReader::new(conn).read_line(&mut line)?;
    serde_json::from_str(&line).map_err(|_| io::Error::other("the player gave no answer"))
}

/// Whether a player answers at `addr`.
pub fn running(addr: &Address) -> bool {
    addr.connect().is_ok()
}

/// Ask the player to stop, and wait until it has.
pub fn stop(addr: &Address) -> io::Result<bool> {
    if call(addr, "stop")?.is_none() {
        return Ok(false);
    }
    for _ in 0..40 {
        if !running(addr) {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(true)
}

/// A takeover under way: the old player plays until `release`.
pub struct Takeover {
    conn: Stream,
}

impl Takeover {
    /// Tell the old player to stop now.
    pub fn release(self) {
        let _ = send(&self.conn, "release");
    }
}

/// Take the music over from a running player, if there is one.
pub fn take_over(addr: &Address) -> Option<(Handover, Takeover)> {
    let conn = addr.connect().ok()?;
    let answer = send(&conn, "handover").ok()?;
    let h = from_json(answer.get("handover")?.clone())?;
    Some((h, Takeover { conn }))
}

// ---------- what goes over the socket ----------

/// The answer to `status`, also printed by `ytcut status --json`.
pub fn status(app: &App, started: bool) -> Value {
    let song = app.current();
    json!({
        "ok": true,
        "running": true,
        "playing": app.playing && started,
        "title": song.map(|s| s.title.clone()),
        "artist": song.map(|s| s.artist.clone()).filter(|a| !a.is_empty()),
        "file": song.map(|s| s.path.clone()),
        "position": (app.position * 10.0).round() / 10.0,
        "length": app.length(),
        "shuffle": app.queue.shuffle,
        "repeat": app.queue.repeat.name(),
        "volume": app.volume,
    })
}

/// A status answer as one line: "▶ 1:02 / 3:30  Title, Artist".
pub fn status_line(v: &Value) -> String {
    let Some(title) = v["title"].as_str() else {
        return "Nothing is playing.".into();
    };
    let mark = if v["playing"].as_bool() == Some(true) {
        "▶"
    } else {
        "‖"
    };
    let pos = text::time(v["position"].as_f64().unwrap_or(0.0));
    let len = v["length"]
        .as_f64()
        .map(|l| format!(" / {}", text::time(l)))
        .unwrap_or_default();
    match v["artist"].as_str() {
        Some(a) => format!("{mark} {pos}{len}  {title}, {a}"),
        None => format!("{mark} {pos}{len}  {title}"),
    }
}

type Entry = (PathBuf, Option<usize>);

#[derive(Serialize, Deserialize)]
struct HandoverJson {
    shuffle: bool,
    repeat: String,
    volume: u8,
    song: Option<PathBuf>,
    position: f64,
    playing: bool,
    /// Seconds since 1970 when `position` was true, to make up for the time
    /// the next player takes to start.
    #[serde(default)]
    at: Option<f64>,
    base: Vec<PathBuf>,
    order: Vec<PathBuf>,
    pos: usize,
    current: Option<Entry>,
    added: Vec<PathBuf>,
    back: Vec<Entry>,
    forward: Vec<Entry>,
    finished: bool,
    pending: bool,
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn to_json(h: &Handover) -> Value {
    let q = h.queue.clone();
    serde_json::to_value(HandoverJson {
        shuffle: h.state.shuffle,
        repeat: h.state.repeat.name().into(),
        volume: h.state.volume,
        song: h.state.song.clone(),
        position: h.state.position,
        playing: h.playing,
        at: Some(now()),
        base: q.base,
        order: q.order,
        pos: q.pos,
        current: q.current,
        added: q.added,
        back: q.back,
        forward: q.forward,
        finished: q.finished,
        pending: q.pending,
    })
    .unwrap_or_default()
}

/// A handover as sent, with the position moved on by the time since.
pub fn from_json(v: Value) -> Option<Handover> {
    let j: HandoverJson = serde_json::from_value(v).ok()?;
    let repeat = Repeat::from_name(&j.repeat);
    let late = match (j.playing, j.at) {
        (true, Some(at)) => (now() - at).clamp(0.0, 10.0),
        _ => 0.0,
    };
    Some(Handover {
        state: SavedState {
            shuffle: j.shuffle,
            repeat,
            volume: j.volume.min(100),
            song: j.song,
            position: (j.position.max(0.0) + late),
        },
        playing: j.playing,
        queue: Snapshot {
            base: j.base,
            order: j.order,
            pos: j.pos,
            current: j.current,
            added: j.added,
            back: j.back,
            forward: j.forward,
            finished: j.finished,
            pending: j.pending,
            shuffle: j.shuffle,
            repeat,
        },
    })
}

#[cfg(test)]
mod tests;
