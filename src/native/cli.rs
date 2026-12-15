//! The command line: the interface by default, and commands for scripts.

use std::io::{stdout, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand};

use crate::app::{self, App, DownloadRequest, Init, Msg, SavedState, Settings};
use crate::keys::{Key, KeyPress};
use crate::native::{background, downloads, library, store, term, tools, update, Exit, Outside};
use crate::queue::Repeat;
use crate::text;

#[derive(Parser)]
#[command(
    name = "ytcut",
    version,
    about = "A music player for the terminal that adds songs from YouTube"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Music folder (default: the one in settings, or your Music folder)
    #[arg(long, global = true, value_name = "FOLDER")]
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
        /// Continue where ytcut stopped last time
        #[arg(long, hide = true)]
        resume: bool,
    },
    /// Stop the background player
    Stop,
    /// List the songs in the music folder
    List,
    /// Show a video's title and length without downloading
    Info {
        /// YouTube link
        url: String,
    },
    /// Delete a song from the music folder
    Rm {
        /// File name of the song
        name: String,
    },
    /// Update yt-dlp and ytcut
    Update {
        /// Version to install
        version: Option<String>,
    },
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
    let settings = store::load_settings(cli.out.clone());
    match cli.command {
        None => {
            std::fs::create_dir_all(&settings.library_dir).ok();
            let data = background::data_dir()?;
            let Some(_lock) = single_instance(&data)? else {
                bail!("ytcut is already open in another terminal");
            };
            term::run(settings)?;
        }
        Some(Commands::Add {
            url,
            name,
            artist,
            start,
            end,
        }) => return add(&settings, url, name, artist, start, end),
        Some(Commands::Play {
            files,
            shuffle,
            start,
            background,
            resume,
        }) => {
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
                background::spawn_play(&settings.library_dir, &paths, shuffle)?;
                println!("Playing in the background. Stop it with: ytcut stop");
                return Ok(ExitCode::SUCCESS);
            }
            return play(&settings, paths, shuffle, resume, from);
        }
        Some(Commands::Stop) => {
            if background::stop()? {
                println!("Stopped.");
            } else {
                println!("Nothing was playing in the background.");
            }
        }
        Some(Commands::List) => {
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
        Some(Commands::Rm { name }) => {
            let path = library::find(&settings.library_dir, &name).map_err(|e| anyhow!(e))?;
            library::delete(&path).map_err(|e| anyhow!(e))?;
            println!("Deleted {name}.");
        }
        Some(Commands::Update { version }) => {
            println!("Updating ytcut...");
            if let Ok(tools) = helpers() {
                print!("updating yt-dlp... ");
                let _ = stdout().flush();
                tools::update_yt_dlp(&tools);
                println!("done.");
            }
            update::manual_update(version.as_deref())?;
        }
    }
    Ok(ExitCode::SUCCESS)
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

/// `ytcut play`: the same engine and queue as the interface, without a screen.
fn play(
    settings: &Settings,
    files: Vec<PathBuf>,
    shuffle: bool,
    resume: bool,
    from: f64,
) -> Result<ExitCode> {
    let daemon = std::env::var_os("YTCUT_DAEMON").is_some();
    let _alive = if daemon {
        Some(background::mark_alive(&background::data_dir()?)?)
    } else {
        None
    };
    on_terminate();
    let saved = store::load_state();
    let state = if resume {
        saved
    } else {
        SavedState {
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
        }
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
    let (tx, rx) = mpsc::channel();
    let mut outside = Outside::start(tx.clone(), settings);
    outside.save_state = resume;
    let mut app = App::new(Init {
        settings: settings.clone(),
        state,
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
    if resume && app.current().is_some() {
        fx.extend(app::update(&mut app, first(' ')));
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
    if from > 0.0 && !resume {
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
    let started = Instant::now();
    let mut last_save = Instant::now();
    let mut shown = String::new();
    let code = loop {
        let msg = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => Msg::Tick(started.elapsed().as_secs_f64()),
            Err(RecvTimeoutError::Disconnected) => break ExitCode::FAILURE,
        };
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
        if resume && app.playing && last_save.elapsed() > Duration::from_secs(5) {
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
    if resume {
        let _ = store::save_state(&app.saved_state());
    }
    if tty {
        let _ = crossterm::terminal::disable_raw_mode();
        println!();
    }
    Ok(code)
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
