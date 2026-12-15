//! Where ytcut keeps things: settings in config.toml, playback state in the
//! state folder, caches in the cache folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::{SavedState, Settings, BROWSERS};
use crate::queue::Repeat;

fn home() -> Option<PathBuf> {
    dirs::home_dir()
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ytcut")
}

/// `~/.local/state/ytcut` on Linux; the local data folder elsewhere.
pub fn state_dir() -> PathBuf {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ytcut")
}

pub fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("ytcut")
}

/// Downloaded helper programs and the background player's lock.
pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ytcut")
}

/// The OS Music folder, or `~/Music`.
pub fn default_music_dir() -> PathBuf {
    dirs::audio_dir()
        .or_else(|| home().map(|h| h.join("Music")))
        .unwrap_or_else(|| PathBuf::from("Music"))
}

/// `~/x` to a full path.
pub fn expand(s: &str) -> PathBuf {
    let s = s.trim();
    match (
        s.strip_prefix("~/")
            .or(if s == "~" { Some("") } else { None }),
        home(),
    ) {
        (Some(rest), Some(h)) => h.join(rest),
        _ => PathBuf::from(s),
    }
}

/// A full path as people read it, with `~` for the home folder.
pub fn label(path: &Path) -> String {
    if let Some(h) = home() {
        if let Ok(rest) = path.strip_prefix(&h) {
            if rest.as_os_str().is_empty() {
                return "~".into();
            }
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ConfigFile {
    library_dir: Option<PathBuf>,
    /// The browser whose YouTube sign-in may be used. Absent: not allowed.
    browser: Option<String>,
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)
}

pub fn load_settings(folder: Option<PathBuf>) -> Settings {
    let file: ConfigFile = fs::read_to_string(config_dir().join("config.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    let dir = folder
        .map(|f| std::path::absolute(&f).unwrap_or(f))
        .or(file.library_dir)
        .unwrap_or_else(default_music_dir);
    let sign_in = file.browser.and_then(|b| {
        BROWSERS
            .iter()
            .find(|x| x.eq_ignore_ascii_case(&b))
            .map(|x| x.to_string())
    });
    Settings {
        library_label: label(&dir),
        library_dir: dir,
        sign_in,
    }
}

/// Check new settings and store them. The folder is created if missing.
pub fn save_settings(mut s: Settings) -> Result<Settings, String> {
    let dir = expand(&s.library_label);
    if dir.as_os_str().is_empty() {
        return Err("Type a folder first.".into());
    }
    if dir.exists() && !dir.is_dir() {
        return Err(format!("{} is a file, not a folder.", label(&dir)));
    }
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not use {}: {}.", label(&dir), plain_io(&e)))?;
    let dir = fs::canonicalize(&dir).unwrap_or(dir);
    s.library_label = label(&dir);
    s.library_dir = dir;
    let file = ConfigFile {
        library_dir: (s.library_dir != default_music_dir()).then(|| s.library_dir.clone()),
        browser: s.sign_in.as_ref().map(|b| b.to_lowercase()),
    };
    let text = toml::to_string_pretty(&file).unwrap_or_default();
    write_atomic(&config_dir().join("config.toml"), &text)
        .map_err(|e| format!("Could not save settings: {}.", plain_io(&e)))?;
    Ok(s)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct StateFile {
    shuffle: Option<bool>,
    repeat: Option<String>,
    volume: Option<u8>,
    song: Option<PathBuf>,
    position: Option<f64>,
}

pub fn load_state() -> SavedState {
    let d = SavedState::default();
    let Some(f) = fs::read_to_string(state_dir().join("state.toml"))
        .ok()
        .and_then(|t| toml::from_str::<StateFile>(&t).ok())
    else {
        return d;
    };
    SavedState {
        shuffle: f.shuffle.unwrap_or(d.shuffle),
        repeat: f
            .repeat
            .as_deref()
            .map(Repeat::from_name)
            .unwrap_or(d.repeat),
        volume: f.volume.unwrap_or(d.volume).min(100),
        song: f.song,
        position: f
            .position
            .filter(|p| p.is_finite() && *p >= 0.0)
            .unwrap_or(0.0),
    }
}

pub fn save_state(s: &SavedState) -> io::Result<()> {
    let f = StateFile {
        shuffle: Some(s.shuffle),
        repeat: Some(s.repeat.name().to_string()),
        volume: Some(s.volume),
        song: s.song.clone(),
        position: Some((s.position * 10.0).round() / 10.0),
    };
    write_atomic(
        &state_dir().join("state.toml"),
        &toml::to_string(&f).unwrap_or_default(),
    )
}

/// An I/O error in words, without the error code.
pub fn plain_io(e: &io::Error) -> String {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => "it does not exist".into(),
        PermissionDenied => "permission denied".into(),
        StorageFull => "the disk is full".into(),
        ReadOnlyFilesystem => "the disk is read-only".into(),
        _ => {
            let s = e.to_string();
            s.split(" (os error").next().unwrap_or(&s).to_lowercase()
        }
    }
}
