//! yt-dlp: look up a link, download its audio, keep at most two downloads
//! running, and turn yt-dlp's errors into sentences.

use std::collections::VecDeque;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::app::{DownloadRequest, LinkInfo, Msg};
use crate::native::library::{self, clean_name, free_name, song_name};
use crate::native::store;
use crate::native::tools::{self, Tools};
use crate::text;

/// Downloads that run at the same time; the others wait.
const MAX_RUNNING: usize = 2;

/// Where downloads and cuts keep unfinished files, inside the music folder. Each
/// gets its own folder in here, holding a locked file while it runs.
pub const TEMP_DIR: &str = ".ytcut-tmp";
const OWNER_LOCK: &str = "owner.lock";

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

/// A download's own temporary folder, removed when dropped. The lock inside it
/// tells other ytcut processes that the folder is still in use.
pub(crate) struct TempDir {
    pub(crate) path: PathBuf,
    _lock: fs::File,
}

impl TempDir {
    pub(crate) fn create(out: &Path) -> io::Result<TempDir> {
        let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let name = format!("{}-{n}", std::process::id());
        let path = out.join(TEMP_DIR).join(name);
        // Another download may remove the empty parent at the same moment.
        let mut tries = 0;
        while let Err(e) = fs::create_dir_all(&path) {
            tries += 1;
            if tries == 5 {
                return Err(e);
            }
        }
        let lock = fs::File::create(path.join(OWNER_LOCK))?;
        lock.try_lock().map_err(io::Error::other)?;
        Ok(TempDir { path, _lock: lock })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Leftovers would only waste space; the next start removes them anyway.
        let _ = fs::remove_dir_all(&self.path);
        // The shared parent goes too once it is empty, so that nothing is
        // left in the music folder.
        if let Some(parent) = self.path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

/// Remove the temporary folders of downloads whose ytcut is no longer running.
/// A folder whose lock someone still holds belongs to a running download.
pub fn clean_stale_temp(out: &Path) {
    let Ok(entries) = fs::read_dir(out.join(TEMP_DIR)) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let in_use = fs::OpenOptions::new()
            .write(true)
            .open(path.join(OWNER_LOCK))
            .is_ok_and(|lock| lock.try_lock().is_err());
        if !in_use {
            // A folder that cannot be removed now is tried again at the next start.
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// What a link says before anything is downloaded.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub id: Option<String>,
    /// From `t=` in the link.
    pub start: Option<f64>,
    /// The link also names a playlist; only the one video is downloaded.
    pub playlist: bool,
}

/// Check a link and read what it carries.
pub fn parse_link(url: &str) -> Result<Link, String> {
    let url = url.trim();
    if !crate::app::looks_like_link(url) {
        return Err(
            "That is not a YouTube link. Copy the link from the address bar or Share.".into(),
        );
    }
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let (host_path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let query = query.split('#').next().unwrap_or("");
    let param = |k: &str| {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            .map(str::to_string)
    };
    let mut parts = host_path.split('/');
    let host = parts.next().unwrap_or("");
    let path: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
    let id = if host.ends_with("youtu.be") {
        path.first().map(|s| s.to_string())
    } else if matches!(
        path.first(),
        Some(&"shorts") | Some(&"live") | Some(&"embed")
    ) {
        path.get(1).map(|s| s.to_string())
    } else {
        param("v")
    };
    let list = param("list");
    if id.is_none() {
        if list.is_some() {
            return Err("Playlists are not supported. Paste the link of one video.".into());
        }
        return Err("That link does not point to a video.".into());
    }
    Ok(Link {
        id,
        start: param("t").and_then(|t| link_time(&t)),
        playlist: list.is_some(),
    })
}

/// `90`, `90s`, `1m30s`, `1h2m3s`.
fn link_time(t: &str) -> Option<f64> {
    if let Ok(n) = t.parse::<f64>() {
        return Some(n);
    }
    let mut total = 0.0;
    let mut num = String::new();
    for c in t.chars() {
        match c {
            '0'..='9' | '.' => num.push(c),
            'h' | 'm' | 's' => {
                let n: f64 = num.parse().ok()?;
                num.clear();
                total += n * match c {
                    'h' => 3600.0,
                    'm' => 60.0,
                    _ => 1.0,
                };
            }
            _ => return None,
        }
    }
    num.is_empty().then_some(total)
}

/// What `explain` says when yt-dlp looks too old for a video.
pub const OUTDATED: &str = "yt-dlp is out of date for this video.";

/// The outdated sentence with what to do, now that updating was tried or
/// is not ytcut's to do.
fn outdated(tools: &Tools) -> String {
    if tools.own_yt_dlp {
        "yt-dlp could not handle this video, even after updating itself. Try again in a day or two."
            .into()
    } else {
        format!(
            "The yt-dlp on your system ({}) is out of date for this video. Update it, or remove it so that ytcut uses its own copy.",
            store::label(&tools.yt_dlp)
        )
    }
}

/// Run `once`; when yt-dlp looks out of date, update ytcut's own copy and
/// try once more.
fn with_update<T>(tools: &Tools, mut once: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    match once() {
        Err(e) if e == OUTDATED => {
            if tools::update_yt_dlp(tools, true) {
                match once() {
                    Err(e) if e == OUTDATED => Err(outdated(tools)),
                    r => r,
                }
            } else {
                Err(outdated(tools))
            }
        }
        r => r,
    }
}

/// A yt-dlp error line as a sentence and what to do next. The second value
/// tells whether trying again may help.
pub fn explain(line: &str, log: Option<&Path>) -> (String, bool) {
    let l = line.to_lowercase();
    let has = |s: &str| l.contains(s);
    // A network failure comes first: yt-dlp adds "please report this issue"
    // to some of them, which would otherwise read as being out of date.
    let fixed = if has("name resolution")
        || has("network is unreachable")
        || has("timed out")
        || has("connection refused")
        || has("unable to download webpage")
        || has("unable to download api page")
        || has("unable to connect to proxy")
        || has("tunnel connection failed")
        || has("connection reset")
    {
        return (
            "No connection to YouTube. Check the network, then try again.".into(),
            true,
        );
    } else if has("private video") {
        "That video is private. Press a to try another link."
    } else if has("removed")
        || has("video unavailable")
        || has("no longer available")
        || has("account associated with this video has been terminated")
    {
        "That video was removed. Press a to try another link."
    } else if has("not made this video available in your country")
        || has("blocked it in your country")
    {
        "That video is blocked in your country."
    } else if has("confirm your age")
        || has("age-restricted")
        || has("inappropriate for some users")
    {
        "That video is age-restricted. Choose a browser under YouTube sign-in in settings (,) to use its sign-in."
    } else if has("not a bot") || has("sign in to confirm") {
        "YouTube asks for a sign-in. Choose a browser under YouTube sign-in in settings (,), then try again."
    } else if has("no space left") || has("disk full") {
        "The disk is full. Free some space, then try again."
    } else if has("requested format is not available")
        || has("unable to extract")
        || has("please report this issue")
        || has("signature extraction failed")
        || has("nsig extraction failed")
    {
        OUTDATED
    } else {
        let msg = line.trim_start_matches("ERROR:").trim();
        // "[youtube] abc: reason" or "[generic] reason"
        let msg = match msg.strip_prefix('[').and_then(|r| r.split_once("] ")) {
            Some((_, rest)) => match rest.split_once(": ") {
                Some((id, m)) if !id.contains(' ') => m,
                _ => rest,
            },
            None => msg,
        };
        let msg = msg.split(" Use --cookies").next().unwrap_or(msg).trim();
        let mut msg = msg.to_string();
        if !msg.ends_with('.') {
            msg.push('.');
        }
        if let Some(log) = log {
            msg.push_str(&format!(" Details are in {}.", store::label(log)));
        }
        return (msg, false);
    };
    (fixed.into(), false)
}

pub fn finite(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn yt_dlp(tools: &Tools, browser: Option<&str>) -> Command {
    let mut cmd = Command::new(&tools.yt_dlp);
    cmd.stdin(Stdio::null()).args([
        "--ignore-config",
        "--no-playlist",
        "--no-colors",
        "--encoding",
        "utf-8",
    ]);
    if tools.ffmpeg.is_file() {
        cmd.arg("--ffmpeg-location").arg(&tools.ffmpeg);
    }
    if tools.deno.is_file() {
        cmd.arg("--js-runtimes")
            .arg(format!("deno:{}", tools.deno.display()));
    }
    if let Some(b) = browser {
        cmd.args(["--cookies-from-browser", &b.to_lowercase()]);
    }
    cmd
}

/// Title, channel, length and video id, from one `--dump-json` call.
pub fn look_up(tools: &Tools, url: &str, browser: Option<&str>) -> Result<LinkInfo, String> {
    with_update(tools, || look_up_once(tools, url, browser))
}

fn look_up_once(tools: &Tools, url: &str, browser: Option<&str>) -> Result<LinkInfo, String> {
    let link = parse_link(url)?;
    let out = yt_dlp(tools, browser)
        .args(["--dump-json", "--skip-download", "--", url.trim()])
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Could not run yt-dlp: {}.", store::plain_io(&e)))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err
            .lines()
            .rfind(|l| l.starts_with("ERROR"))
            .unwrap_or("ERROR: Could not read this link");
        return Err(explain(line, None).0);
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "yt-dlp gave an answer ytcut could not read.".to_string())?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let channel = [s("artist"), s("creator"), s("channel"), s("uploader")]
        .into_iter()
        .find(|c| !c.is_empty())
        .unwrap_or_default();
    Ok(LinkInfo {
        url: url.trim().to_string(),
        id: [s("id")]
            .into_iter()
            .chain(link.id)
            .find(|c| !c.is_empty())
            .unwrap_or_default(),
        title: [s("track"), s("title")]
            .into_iter()
            .find(|c| !c.is_empty())
            .unwrap_or_default(),
        channel: channel.trim_end_matches(" - Topic").to_string(),
        duration: v
            .get("duration")
            .and_then(|d| d.as_f64())
            .filter(|d| d.is_finite()),
        start: link.start,
        note: link
            .playlist
            .then(|| "Only this video is downloaded, not the playlist.".to_string()),
    })
}

/// A running download that can be stopped.
#[derive(Clone, Default)]
pub struct Cancel(
    Arc<Mutex<Option<Child>>>,
    Arc<std::sync::atomic::AtomicBool>,
);

impl Cancel {
    pub fn cancel(&self) {
        self.1.store(true, Ordering::SeqCst);
        if let Some(child) = self.0.lock().unwrap().as_mut() {
            kill_tree(child);
        }
    }
    fn cancelled(&self) -> bool {
        self.1.load(Ordering::SeqCst)
    }
}

#[cfg(unix)]
fn own_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(not(unix))]
fn own_group(_cmd: &mut Command) {}

/// End yt-dlp and the ffmpeg it started.
#[cfg(unix)]
fn kill_tree(child: &mut Child) {
    // SAFETY: plain signal to the process group that the child leads.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGTERM);
    }
    let _ = child.kill();
}

#[cfg(windows)]
fn kill_tree(child: &mut Child) {
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The name a download gets: "Artist - Title", with " (1.30-2.42)" for a slice.
pub fn file_base(req: &DownloadRequest, fallback_title: &str) -> String {
    let title = if req.title.trim().is_empty() {
        fallback_title
    } else {
        &req.title
    };
    let mut base = song_name(title, &req.artist);
    if base.is_empty() {
        base = "Song".into();
    }
    if req.start.is_some() || req.end.is_some() {
        let t =
            |v: Option<f64>, d: &str| v.map_or(d.to_string(), |v| text::time(v).replace(':', "."));
        base = format!("{base} ({}-{})", t(req.start, "0.00"), t(req.end, "end"));
    }
    clean_name(&base)
}

/// Download one song into `dir`. `progress` gets 0.0 to 1.0. Returns the saved file.
pub fn download(
    tools: &Tools,
    dir: &Path,
    logs: &Path,
    req: &DownloadRequest,
    browser: Option<&str>,
    cancel: &Cancel,
    mut progress: impl FnMut(f64),
) -> Result<PathBuf, String> {
    parse_link(&req.url)?;
    let log_path = logs.join(format!("download-{}.log", req.id));
    // ytcut's own yt-dlp keeps up with YouTube; at most once a day.
    tools::update_yt_dlp(tools, false);
    with_update(tools, || {
        let mut attempt = 0;
        loop {
            attempt += 1;
            match download_once(tools, dir, req, browser, cancel, &mut progress, &log_path) {
                Err((_, retry)) if retry && attempt < 3 && !cancel.cancelled() => continue,
                r => return r.map_err(|e| e.0),
            }
        }
    })
}

fn download_once(
    tools: &Tools,
    dir: &Path,
    req: &DownloadRequest,
    browser: Option<&str>,
    cancel: &Cancel,
    progress: &mut impl FnMut(f64),
    log_path: &Path,
) -> Result<PathBuf, (String, bool)> {
    let temp = TempDir::create(dir).map_err(|e| {
        (
            format!(
                "Could not use {}: {}.",
                store::label(dir),
                store::plain_io(&e)
            ),
            false,
        )
    })?;
    let mut cmd = yt_dlp(tools, browser);
    cmd.args(["--newline", "--progress", "--no-part"])
        .args([
            "--progress-template",
            "download:PROGRESS %(progress._percent_str)s",
        ])
        .args(["--print", "after_move:SAVED %(filepath)s"])
        .args(["--print", "before_dl:TITLE %(title)s"])
        // The cover: yt-dlp converts the thumbnail with ffmpeg, ytcut puts it in the tags.
        .args(["--write-thumbnail", "--convert-thumbnails", "jpg"])
        .arg("-P")
        .arg(&temp.path)
        // Keep an AAC stream as it is; convert only when there is none.
        .args([
            "-f",
            "ba[ext=m4a]/ba",
            "-x",
            "--audio-format",
            "m4a",
            "--audio-quality",
            "0",
        ])
        .args(["-o", "song.%(ext)s"]);
    if req.start.is_some() || req.end.is_some() {
        let a = req.start.unwrap_or(0.0);
        let b = req.end.map_or("inf".to_string(), |e| format!("{e}"));
        cmd.args(["--download-sections", &format!("*{a}-{b}")]);
    }
    cmd.args(["--", req.url.trim()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    own_group(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| {
        (
            format!("Could not run yt-dlp: {}.", store::plain_io(&e)),
            false,
        )
    })?;
    let stdout = child.stdout.take().expect("piped");
    let stderr = child.stderr.take().expect("piped");
    *cancel.0.lock().unwrap() = Some(child);
    if cancel.cancelled() {
        cancel.cancel();
    }
    let errors = thread::spawn(move || {
        BufReader::new(stderr)
            .lines()
            .map_while(Result::ok)
            .collect::<Vec<String>>()
    });
    let mut saved = None;
    let mut title = String::new();
    // yt-dlp prints the templates above without their "download:" or "after_move:" part.
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let line = line.trim();
        if let Some(p) = line.strip_prefix("PROGRESS ") {
            if let Some(v) = finite(p.trim().trim_end_matches('%')) {
                progress(v / 100.0);
            }
        } else if let Some(p) = line.strip_prefix("SAVED ") {
            saved = Some(PathBuf::from(p));
        } else if let Some(t) = line.strip_prefix("TITLE ") {
            title = t.to_string();
        }
    }
    let err_lines = errors.join().unwrap_or_default();
    let status = cancel.0.lock().unwrap().take().map(|mut c| c.wait());
    if cancel.cancelled() {
        return Err(("Download stopped.".into(), false));
    }
    let ok = matches!(status, Some(Ok(s)) if s.success());
    let Some(file) = saved.filter(|p| ok && p.is_file()) else {
        let _ = fs::create_dir_all(log_path.parent().unwrap_or(Path::new(".")));
        let _ = fs::File::create(log_path)
            .and_then(|mut f| f.write_all(err_lines.join("\n").as_bytes()));
        let line = err_lines
            .iter()
            .rfind(|l| l.starts_with("ERROR"))
            .cloned()
            .unwrap_or_else(|| "ERROR: The download did not finish".into());
        return Err(explain(&line, Some(log_path)));
    };
    let _ = library::write_tags(
        &file,
        if req.title.trim().is_empty() {
            &title
        } else {
            req.title.trim()
        },
        req.artist.trim(),
        req.url.trim(),
    );
    if let Some(jpeg) = cover(&temp.path) {
        let _ = library::write_cover(&file, jpeg);
    }
    let ext = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    // Another download may take the same name at the same moment: then the
    // next free name is tried.
    let base = file_base(req, &title);
    let target = loop {
        let target = free_name(dir, &base, &ext, None);
        match move_file(&file, &target) {
            Ok(()) => break target,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err((
                    format!("Could not save the song: {}.", store::plain_io(&e)),
                    false,
                ))
            }
        }
    };
    progress(1.0);
    Ok(target)
}

/// The thumbnail yt-dlp wrote next to the song, if any.
fn cover(dir: &Path) -> Option<Vec<u8>> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg")))
        .and_then(|p| fs::read(p).ok())
}

/// Rename, or copy when the folders are on different disks. Never overwrites.
pub(crate) fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => return fs::remove_file(from),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        Err(_) => {}
    }
    let mut src = fs::File::open(from)?;
    let mut dst = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    if let Err(e) = io::copy(&mut src, &mut dst) {
        drop(dst);
        let _ = fs::remove_file(to);
        return Err(e);
    }
    fs::remove_file(from)
}

enum Cmd {
    LookUp(String),
    Start(DownloadRequest),
    Cancel(u32),
    Cut {
        path: PathBuf,
        start: f64,
        end: f64,
        fetch: bool,
        convert: bool,
    },
    Settings {
        dir: PathBuf,
        browser: Option<String>,
    },
}

/// Runs lookups and downloads off the interface thread.
pub struct Downloads {
    tx: Sender<Cmd>,
    running: Running,
}

/// The downloads under way, shared so that dropping `Downloads` can stop them.
type Running = Arc<Mutex<Vec<(u32, Cancel)>>>;

impl Drop for Downloads {
    /// yt-dlp runs in its own process group, so it outlives ytcut unless stopped here.
    fn drop(&mut self) {
        for (_, c) in self.running.lock().unwrap().iter() {
            c.cancel();
        }
    }
}

impl Downloads {
    pub fn start(out: Sender<Msg>, dir: PathBuf, browser: Option<String>) -> Downloads {
        let (tx, rx) = mpsc::channel();
        let running = Running::default();
        let shared = running.clone();
        thread::Builder::new()
            .name("downloads".into())
            .spawn(move || manage(rx, shared, out, dir, browser))
            .expect("could not start the downloads thread");
        Downloads { tx, running }
    }
    pub fn look_up(&self, url: String) {
        let _ = self.tx.send(Cmd::LookUp(url));
    }
    pub fn download(&self, req: DownloadRequest) {
        let _ = self.tx.send(Cmd::Start(req));
    }
    pub fn cancel(&self, id: u32) {
        let _ = self.tx.send(Cmd::Cancel(id));
    }
    /// Save part of a song as a new song; see `native::cut`.
    pub fn cut(&self, path: PathBuf, start: f64, end: f64, fetch: bool, convert: bool) {
        let _ = self.tx.send(Cmd::Cut {
            path,
            start,
            end,
            fetch,
            convert,
        });
    }
    pub fn settings(&self, dir: PathBuf, browser: Option<String>) {
        let _ = self.tx.send(Cmd::Settings { dir, browser });
    }
}

fn manage(
    rx: Receiver<Cmd>,
    running: Running,
    out: Sender<Msg>,
    mut dir: PathBuf,
    mut browser: Option<String>,
) {
    let tools: Arc<Mutex<Option<Tools>>> = Arc::default();
    let tools_dir = store::data_dir().join("tools");
    // Helpers that are already there are ready at once, without the network.
    {
        let (tools, out, dir) = (tools.clone(), out.clone(), tools_dir.clone());
        thread::spawn(move || {
            let mut t = tools.lock().unwrap();
            if t.is_none() {
                if let Some(found) = tools::ready(&dir) {
                    *t = Some(found);
                    let _ = out.send(Msg::ToolsReady);
                }
            }
        });
    }
    let get_tools = {
        let (tools, out, tools_dir) = (tools.clone(), out.clone(), tools_dir.clone());
        move || -> Result<Tools, String> {
            let mut t = tools.lock().unwrap();
            if let Some(found) = &*t {
                return Ok(found.clone());
            }
            let r = tools::prepare(&tools_dir, &mut |list| {
                let _ = out.send(Msg::Helpers(list.to_vec()));
            })
            .map_err(|e| {
                format!(
                    "The helper programs could not be set up: {}. Check the network, then try again.",
                    e.chain()
                        .map(|c| c.to_string())
                        .collect::<Vec<_>>()
                        .join(": ")
                )
            })?;
            *t = Some(r.clone());
            let _ = out.send(Msg::ToolsReady);
            Ok(r)
        }
    };
    let mut waiting: VecDeque<DownloadRequest> = VecDeque::new();
    loop {
        // Wake for commands, and for finished downloads to start waiting ones.
        let cmd = match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(c) => Some(c),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            // `Downloads` was dropped, and stopped the running ones.
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        match cmd {
            Some(Cmd::LookUp(url)) => {
                let out = out.clone();
                let get = get_tools.clone();
                let browser = browser.clone();
                thread::spawn(move || {
                    let r = get().and_then(|t| look_up(&t, &url, browser.as_deref()));
                    let _ = out.send(match r {
                        Ok(info) => Msg::LinkInfo(info),
                        Err(reason) => Msg::LinkFailed { url, reason },
                    });
                });
            }
            Some(Cmd::Start(req)) => waiting.push_back(req),
            Some(Cmd::Cut {
                path,
                start,
                end,
                fetch,
                convert,
            }) => {
                let (tools, out, tools_dir) = (tools.clone(), out.clone(), tools_dir.clone());
                thread::spawn(move || {
                    let msg = cut_song(&tools, &tools_dir, &out, &path, start, end, fetch, convert);
                    let _ = out.send(msg);
                });
            }
            Some(Cmd::Cancel(id)) => {
                waiting.retain(|r| r.id != id);
                if let Some((_, c)) = running.lock().unwrap().iter().find(|(r, _)| *r == id) {
                    c.cancel();
                }
            }
            Some(Cmd::Settings { dir: d, browser: b }) => {
                dir = d;
                browser = b;
            }
            None => {}
        }
        while running.lock().unwrap().len() < MAX_RUNNING {
            let Some(req) = waiting.pop_front() else {
                break;
            };
            let cancel = Cancel::default();
            running.lock().unwrap().push((req.id, cancel.clone()));
            let (out, running, get, dir, browser) = (
                out.clone(),
                running.clone(),
                get_tools.clone(),
                dir.clone(),
                browser.clone(),
            );
            thread::spawn(move || {
                let _ = out.send(Msg::JobStarted(req.id));
                let id = req.id;
                let r = get().and_then(|t| {
                    let logs = store::cache_dir().join("logs");
                    download(&t, &dir, &logs, &req, browser.as_deref(), &cancel, |p| {
                        let _ = out.send(Msg::JobProgress { id, progress: p });
                    })
                });
                let _ = out.send(match r {
                    Ok(path) => Msg::JobDone { id, path },
                    Err(message) => Msg::JobFailed { id, message },
                });
                running.lock().unwrap().retain(|(r, _)| *r != id);
            });
        }
    }
}

/// Find ffmpeg, or fetch it when allowed, and cut the song.
#[allow(clippy::too_many_arguments)] // what to cut, and how
fn cut_song(
    tools: &Mutex<Option<Tools>>,
    tools_dir: &Path,
    out: &Sender<Msg>,
    path: &Path,
    start: f64,
    end: f64,
    fetch: bool,
    convert: bool,
) -> Msg {
    let ffmpeg = {
        // Holding the lock keeps a download from fetching ffmpeg at the
        // same moment.
        let t = tools.lock().unwrap();
        match t.as_ref().map(|t| t.ffmpeg.clone()).filter(|p| p.is_file()) {
            Some(p) => p,
            None => match tools::ffmpeg(tools_dir) {
                Some(p) => p,
                None if !fetch => return Msg::CutNeedsFfmpeg,
                None => {
                    let r = tools::get_ffmpeg(tools_dir, &mut |list| {
                        let _ = out.send(Msg::Helpers(list.to_vec()));
                    });
                    let _ = out.send(Msg::Helpers(Vec::new()));
                    match r {
                        Ok(p) => p,
                        Err(e) => {
                            return Msg::CutFailed(format!(
                                "ffmpeg could not be fetched: {e:#}. Check the network, then try again."
                            ))
                        }
                    }
                }
            },
        }
    };
    match super::cut::cut(&ffmpeg, path, start, end, None, convert) {
        Ok((path, title)) => Msg::CutSaved { path, title },
        Err(super::cut::Error::NeedsConversion) => Msg::CutNeedsConversion,
        Err(super::cut::Error::Failed(reason)) => Msg::CutFailed(reason),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod fake;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_temp_folders_go_and_running_ones_stay() {
        let out = std::env::temp_dir().join(format!("ytcut-temp-{}", std::process::id()));
        let running = TempDir::create(&out).unwrap();
        let stale = out.join(TEMP_DIR).join("1-0");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join(OWNER_LOCK), "").unwrap();
        fs::write(stale.join("part.m4a.part"), "x").unwrap();

        clean_stale_temp(&out);
        assert!(running.path.is_dir());
        assert!(!stale.exists());

        let path = running.path.clone();
        drop(running);
        assert!(!path.exists());
        fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn finite_rejects_nan_and_infinity() {
        assert_eq!(finite("12.5"), Some(12.5));
        assert_eq!(finite("NaN"), None);
        assert_eq!(finite("inf"), None);
        assert_eq!(finite("N/A"), None);
    }

    #[test]
    fn yt_dlp_errors_become_sentences() {
        let cases = [
            ("ERROR: [youtube] abc: Private video. Sign in if you've been granted access", "That video is private."),
            ("ERROR: [youtube] abc: Video unavailable. This video has been removed by the uploader", "That video was removed."),
            ("ERROR: [youtube] abc: The uploader has not made this video available in your country", "That video is blocked in your country."),
            ("ERROR: [youtube] abc: Sign in to confirm your age. This video may be inappropriate", "That video is age-restricted."),
            ("ERROR: [youtube] abc: Sign in to confirm you\u{2019}re not a bot. Use --cookies-from-browser", "YouTube asks for a sign-in"),
            ("ERROR: Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>", "No connection"),
            ("ERROR: unable to write data: [Errno 28] No space left on device", "The disk is full"),
            ("ERROR: [youtube] abc: Requested format is not available", "out of date"),
            ("ERROR: [youtube] abc: Unable to download API page: ('Unable to connect to proxy', OSError('Tunnel connection failed: 403 Forbidden')); please report this issue on https://github.com/yt-dlp/yt-dlp/issues", "No connection"),
        ];
        for (line, want) in cases {
            let line = line.replace("\\u{2019}", "\u{2019}");
            let got = explain(&line, None).0;
            assert!(got.contains(want), "{line} -> {got}");
        }
        assert_eq!(
            explain(
                "ERROR: [generic] Something odd happened. Use --cookies",
                None
            )
            .0,
            "Something odd happened."
        );
    }

    #[test]
    fn links_are_read_for_start_times_and_playlists() {
        let l = parse_link("https://www.youtube.com/watch?v=abcdefghijk&t=90s").unwrap();
        assert_eq!(l.start, Some(90.0));
        assert!(!l.playlist);
        let l = parse_link("https://youtu.be/abcdefghijk?t=1m30s").unwrap();
        assert_eq!(l.start, Some(90.0));
        let l = parse_link("https://youtube.com/shorts/abcdefghijk").unwrap();
        assert_eq!(l.id.as_deref(), Some("abcdefghijk"));
        let l = parse_link("https://music.youtube.com/watch?v=abcdefghijk&list=PL1").unwrap();
        assert!(l.playlist);
        assert_eq!(
            parse_link("https://www.youtube.com/playlist?list=PL1").unwrap_err(),
            "Playlists are not supported. Paste the link of one video."
        );
        assert!(parse_link("https://example.com/x").is_err());
    }
}
