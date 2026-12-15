//! Saving part of a song as a new file with ffmpeg, keeping its tags and
//! cover. The original file is never changed.
//!
//! How each format is cut, chosen by measuring (see PROGRESS.md):
//! - m4a, m4b, aac and mp3 are copied without converting. m4a starts at
//!   the exact time (with an edit list), mp3 within about 5 ms; the end is
//!   rounded up to the next audio frame, about 21 ms over.
//! - ogg and oga are copied without converting, cut on the packets nearest
//!   to the times asked for; measured, the start was about 40 ms late.
//! - flac and wav are written again in the same lossless format, which
//!   loses nothing and is exact to the sample.
//! - Anything else, or a copy that ffmpeg refuses, needs converting, which
//!   loses a little quality; the person is asked first.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::app::range_label;
use crate::native::downloads::move_file;
use crate::native::library::{self, clean_name, free_name};

/// Why a cut was not saved.
#[derive(Debug, PartialEq)]
pub enum Error {
    /// The file can only be cut by converting it.
    NeedsConversion,
    Failed(String),
}

/// How a file is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    /// Copy the audio, seeking the input (exact start).
    CopySeekInput,
    /// Copy the audio, dropping packets on output (Ogg seeks badly).
    CopySeekOutput,
    /// Write again in a lossless codec.
    Lossless(&'static str),
    /// Convert, losing a little quality.
    Convert(&'static [&'static str]),
}

fn method(path: &Path, convert: bool) -> Option<Method> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let m = match ext.as_str() {
        "flac" => Method::Lossless("flac"),
        "wav" => Method::Lossless(wav_codec(path)),
        "m4a" | "m4b" | "aac" if convert => Method::Convert(&["-c:a", "aac", "-b:a", "256k"]),
        "mp3" if convert => Method::Convert(&["-c:a", "libmp3lame", "-q:a", "0"]),
        "ogg" | "oga" if convert => Method::Convert(&["-c:a", "libvorbis", "-q:a", "7"]),
        "m4a" | "m4b" | "aac" | "mp3" => Method::CopySeekInput,
        "ogg" | "oga" => Method::CopySeekOutput,
        _ => return None,
    };
    Some(m)
}

/// The PCM codec that keeps a WAV file's sample size.
fn wav_codec(path: &Path) -> &'static str {
    let bits = lofty::probe::Probe::open(path)
        .and_then(|p| p.read())
        .ok()
        .and_then(|f| {
            use lofty::prelude::*;
            f.properties().bit_depth()
        });
    match bits {
        Some(8) => "pcm_u8",
        Some(24) => "pcm_s24le",
        Some(32) => "pcm_s32le",
        _ => "pcm_s16le",
    }
}

/// The new song's name: the original's with the part kept, as in
/// "Low Tide Radio (0.27-2.42)".
pub fn default_name(path: &Path, start: f64, end: f64) -> String {
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    format!("{stem} ({})", range_label(start, end))
}

/// Seconds for ffmpeg, to the millisecond.
fn secs(t: f64) -> String {
    format!("{:.3}", t.max(0.0))
}

/// Cut `start` to `end` of `src` into a new file next to it, named `name`
/// or after the original. Returns the new file and the title in its tags.
pub fn cut(
    ffmpeg: &Path,
    src: &Path,
    start: f64,
    end: f64,
    name: Option<&str>,
    convert: bool,
) -> Result<(PathBuf, String), Error> {
    if !(start >= 0.0 && end - start >= crate::app::MIN_CUT - 1e-6) {
        return Err(Error::Failed(
            "The part to keep must be at least one second long.".into(),
        ));
    }
    if !src.is_file() {
        return Err(Error::Failed("The song is no longer in the folder.".into()));
    }
    let Some(how) = method(src, convert) else {
        return Err(if convert {
            Error::Failed("ytcut cannot cut this kind of file.".into())
        } else {
            Error::NeedsConversion
        });
    };
    let dir = src.parent().unwrap_or(Path::new("."));
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = clean_name(
        &name
            .map(str::to_string)
            .unwrap_or_else(|| default_name(src, start, end)),
    );
    if base.is_empty() {
        return Err(Error::Failed("Type a name first.".into()));
    }
    // Work on a hidden file that the library does not list, then move it.
    let tmp = Temp::create(dir, &ext).map_err(|e| {
        Error::Failed(format!(
            "Could not write in the music folder: {}.",
            crate::native::store::plain_io(&e)
        ))
    })?;
    let mut cmd = Command::new(ffmpeg);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]);
    let length = secs(end - start);
    match how {
        Method::CopySeekOutput => {
            cmd.arg("-i").arg(src);
            cmd.args(["-ss", &secs(start), "-t", &length]);
        }
        _ => {
            cmd.args(["-ss", &secs(start)]).arg("-i").arg(src);
            cmd.args(["-t", &length]);
        }
    }
    cmd.args([
        "-map",
        "0:a:0",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
    ]);
    match how {
        Method::CopySeekInput | Method::CopySeekOutput => {
            cmd.args(["-c:a", "copy"]);
        }
        Method::Lossless(codec) => {
            cmd.args(["-c:a", codec]);
        }
        Method::Convert(args) => {
            cmd.args(args);
        }
    }
    cmd.arg(&tmp.path);
    let out = cmd
        .output()
        .map_err(|e| Error::Failed(format!("Could not run ffmpeg: {e}.")))?;
    let made = fs::metadata(&tmp.path).is_ok_and(|m| m.len() > 0);
    if !out.status.success() || !made {
        if matches!(how, Method::CopySeekInput | Method::CopySeekOutput) {
            return Err(Error::NeedsConversion);
        }
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Err(Error::Failed(format!(
            "ffmpeg could not cut it: {}",
            last.trim()
        )));
    }
    let label = range_label(start, end);
    let title = library::copy_tags(src, &tmp.path, name, &label)
        .map_err(|e| Error::Failed(format!("Could not copy the tags to the new song: {e}.")))?;
    // Never replace a file: take the next free name if one appears meanwhile.
    loop {
        let to = free_name(dir, &base, &ext, None);
        match move_file(&tmp.path, &to) {
            Ok(()) => return Ok((to, title)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(Error::Failed(format!(
                    "Could not save the new song: {}.",
                    crate::native::store::plain_io(&e)
                )))
            }
        }
    }
}

/// A hidden file in the music folder, removed unless it was moved away.
struct Temp {
    path: PathBuf,
}

impl Temp {
    fn create(dir: &Path, ext: &str) -> io::Result<Temp> {
        let mut n = 0u32;
        loop {
            let path = dir.join(format!(".ytcut-cut-{}-{n}.{ext}", std::process::id()));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Temp { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests;
