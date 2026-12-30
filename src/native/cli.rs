//! The command line: the interface by default, and commands for scripts.

use std::io::{stdout, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use clap::{CommandFactory, Parser, Subcommand};

use crate::app::{self, App, DownloadRequest, Init, Msg, SavedState, Settings};
use crate::keys::{Key, KeyPress};
use crate::native::{
    background, control, doctor, downloads, library, store, term, tools, update, Exit, Outside,
};
use crate::queue::Repeat;
use crate::text;
use serde_json::{json, Value};

#[derive(Parser)]
#[command(
    name = "ytcut",
    version,
    about = "A music player for the terminal that adds songs from YouTube"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    #[command(flatten)]
    pub folder: Folder,
}

/// `--out`, only on the commands that use the music folder, so that help
/// does not list it where it changes nothing.
#[derive(clap::Args, Default)]
pub struct Folder {
    /// Music folder (default: the one in settings, or your Music folder)
    #[arg(long = "out", value_name = "FOLDER")]
    pub out: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Download the audio of a YouTube video into the music folder
    Add {
        /// YouTube link
        url: String,
        /// Song title (default: the video's title)
        #[arg(long)]
        name: Option<String>,
        /// Artist (default: none)
        #[arg(long)]
        artist: Option<String>,
        /// Keep from here, for example 90 or 1:30
        #[arg(long)]
        start: Option<String>,
        /// Keep until here, for example 2:00
        #[arg(long)]
        end: Option<String>,
        #[command(flatten)]
        folder: Folder,
    },
    /// Save part of a song as a new song; the original stays as it is
    Cut {
        /// The song: a file name in the music folder, or a path
        file: String,
        /// Keep from here, for example 27 or 0:27.5
        #[arg(long)]
        start: String,
        /// Keep until here (default: the end of the song)
        #[arg(long)]
        end: Option<String>,
        /// Name of the new song (default: the song's name and the part kept)
        #[arg(long)]
        name: Option<String>,
        /// Convert the audio when the file cannot be cut without it
        #[arg(long)]
        convert: bool,
        #[command(flatten)]
        folder: Folder,
    },
    /// Play songs, or the whole folder, without the interface
    Play {
        /// Songs to play: file names in the music folder, or paths
        files: Vec<String>,
        /// Play in random order
        #[arg(long, short)]
        shuffle: bool,
        /// Start at this position in the first song, for example 1:30
        #[arg(long)]
        start: Option<String>,
        /// Keep playing after the terminal closes; stop with `ytcut stop`
        #[arg(long)]
        background: bool,
        /// Carry on from the interface, with what it left in this file
        #[arg(long, hide = true, value_name = "FILE")]
        handover: Option<PathBuf>,
        #[command(flatten)]
        folder: Folder,
    },
    /// Pause the background player
    Pause,
    /// Play the next song in the background player
    Next,
    /// Show what the background player plays
    Status {
        /// Print JSON, for status bars
        #[arg(long)]
        json: bool,
    },
    /// Stop the background player
    Stop,
    /// List the songs in the music folder
    List {
        #[command(flatten)]
        folder: Folder,
    },
    /// Show a video's title and length without downloading
    Info {
        /// YouTube link
        url: String,
    },
    /// Delete a song from the music folder
    Rm {
        /// File name of the song
        name: String,
        #[command(flatten)]
        folder: Folder,
    },
    /// Check the helper programs, the sound and the folders
    Doctor {
        #[command(flatten)]
        folder: Folder,
    },
    /// Print shell completions for bash, zsh, fish, elvish or powershell
    Completions {
        /// bash, zsh, fish, elvish or powershell
        shell: clap_complete::Shell,
    },
    /// Print the manual page (roff)
    #[command(hide = true)]
    Man,
    /// ytcut is updated by the way it was installed; this says how
    #[command(hide = true)]
    Update {
        #[arg(hide = true)]
        version: Option<String>,
    },
}

impl Cli {
    /// The music folder given with `--out`, before the command or after it.
    fn music_folder(&self) -> Option<PathBuf> {
        let after = match &self.command {
            Some(
                Commands::Add { folder, .. }
                | Commands::Cut { folder, .. }
                | Commands::Play { folder, .. }
                | Commands::List { folder }
                | Commands::Rm { folder, .. }
                | Commands::Doctor { folder },
            ) => folder.out.clone(),
            _ => None,
        };
        after.or_else(|| self.folder.out.clone())
    }
}

pub fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("ytcut: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    // These two only print, so they work without a home folder (as when a
    // package is built).
    match cli.command {
        Some(Commands::Completions { shell }) => {
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, "ytcut", &mut std::io::stdout());
            return Ok(ExitCode::SUCCESS);
        }
        Some(Commands::Man) => {
            clap_mangen::Man::new(Cli::command()).render(&mut std::io::stdout())?;
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    let settings = store::load_settings(cli.music_folder());
    match cli.command {
        Some(Commands::Completions { .. } | Commands::Man) => {}
        None => {
            std::fs::create_dir_all(&settings.library_dir).ok();
            let data = background::data_dir()?;
            let Some(_lock) = single_instance(&data)? else {
                bail!("already open in another terminal");
            };
            term::run(settings)?;
        }
        Some(Commands::Add {
            url,
            name,
            artist,
            start,
            end,
            ..
        }) => return add(&settings, url, name, artist, start, end),
        Some(Commands::Play {
            files,
            shuffle,
            start,
            background,
            handover,
            ..
        }) => {
            let addr = control::Address::for_user();
            if handover.is_none() {
                if files.is_empty() && !shuffle && start.is_none() && !background {
                    // `ytcut play` alone carries on with a paused background player.
                    if let Some(v) = control::call(&addr, "play")? {
                        if v["ok"] == true {
                            let s = control::call(&addr, "status")?.unwrap_or_default();
                            println!("{}", control::status_line(&s));
                            return Ok(ExitCode::SUCCESS);
                        }
                    }
                }
                // There is one player: new songs replace what plays in the background.
                control::stop(&addr)?;
            }
            let from = match start.as_deref().map(text::parse_time) {
                Some(Err(e)) => bail!("{e}"),
                Some(Ok(t)) => t.unwrap_or(0.0),
                None => 0.0,
            };
            let paths = files
                .iter()
                .map(|f| resolve(&settings.library_dir, f))
                .collect::<Result<Vec<_>>>()?;
            if background {
                background::spawn_play(&settings.library_dir, &paths, shuffle, start.as_deref())?;
                println!("Playing in the background. Stop it with: ytcut stop");
                return Ok(ExitCode::SUCCESS);
            }
            return play(&settings, paths, shuffle, handover, from);
        }
        Some(Commands::Stop) => {
            if control::stop(&control::Address::for_user())? {
                println!("Stopped.");
            } else {
                println!("Nothing was playing in the background.");
            }
        }
        Some(Commands::Pause) => return remote_command("pause"),
        Some(Commands::Next) => return remote_command("next"),
        Some(Commands::Status { json }) => {
            let v = control::call(&control::Address::for_user(), "status")?;
            if json {
                let mut v = v.unwrap_or_else(|| json!({"running": false, "playing": false}));
                if let Some(o) = v.as_object_mut() {
                    o.remove("ok");
                }
                println!("{v}");
            } else {
                match v {
                    Some(v) => println!("{}", control::status_line(&v)),
                    None => println!("Nothing is playing in the background."),
                }
            }
        }
        Some(Commands::Doctor { .. }) => return Ok(doctor::run(&settings)),
        Some(Commands::List { .. }) => {
            let songs = library::list(&settings.library_dir)
                .with_context(|| format!("could not read {}", settings.library_label))?;
            if songs.is_empty() {
                eprintln!("No songs in {} yet.", settings.library_label);
            }
            for p in songs {
                println!("{}", p.file_name().unwrap_or_default().to_string_lossy());
            }
        }
        Some(Commands::Cut {
            file,
            start,
            end,
            name,
            convert,
            ..
        }) => return cut(&settings, &file, &start, end.as_deref(), name, convert),
        Some(Commands::Info { url }) => {
            let tools = helpers()?;
            let info = downloads::look_up(&tools, &url, settings.sign_in.as_deref())
                .map_err(|e| anyhow!(e))?;
            println!("Title: {}", info.title);
            if !info.channel.is_empty() {
                println!("Artist: {}", info.channel);
            }
            if let Some(d) = info.duration {
                println!("Length: {}", text::time(d));
            }
        }
        Some(Commands::Rm { name, .. }) => {
            let path = library::find(&settings.library_dir, &name).map_err(|e| anyhow!(e))?;
            library::delete(&path).map_err(|e| anyhow!(e))?;
            println!("Deleted {name}.");
        }
        Some(Commands::Update { .. }) => {
            println!(
                "ytcut no longer updates itself. Update it {}.",
                match update::this_install() {
                    update::Install::Cargo => "with: cargo install ytcut --locked".to_string(),
                    other => update::how_to_update(other),
                }
            );
            println!("Its own copy of yt-dlp is kept up to date before downloads.");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `ytcut pause` and `ytcut next`, for keys in a window manager.
fn remote_command(cmd: &str) -> Result<ExitCode> {
    match control::call(&control::Address::for_user(), cmd)? {
        Some(v) if v["ok"] == true => Ok(ExitCode::SUCCESS),
        Some(v) => bail!("{}", v["error"].as_str().unwrap_or("the player said no")),
        None => {
            eprintln!("Nothing is playing in the background.");
            Ok(ExitCode::FAILURE)
        }
    }
}

/// A song named on the command line: a path, or a file in the music folder.
fn resolve(dir: &Path, f: &str) -> Result<PathBuf> {
    let p = Path::new(f);
    if p.is_file() {
        return Ok(std::path::absolute(p)?);
    }
    library::find(dir, f).map_err(|e| anyhow!(e))
}

/// The helper programs, fetched if needed with progress on stderr.
fn helpers() -> Result<tools::Tools> {
    tools::prepare(
        &store::data_dir().join("tools"),
        &mut show_progress("The first download needs"),
    )
    .context("the helper programs could not be set up. Check the network, then try again")
}

/// Progress of helper downloads on stderr: one changing line on a
/// terminal, a line per finished helper when piped. `why` starts the first
/// line, as in "The first download needs yt-dlp and ffmpeg."
fn show_progress(why: &str) -> impl FnMut(&[app::Helper]) + '_ {
    let tty = std::io::stderr().is_terminal();
    let mut told: Vec<String> = Vec::new();
    let mut intro = false;
    let mut last = String::new();
    move |list| {
        if !intro {
            intro = true;
            let names: Vec<&str> = list.iter().map(|h| h.name.as_str()).collect();
            eprintln!("{why} {}. This happens once.", names.join(" and "));
        }
        for h in list {
            if h.finished && !told.contains(&h.name) {
                told.push(h.name.clone());
                if tty {
                    eprint!("\r\x1b[2K");
                }
                eprintln!("Got {}.", h.name);
            } else if !h.finished && tty && h.done > 0 {
                let mb = |b: u64| (b as f64 / 1e6).round() as u64;
                let line = match h.total {
                    Some(t) => format!("Getting {} {} of {} MB", h.name, mb(h.done), mb(t)),
                    None => format!("Getting {} {} MB", h.name, mb(h.done)),
                };
                if line != last {
                    eprint!("\r\x1b[2K{line}");
                    last = line;
                }
            }
        }
    }
}

/// `ytcut cut`: save part of a song as a new song.
fn cut(
    settings: &Settings,
    file: &str,
    start: &str,
    end: Option<&str>,
    name: Option<String>,
    convert: bool,
) -> Result<ExitCode> {
    let path = resolve(&settings.library_dir, file)?;
    let time = |s: &str| -> Result<f64> {
        text::parse_time(s)
            .map_err(|e| anyhow!(e))?
            .ok_or_else(|| anyhow!("give a time, for example 1:30"))
    };
    let start = time(start)?;
    let len = library::read_tags(&path).duration;
    let end = match end {
        Some(e) => time(e)?,
        None => len.context("ytcut cannot tell how long this song is; give --end")?,
    };
    if end <= start {
        bail!("End is before start.");
    }
    if end - start < app::MIN_CUT {
        bail!("The part to keep must be at least one second long.");
    }
    if let Some(len) = len {
        if end > len + 0.5 {
            bail!("The song is only {} long.", text::time(len));
        }
    }
    let ffmpeg = tools::get_ffmpeg(
        &store::data_dir().join("tools"),
        &mut show_progress("Cutting needs"),
    )
    .context("ffmpeg could not be fetched. Check the network, then try again")?;
    match crate::native::cut::cut(&ffmpeg, &path, start, end, name.as_deref(), convert) {
        Ok((path, _)) => {
            println!("{}", path.display());
            Ok(ExitCode::SUCCESS)
        }
        Err(crate::native::cut::Error::NeedsConversion) => {
            eprintln!(
                "ytcut: this file can only be cut by converting it, which loses a little quality. \
                 Run the same command with --convert to do that."
            );
            Ok(ExitCode::FAILURE)
        }
        Err(crate::native::cut::Error::Failed(e)) => {
            eprintln!("ytcut: {e}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn single_instance(data: &Path) -> std::io::Result<Option<std::fs::File>> {
    let file = std::fs::File::create(data.join("ytcut.lock"))?;
    Ok(file.try_lock().is_ok().then_some(file))
}

fn add(
    settings: &Settings,
    url: String,
    name: Option<String>,
    artist: Option<String>,
    start: Option<String>,
    end: Option<String>,
) -> Result<ExitCode> {
    let time = |s: Option<String>| -> Result<Option<f64>> {
        match s {
            Some(s) => text::parse_time(&s).map_err(|e| anyhow!(e)),
            None => Ok(None),
        }
    };
    let link = downloads::parse_link(&url).map_err(|e| anyhow!(e))?;
    let start = time(start)?.or(link.start);
    let end = time(end)?;
    if let (Some(s), Some(e)) = (start, end) {
        if e <= s {
            bail!("End is before start.");
        }
    }
    if link.playlist {
        eprintln!("This link is part of a playlist. Only the one video is downloaded.");
    }
    std::fs::create_dir_all(&settings.library_dir)
        .with_context(|| format!("could not create {}", settings.library_label))?;
    downloads::clean_stale_temp(&settings.library_dir);
    let tty = std::io::stderr().is_terminal();
    let tools = helpers()?;
    let req = DownloadRequest {
        id: std::process::id(),
        url,
        title: name.unwrap_or_default(),
        artist: artist.unwrap_or_default(),
        start,
        end,
    };
    let cancel = downloads::Cancel::default();
    let mut last = -1i64;
    let r = downloads::download(
        &tools,
        &settings.library_dir,
        &store::cache_dir().join("logs"),
        &req,
        settings.sign_in.as_deref(),
        &cancel,
        |p| {
            let pct = (p * 100.0) as i64;
            if tty {
                eprint!("\rDownloading {pct:3}%");
            } else if pct / 25 != last / 25 {
                eprintln!("Downloading {pct}%");
            }
            last = pct;
        },
    );
    if tty {
        eprint!("\r                 \r");
    }
    match r {
        Ok(path) => {
            println!("{}", path.display());
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            eprintln!("ytcut: {e}");
            Ok(ExitCode::FAILURE)
        }
    }
}

static TERMINATE: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
fn on_terminate() {
    extern "C" fn handle(_: libc::c_int) {
        TERMINATE.store(true, Ordering::SeqCst);
    }
    // SAFETY: the handler only stores to an atomic.
    unsafe {
        libc::signal(libc::SIGTERM, handle as *const () as libc::sighandler_t);
        libc::signal(libc::SIGHUP, handle as *const () as libc::sighandler_t);
    }
}

#[cfg(not(unix))]
fn on_terminate() {}

/// What the player waits for: its own messages, and calls from other ytcuts.
enum Event {
    App(Msg),
    Call(control::Call),
}

/// `ytcut play`: the same engine and queue as the interface, without a
/// screen. It answers on the control socket, so `ytcut status`, `next`,
/// `pause` and the interface can find it. `handover` carries on from the
/// interface.
fn play(
    settings: &Settings,
    files: Vec<PathBuf>,
    shuffle: bool,
    handover: Option<PathBuf>,
    from: f64,
) -> Result<ExitCode> {
    let daemon = std::env::var_os("YTCUT_DAEMON").is_some();
    on_terminate();
    let handover = match handover {
        Some(file) => {
            let text = std::fs::read_to_string(&file);
            let _ = std::fs::remove_file(&file);
            let h = text
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .and_then(control::from_json)
                .context("the interface left nothing to carry on with")?;
            Some(h)
        }
        None => None,
    };
    let saved = store::load_state();
    let state = match &handover {
        Some(h) => h.state.clone(),
        None => SavedState {
            shuffle,
            // Songs named on the command line play once; the whole folder repeats.
            repeat: if files.is_empty() {
                Repeat::All
            } else {
                Repeat::Off
            },
            volume: saved.volume,
            song: None,
            position: 0.0,
        },
    };
    let list = if files.is_empty() {
        library::list(&settings.library_dir)
            .with_context(|| format!("could not read {}", settings.library_label))?
    } else {
        files
    };
    if list.is_empty() {
        println!(
            "No songs in {} yet. Add one with: ytcut add LINK",
            settings.library_label
        );
        return Ok(ExitCode::SUCCESS);
    }

    let (events, rx) = mpsc::channel::<Event>();
    let (tx, msgs) = mpsc::channel::<Msg>();
    {
        let events = events.clone();
        std::thread::spawn(move || {
            for m in msgs {
                if events.send(Event::App(m)).is_err() {
                    return;
                }
            }
        });
    }
    let addr = control::Address::for_user();
    let _server = {
        let events = std::sync::Mutex::new(events.clone());
        match control::serve(&addr, move |c| {
            let _ = events.lock().unwrap().send(Event::Call(c));
        }) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                bail!("another ytcut is already playing; stop it with: ytcut stop")
            }
            // Without the socket, the shell cannot reach a background player.
            Err(e) if daemon => return Err(e).context("could not open the control socket"),
            Err(_) => None,
        }
    };

    let mut outside = Outside::start(tx.clone(), settings);
    outside.save_state = handover.is_some();
    let carry_on = handover.is_some();
    let mut app = App::new(Init {
        settings: settings.clone(),
        state,
        handover,
        seed: term::seed(),
        no_color: true,
        width: 80,
        height: 24,
    });
    let mut fx = app.start();
    fx.retain(|e| !matches!(e, app::Effect::ScanLibrary(_)));
    outside.run(fx);
    let dir = settings.library_dir.clone();
    let mut fx = app::update(
        &mut app,
        Msg::Library {
            dir,
            files: list.clone(),
        },
    );
    let tags: Vec<_> = list.iter().map(|p| library::read_tags(p)).collect();
    fx.extend(app::update(&mut app, Msg::Tags(tags)));
    let first = |c: char| Msg::Key(KeyPress::ch(c));
    if carry_on {
        // The handover already started the song.
    } else if shuffle {
        fx.extend(app::update(&mut app, first('x')));
    } else {
        fx.extend(app::update(&mut app, Msg::Key(KeyPress::plain(Key::Enter))));
        if from > 0.0 {
            fx.extend(app::update(
                &mut app,
                Msg::Started {
                    path: list[0].clone(),
                    duration: None,
                },
            ));
        }
    }
    outside.run(fx);
    if from > 0.0 && !carry_on {
        outside.run(vec![app::Effect::Seek(from)]);
    }

    let tty = !daemon && std::io::stdin().is_terminal() && stdout().is_terminal();
    if tty {
        crossterm::terminal::enable_raw_mode()?;
        let keys = tx.clone();
        std::thread::spawn(move || loop {
            match crossterm::event::read() {
                Ok(crossterm::event::Event::Key(k)) => {
                    if let Some(k) = term::key(k) {
                        if keys.send(Msg::Key(k)).is_err() {
                            return;
                        }
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
        });
        print!("space pause, n next, p back, ← → seek, q stop\r\n");
    }
    let begun = Instant::now();
    let mut last_save = Instant::now();
    let mut shown = String::new();
    // Whether sound has started, so that a takeover knows when to let go.
    let mut started = false;
    let mut released = false;
    let code = loop {
        let msg = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Event::App(m)) => m,
            Ok(Event::Call(c)) => {
                let (answer, exit) = remote(&mut app, &mut outside, &c.cmd, started);
                let _ = c.reply.send(answer);
                if c.cmd == "release" {
                    released = true;
                }
                if exit {
                    break ExitCode::SUCCESS;
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => Msg::Tick(begun.elapsed().as_secs_f64()),
            Err(RecvTimeoutError::Disconnected) => break ExitCode::FAILURE,
        };
        if matches!(msg, Msg::Started { .. }) {
            started = true;
        }
        // In this mode q and Ctrl+C stop at once, whatever the interface would ask.
        if let Msg::Key(k) = &msg {
            if k.key == Key::Char('q') || k.key == Key::Esc || (k.ctrl && k.key == Key::Char('c')) {
                break ExitCode::SUCCESS;
            }
        }
        let fx = app::update(&mut app, msg);
        if let Some(Exit::Quit(_) | Exit::Detach(_)) = outside.run(fx) {
            break ExitCode::SUCCESS;
        }
        if TERMINATE.load(Ordering::SeqCst) {
            break ExitCode::SUCCESS;
        }
        if outside.save_state && app.playing && last_save.elapsed() > Duration::from_secs(5) {
            last_save = Instant::now();
            let _ = store::save_state(&app.saved_state());
        }
        if !app.playing && app.queue.is_finished() {
            break ExitCode::SUCCESS;
        }
        if tty {
            let line = status_line(&app);
            if line != shown {
                print!("\r\x1b[2K{line}");
                let _ = stdout().flush();
                shown = line;
            }
        }
    };
    // After a release the interface owns the music and saves it itself.
    if outside.save_state && !released {
        let _ = store::save_state(&app.saved_state());
    }
    if tty {
        let _ = crossterm::terminal::disable_raw_mode();
        println!();
    }
    Ok(code)
}

/// Answer a call from another ytcut. The flag says whether to stop playing.
fn remote(app: &mut App, outside: &mut Outside, cmd: &str, started: bool) -> (Value, bool) {
    let ok = json!({"ok": true});
    let r = match cmd {
        "status" => return (control::status(app, started), false),
        "handover" => {
            let h = control::to_json(&app.handover());
            return (json!({"ok": true, "handover": h}), false);
        }
        "release" => return (ok, true),
        "pause" => app::Remote::Pause,
        "play" => app::Remote::Play,
        "next" => app::Remote::Next,
        "stop" => app::Remote::Stop,
        _ => return (json!({"ok": false, "error": "unknown command"}), false),
    };
    let fx = app::update(app, Msg::Remote(r));
    let exit = outside.run(fx).is_some();
    (ok, exit)
}

fn status_line(app: &App) -> String {
    let Some(song) = app.current() else {
        return String::new();
    };
    let mark = if app.playing { "▶" } else { "‖" };
    let len = app
        .length()
        .map(|l| format!(" / {}", text::time(l)))
        .unwrap_or_default();
    let who = if song.artist.is_empty() {
        song.title.clone()
    } else {
        format!("{}, {}", song.title, song.artist)
    };
    let line = format!("{mark} {}{len}  {who}", text::time(app.position));
    let w = crossterm::terminal::size()
        .map(|s| s.0 as usize)
        .unwrap_or(80);
    text::fit(&line, w.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line under "Commands" in the README must be a command that
    /// parses, with its optional parts filled in. `ytcut pause | next` is
    /// read as `ytcut pause` and `ytcut next`.
    #[test]
    fn readme_quick_commands_parse() {
        let readme = include_str!("../../README.md");
        let block = readme
            .split("## Commands")
            .nth(1)
            .and_then(|r| r.split("```").nth(1))
            .expect("README has a Commands block");
        let mut checked = 0;
        for line in block.lines().skip(1) {
            let command = line.split('#').next().unwrap_or_default().trim();
            for one in command.split(" | ").filter(|c| !c.is_empty()) {
                let one = if one.starts_with("ytcut ") {
                    one.to_string()
                } else {
                    format!("ytcut {one}")
                };
                let args: Vec<String> = one
                    .split_whitespace()
                    .map(|w| {
                        let w = w.trim_matches(|c| c == '[' || c == ']');
                        match w {
                            "<URL>" => "https://youtu.be/abcdefghijk".into(),
                            "<NAME>" | "FILES..." => "song.m4a".into(),
                            "N" => "Name".into(),
                            w => w.into(),
                        }
                    })
                    .collect();
                if let Err(e) = Cli::try_parse_from(&args) {
                    panic!("README: `{one}` does not parse: {e}");
                }
                checked += 1;
            }
        }
        assert!(checked >= 8, "only {checked} commands found");
    }

    /// `--out` works before or after the commands that use the music
    /// folder, and the others neither take it nor list it.
    #[test]
    fn out_only_where_it_is_used() {
        let folder = |args: &[&str]| Cli::try_parse_from(args).unwrap().music_folder();
        let x = Some(PathBuf::from("x"));
        assert_eq!(folder(&["ytcut", "--out", "x", "list"]), x);
        assert_eq!(folder(&["ytcut", "list", "--out", "x"]), x);
        assert_eq!(folder(&["ytcut", "add", "u", "--out", "x"]), x);
        assert_eq!(folder(&["ytcut", "--out", "x"]), x);
        for c in ["stop", "pause", "next", "status"] {
            assert!(
                Cli::try_parse_from(["ytcut", c, "--out", "x"]).is_err(),
                "{c}"
            );
            let help = Cli::command()
                .find_subcommand_mut(c)
                .unwrap()
                .render_help()
                .to_string();
            assert!(!help.contains("--out"), "{c} lists --out");
        }
    }
}
