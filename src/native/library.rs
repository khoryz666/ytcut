//! The music folder: reading it, watching it for changes, reading tags,
//! renaming and deleting songs, and safe file names.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime};

use lofty::config::{ParseOptions, WriteOptions};
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::Tag;

use crate::app::{Msg, Tags};
use crate::native::store::plain_io;

pub const MAX_NAME_BYTES: usize = 200;

/// Formats the decoder plays. Opus is left out: see the README.
pub const AUDIO_EXTENSIONS: [&str; 8] = ["m4a", "mp3", "m4b", "aac", "ogg", "oga", "flac", "wav"];

pub const VIDEO_EXTENSIONS: [&str; 9] = [
    "mp4", "m4v", "mkv", "mov", "avi", "flv", "webm", "3gp", "ts",
];

/// How often the folder is looked at for changes made outside ytcut.
const WATCH_EVERY: Duration = Duration::from_secs(2);
/// Tags are sent in groups so that the list fills in without a redraw per file.
const TAG_BATCH: usize = 200;

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(e)))
}

/// A song in the folder by file name, refusing anything that is a path.
pub fn find(out: &Path, name: &str) -> Result<PathBuf, String> {
    let path = out.join(name);
    // Windows also treats `\\` and `C:` as path syntax.
    let plain = !name.contains(['/', '\\', ':']) && !name.starts_with('.');
    if !plain || !path.is_file() || !is_audio(&path) {
        return Err(format!(
            "{name} is not in {}.",
            crate::native::store::label(out)
        ));
    }
    Ok(path)
}

type Stamp = (u64, Option<SystemTime>);

/// The songs in a folder, sorted by file name ignoring case, with what tells
/// whether each one changed.
fn read_folder(dir: &Path) -> io::Result<Vec<(PathBuf, Stamp)>> {
    let mut files: Vec<(String, PathBuf, Stamp)> = fs::read_dir(dir)?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let path = entry.path();
            if name.starts_with('.') || !is_audio(&path) {
                return None;
            }
            // Follows links, so that a linked song counts.
            let meta = fs::metadata(&path).ok()?;
            if !meta.is_file() {
                return None;
            }
            Some((
                name.to_lowercase(),
                path,
                (meta.len(), meta.modified().ok()),
            ))
        })
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Ok(files.into_iter().map(|(_, p, s)| (p, s)).collect())
}

/// The songs in a folder, sorted as the list shows them.
pub fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(read_folder(dir)?.into_iter().map(|(p, _)| p).collect())
}

/// Title, artist and length from a file's tags.
pub fn read_tags(path: &Path) -> Tags {
    let mut t = Tags {
        path: path.to_path_buf(),
        ..Tags::default()
    };
    let probe = Probe::open(path).map(|p| p.options(ParseOptions::new().read_cover_art(false)));
    let Some(file) = probe
        .ok()
        .and_then(|p| p.guess_file_type().ok())
        .and_then(|p| p.read().ok())
    else {
        return t;
    };
    let secs = file.properties().duration().as_secs_f64();
    t.duration = (secs > 0.0).then_some(secs);
    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        t.title = tag.title().map(|s| s.into_owned());
        t.artist = tag.artist().map(|s| s.into_owned());
        t.video_id = tag
            .comment()
            .and_then(|c| super::downloads::parse_link(&c).ok())
            .and_then(|l| l.id);
    }
    t
}

/// The comment tag, where downloads keep their source link.
pub fn read_comment(path: &Path) -> Option<String> {
    let file = Probe::open(path)
        .ok()?
        .options(ParseOptions::new().read_cover_art(false))
        .read()
        .ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag())?;
    tag.comment().map(|s| s.into_owned())
}

/// Write title, artist and comment tags. Empty values are left as they are.
pub fn write_tags(path: &Path, title: &str, artist: &str, comment: &str) -> Result<(), String> {
    let mut file = Probe::open(path)
        .and_then(|p| p.read())
        .map_err(|e| e.to_string())?;
    if file.primary_tag().is_none() {
        let kind = file.primary_tag_type();
        file.insert_tag(Tag::new(kind));
    }
    let tag = file.primary_tag_mut().ok_or("this file cannot hold tags")?;
    if !title.is_empty() {
        tag.set_title(title.to_string());
    }
    if !artist.is_empty() {
        tag.set_artist(artist.to_string());
    }
    if !comment.is_empty() {
        tag.set_comment(comment.to_string());
    }
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| e.to_string())
}

/// Put a JPEG picture in a file's tags as its front cover.
pub fn write_cover(path: &Path, jpeg: Vec<u8>) -> Result<(), String> {
    use lofty::picture::{MimeType, Picture, PictureType};
    let mut file = Probe::open(path)
        .and_then(|p| p.read())
        .map_err(|e| e.to_string())?;
    if file.primary_tag().is_none() {
        let kind = file.primary_tag_type();
        file.insert_tag(Tag::new(kind));
    }
    let tag = file.primary_tag_mut().ok_or("this file cannot hold tags")?;
    tag.remove_picture_type(PictureType::CoverFront);
    tag.push_picture(
        Picture::unchecked(jpeg)
            .pic_type(PictureType::CoverFront)
            .mime_type(MimeType::Jpeg)
            .build(),
    );
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| e.to_string())
}

/// Copy every tag and picture of `src` to `dest`, a part cut from it, and
/// title it `name`, or the original's title followed by "(label)".
/// Returns the title.
pub fn copy_tags(
    src: &Path,
    dest: &Path,
    name: Option<&str>,
    label: &str,
) -> Result<String, String> {
    let read = |path: &Path| -> Result<lofty::file::TaggedFile, String> {
        Probe::open(path)
            .map_err(|e| e.to_string())?
            .guess_file_type()
            .map_err(|e| e.to_string())?
            .read()
            .map_err(|e| e.to_string())
    };
    let original = read(src)?;
    let mut file = read(dest)?;
    let kind = file.primary_tag_type();
    let mut tag = original
        .tag(kind)
        .or_else(|| original.primary_tag())
        .or_else(|| original.first_tag())
        .cloned()
        .map(|t| {
            // Tags of another kind keep what both kinds can hold.
            if t.tag_type() == kind {
                t
            } else {
                let mut n = Tag::new(kind);
                for item in t.items() {
                    n.insert(item.clone());
                }
                for pic in t.pictures() {
                    n.push_picture(pic.clone());
                }
                n
            }
        })
        .unwrap_or_else(|| Tag::new(kind));
    let title = match name {
        Some(n) => n.trim().to_string(),
        None => {
            let base = tag
                .title()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| {
                    let stem = src.file_stem().unwrap_or_default().to_string_lossy();
                    crate::text::name_from_file(&stem).0
                });
            format!("{base} ({label})")
        }
    };
    tag.set_title(title.clone());
    file.insert_tag(tag);
    file.save_to_path(dest, WriteOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(title)
}

/// `base.ext` in `dir`, or `base 2.ext`, `base 3.ext` if taken. Never an existing file.
pub fn free_name(dir: &Path, base: &str, ext: &str, except: Option<&Path>) -> PathBuf {
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base} {n}.{ext}")
        };
        let p = dir.join(name);
        if !p.exists() || Some(p.as_path()) == except || only_case_differs(&p, except) {
            return p;
        }
        n += 1;
    }
}

/// `p` is `except` in other letter case and no other file has exactly its
/// name: on a disk that ignores case, `p.exists()` only found `except` itself.
fn only_case_differs(p: &Path, except: Option<&Path>) -> bool {
    let (Some(e), Some(dir), Some(name)) = (except, p.parent(), p.file_name()) else {
        return false;
    };
    p.to_string_lossy().to_lowercase() == e.to_string_lossy().to_lowercase()
        && fs::read_dir(dir).is_ok_and(|d| !d.flatten().any(|x| x.file_name() == name))
}

/// The file name for a song: "Artist - Title" or "Title".
pub fn song_name(title: &str, artist: &str) -> String {
    let title = title.trim();
    let artist = artist.trim();
    if artist.is_empty()
        || title
            .to_lowercase()
            .starts_with(&format!("{} - ", artist.to_lowercase()))
    {
        clean_name(title)
    } else {
        clean_name(&format!("{artist} - {title}"))
    }
}

/// Give a song a new title: in its tags, and in its file name.
pub fn rename(path: &Path, title: &str) -> Result<PathBuf, String> {
    let tags = read_tags(path);
    let tagged = write_tags(path, title, "", "").is_ok();
    let artist = tags.artist.unwrap_or_else(|| {
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        crate::text::name_from_file(&stem).1
    });
    let base = song_name(title, &artist);
    if base.is_empty() {
        return Err("Type a name first.".into());
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    let to = free_name(dir, &base, &ext, Some(path));
    if to != path {
        fs::rename(path, &to).map_err(|e| format!("Could not rename it: {}.", plain_io(&e)))?;
    } else if !tagged {
        return Err("Could not change the name in this file.".into());
    }
    Ok(to)
}

pub fn delete(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| format!("Could not delete it: {}.", plain_io(&e)))
}

/// Reads the music folder on its own thread and keeps watching it.
pub struct Library {
    tx: Sender<PathBuf>,
}

impl Library {
    pub fn start(out: Sender<Msg>) -> Library {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("library".into())
            .spawn(move || watch(rx, out))
            .expect("could not start the library thread");
        Library { tx }
    }

    /// Read `dir` now, and watch it from then on.
    pub fn scan(&self, dir: PathBuf) {
        let _ = self.tx.send(dir);
    }
}

fn watch(rx: Receiver<PathBuf>, out: Sender<Msg>) {
    let mut dir: Option<PathBuf> = None;
    let mut seen: Vec<(PathBuf, Stamp)> = Vec::new();
    let mut tags: HashMap<PathBuf, (Stamp, Tags)> = HashMap::new();
    let mut force = false;
    loop {
        match rx.recv_timeout(WATCH_EVERY) {
            Ok(d) => {
                if dir.as_ref() != Some(&d) {
                    seen.clear();
                }
                dir = Some(d);
                force = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(d) = &dir else { continue };
        let now = match read_folder(d) {
            Ok(files) => files,
            Err(e) => {
                // On the first read, or when a folder that had songs went away.
                if force || !seen.is_empty() {
                    seen.clear();
                    let _ = out.send(Msg::Library {
                        dir: d.clone(),
                        files: Vec::new(),
                    });
                    if e.kind() != io::ErrorKind::NotFound {
                        let _ = out.send(Msg::Error(format!(
                            "Could not read {}: {}.",
                            crate::native::store::label(d),
                            plain_io(&e)
                        )));
                    }
                }
                force = false;
                continue;
            }
        };
        if !force && now == seen {
            continue;
        }
        force = false;
        seen = now.clone();
        let files = now.iter().map(|(p, _)| p.clone()).collect();
        if out
            .send(Msg::Library {
                dir: d.clone(),
                files,
            })
            .is_err()
        {
            return;
        }
        // Tags: known ones at once, the rest in groups as they are read.
        let mut batch = Vec::new();
        let mut fresh = Vec::new();
        for (path, stamp) in &now {
            match tags.get(path) {
                Some((s, t)) if s == stamp => batch.push(t.clone()),
                _ => fresh.push((path.clone(), *stamp)),
            }
        }
        if !batch.is_empty() {
            let _ = out.send(Msg::Tags(std::mem::take(&mut batch)));
        }
        for chunk in fresh.chunks(TAG_BATCH) {
            // A newer request wins over finishing an old folder.
            if let Ok(d) = rx.try_recv() {
                dir = Some(d);
                force = true;
                seen.clear();
                break;
            }
            let read: Vec<Tags> = chunk
                .iter()
                .map(|(p, s)| {
                    let t = read_tags(p);
                    tags.insert(p.clone(), (*s, t.clone()));
                    t
                })
                .collect();
            if out.send(Msg::Tags(read)).is_err() {
                return;
            }
        }
    }
}

/// Make a name safe for a file on every system.
pub fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|$".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim();
    let known = |ext: &str| {
        AUDIO_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e))
            || VIDEO_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e))
    };
    let name = match name.rsplit_once('.') {
        Some((base, ext)) if known(ext) => base,
        _ => name,
    };
    let name = name.trim().trim_matches('.');
    let mut end = name.len().min(MAX_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let name = name[..end].trim_end_matches([' ', '.']);
    // Windows reserves these names whatever the extension.
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if reserved {
        format!("_{name}")
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with `cargo test --release -- --ignored list_of_5000`. Timing
    /// depends on the machine, so it does not run by default.
    #[test]
    #[ignore = "timing"]
    fn list_of_5000_shows_within_200_ms() {
        let dir = std::env::temp_dir().join(format!("ytcut-5000-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let tone = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.m4a");
        for i in 0..5000 {
            fs::copy(&tone, dir.join(format!("Song {i:04}.m4a"))).unwrap();
        }
        let started = std::time::Instant::now();
        let files = list(&dir).unwrap();
        let listed = started.elapsed();
        let started = std::time::Instant::now();
        let tags: Vec<_> = files.iter().map(|p| read_tags(p)).collect();
        let tagged = started.elapsed();
        fs::remove_dir_all(&dir).unwrap();
        println!("5000 files: listed in {listed:?}, tags read in {tagged:?}");
        assert_eq!(files.len(), 5000);
        assert_eq!(tags.len(), 5000);
        assert!(listed.as_millis() < 200, "listing took {listed:?}");
    }

    #[test]
    fn a_folder_removed_while_watched_empties_the_list() {
        let dir = std::env::temp_dir().join(format!("ytcut-gone-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let tone = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.m4a");
        fs::copy(&tone, dir.join("Song.m4a")).unwrap();
        let (tx, rx) = mpsc::channel();
        let library = Library::start(tx);
        library.scan(dir.clone());
        let files = |rx: &Receiver<Msg>| loop {
            match rx.recv_timeout(WATCH_EVERY * 4) {
                Ok(Msg::Library { files, .. }) => return Some(files),
                Ok(_) => {}
                Err(_) => return None,
            }
        };
        assert_eq!(files(&rx).map(|f| f.len()), Some(1));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            files(&rx).map(|f| f.len()),
            Some(0),
            "the list still shows the song"
        );
    }

    #[test]
    fn clean_name_strips_bad_chars_and_typed_extension() {
        assert_eq!(clean_name(" a/b:c.MP4 "), "a_b_c");
        assert_eq!(clean_name("song.m4a"), "song");
        assert_eq!(clean_name("song.mp3"), "song");
        assert_eq!(clean_name("..hidden.."), "hidden");
        assert_eq!(clean_name("50% off"), "50% off");
        assert_eq!(clean_name("$HOME"), "_HOME");
        assert_eq!(clean_name("con"), "_con");
        assert_eq!(clean_name("COM1.live"), "_COM1.live");
        assert_eq!(clean_name("console"), "console");
    }

    #[test]
    fn find_rejects_path_syntax() {
        let dir = std::env::temp_dir();
        for name in [
            "../a.m4a",
            "a/b.m4a",
            "..\\a.m4a",
            "x\\..\\a.m4a",
            "C:\\a.m4a",
            ".a.m4a",
            "video.mp4",
            "voice.opus",
        ] {
            assert!(find(&dir, name).is_err(), "{name}");
        }
    }

    #[test]
    fn list_skips_formats_that_cannot_play_and_sorts_by_name() {
        let dir = std::env::temp_dir().join(format!("ytcut-list-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for n in ["b.m4a", "A.mp3", "c.opus", ".hidden.m4a", "d.txt"] {
            fs::write(dir.join(n), "x").unwrap();
        }
        let names: Vec<String> = list(&dir)
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["A.mp3", "b.m4a"]);
    }

    #[test]
    fn free_names_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("ytcut-free-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Kopi.m4a"), "x").unwrap();
        fs::write(dir.join("Kopi 2.m4a"), "x").unwrap();
        assert_eq!(free_name(&dir, "Kopi", "m4a", None), dir.join("Kopi 3.m4a"));
        assert_eq!(free_name(&dir, "Tea", "m4a", None), dir.join("Tea.m4a"));
        // Renaming only the letter case keeps the name, unless another file has it.
        fs::write(dir.join("tea.m4a"), "x").unwrap();
        assert!(only_case_differs(
            &dir.join("Tea.m4a"),
            Some(&dir.join("tea.m4a"))
        ));
        assert!(!only_case_differs(
            &dir.join("kopi.m4a"),
            Some(&dir.join("Kopi 2.m4a"))
        ));
        fs::write(dir.join("Tea.m4a"), "x").unwrap();
        assert_eq!(
            free_name(&dir, "Tea", "m4a", Some(&dir.join("tea.m4a"))),
            dir.join("Tea 2.m4a")
        );
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(song_name("Kopi", "Static"), "Static - Kopi");
        assert_eq!(song_name("Static - Kopi", "Static"), "Static - Kopi");
        assert_eq!(song_name("A/B", ""), "A_B");
    }

    #[test]
    fn clean_name_fits_length_limit_on_char_boundary() {
        let name = clean_name(&"歌".repeat(100));
        assert!(name.len() <= MAX_NAME_BYTES);
        assert_eq!(name, "歌".repeat(MAX_NAME_BYTES / 3));
    }
}
