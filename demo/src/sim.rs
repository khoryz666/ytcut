//! The world around the app in the demo: a music folder that lives in
//! memory, downloads that pretend, and the sound commands for the page.
//! Nothing here touches the browser, so it is tested like the app.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use ytcut::app::{DownloadRequest, Effect, LinkInfo, Msg, Settings, Tags};

use crate::synth::{self, Fades, Piece};

/// The folder the demo shows, as the snapshot tests name it.
pub const DIR: &str = "/m";
pub const LABEL: &str = "~/Music";

/// Waveform values per song, as the native program reads them.
const PEAKS: usize = 4000;

/// How long a pretend download takes, in seconds.
const DOWNLOAD: f64 = 4.0;

pub const DOWNLOAD_NOTICE: &str = "Demo: no real download. This is a sample song.";

/// Twelve invented songs. The first piece of music is shared by every
/// fourth song.
const SONGS: &[(&str, &str, &str)] = &[
    ("Paper Lanterns", "Odd Harbour", "4:03"),
    ("Station After Rain", "Mira Lindqvist", "3:43"),
    ("Low Tide Radio", "Marrow & Pine", "3:32"),
    ("Every Window Lit", "Sable Court", "4:18"),
    ("Rain on a Tin Roof", "", "58:10"),
    ("Kopi and Static", "Night Bus 101", "2:57"),
    ("Glasshouse", "Ilse Maren", "5:26"),
    ("Last Ferry Out", "Southbound Radio", "4:09"),
    (
        "The Long Way to the Ferry Terminal, Live at the Old Customs House",
        "Odd Harbour",
        "7:44",
    ),
    ("Second Sleep", "Havel Duo", "3:08"),
    ("Copper Wire", "Sable Court", "3:51"),
    ("Slow Elevator", "Night Bus 101", "2:40"),
];

/// What a pretend link turns out to be.
const VIDEOS: &[(&str, &str, &str)] = &[
    ("Borrowed Light", "Kestrel Lane", "3:58"),
    ("Morning Ferry Bells", "Tide Table", "4:41"),
    ("Wires Over Ipoh", "Night Bus 101", "3:16"),
    ("A Map Without Roads", "Ilse Maren", "5:02"),
    ("Neon Monsoon", "Marrow & Pine", "3:37"),
    ("Small Hours, Live Session", "Havel Duo", "6:12"),
];

pub fn settings() -> Settings {
    Settings {
        library_dir: PathBuf::from(DIR),
        library_label: LABEL.into(),
        sign_in: None,
    }
}

/// A song file in the pretend folder.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub title: String,
    pub artist: String,
    /// Length in seconds.
    pub len: f64,
    /// Which piece of music plays, and from where in it.
    pub piece: usize,
    pub offset: f64,
    pub fades: Fades,
    pub video_id: Option<String>,
}

/// What the page should do with the sound.
#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    Play {
        path: PathBuf,
        file: File,
        from: f64,
        until: Option<f64>,
    },
    Pause,
    Resume,
    Stop,
    Seek(f64),
    Volume(f32),
}

/// The app asked to end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leave {
    Quit,
    /// Leave and keep playing in the background, which a page cannot do.
    Detach,
}

struct Job {
    req: DownloadRequest,
    started: f64,
    reported: f64,
}

pub struct World {
    files: BTreeMap<PathBuf, File>,
    pieces: Vec<Option<Piece>>,
    /// Messages to send later, with the time to send them.
    later: Vec<(f64, Msg)>,
    jobs: HashMap<u32, Job>,
    /// Sound commands for the page, in order.
    pub sounds: Vec<Sound>,
    pub leave: Option<Leave>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> World {
        let files = SONGS
            .iter()
            .enumerate()
            .map(|(i, (title, artist, len))| {
                let file = File {
                    title: title.to_string(),
                    artist: artist.to_string(),
                    len: secs(len),
                    piece: i % synth::PIECES,
                    offset: 0.0,
                    fades: Fades::SONG,
                    video_id: None,
                };
                (path_for(&file.title, &file.artist, &BTreeMap::new()), file)
            })
            .collect();
        World {
            files,
            pieces: (0..synth::PIECES).map(|_| None).collect(),
            later: Vec::new(),
            jobs: HashMap::new(),
            sounds: Vec::new(),
            leave: None,
        }
    }

    pub fn file(&self, path: &Path) -> Option<&File> {
        self.files.get(path)
    }

    /// The paths in the order the folder lists them: by file name,
    /// ignoring case, like the native program.
    pub fn listing(&self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = self.files.keys().cloned().collect();
        paths.sort_by_key(|p| file_name(p).to_lowercase());
        paths
    }

    /// Piece `n`, made the first time it is needed.
    pub fn piece(&mut self, n: usize) -> &Piece {
        self.pieces[n].get_or_insert_with(|| synth::piece(n))
    }

    /// Carry out the app's effects at `now` (seconds since the start).
    /// Returns the answers that come at once.
    pub fn run(&mut self, effects: Vec<Effect>, now: f64) -> Vec<Msg> {
        let mut out = Vec::new();
        for fx in effects {
            match fx {
                Effect::Play { path, from } | Effect::ReopenAudio { path, from } => {
                    self.play(path, from, None, &mut out)
                }
                Effect::Listen { path, from, until } => self.play(path, from, until, &mut out),
                Effect::Pause => self.sounds.push(Sound::Pause),
                Effect::Resume => self.sounds.push(Sound::Resume),
                Effect::Stop => self.sounds.push(Sound::Stop),
                Effect::Seek(t) => self.sounds.push(Sound::Seek(t)),
                Effect::SetVolume(v) => self.sounds.push(Sound::Volume(v)),
                Effect::LoadPeaks(path) => {
                    if let Some(f) = self.files.get(&path).cloned() {
                        let piece = self.piece(f.piece);
                        let peaks = synth::peaks(piece, f.offset, f.len, f.fades, PEAKS);
                        out.push(Msg::Peaks { path, peaks });
                    }
                }
                Effect::ScanLibrary(dir) => {
                    out.push(Msg::Library {
                        dir: dir.clone(),
                        files: if dir == Path::new(DIR) {
                            self.listing()
                        } else {
                            Vec::new()
                        },
                    });
                    if dir == Path::new(DIR) {
                        out.push(Msg::Tags(self.tags()));
                    }
                }
                Effect::LookUpLink(url) => {
                    let info = look_up(&url);
                    self.later.push((now + 0.6, Msg::LinkInfo(info)));
                }
                Effect::StartDownload(req) => {
                    self.later.push((now + 0.3, Msg::JobStarted(req.id)));
                    self.later
                        .push((now + 0.3, Msg::Info(DOWNLOAD_NOTICE.into())));
                    self.jobs.insert(
                        req.id,
                        Job {
                            req,
                            started: now + 0.3,
                            reported: 0.0,
                        },
                    );
                }
                Effect::CancelDownload(id) => {
                    self.jobs.remove(&id);
                    self.later
                        .retain(|(_, m)| !matches!(m, Msg::JobStarted(j) if *j == id));
                }
                Effect::DeleteFile(path) => out.push(match self.files.remove(&path) {
                    Some(_) => Msg::Deleted(path),
                    None => {
                        Msg::Error("Could not delete it: it is no longer in the folder.".into())
                    }
                }),
                Effect::RenameFile { path, title } => out.push(self.rename(path, title)),
                Effect::SaveCut {
                    path, start, end, ..
                } => {
                    let msg = self.cut(&path, start, end);
                    self.later.push((now + 0.5, msg));
                }
                Effect::SaveSettings(s) => {
                    if s.library_dir == Path::new(DIR) {
                        out.push(Msg::SettingsSaved(s));
                    } else {
                        out.push(Msg::Error(format!(
                            "The demo has one music folder, so it stays {LABEL}."
                        )));
                    }
                }
                // Nothing to keep between visits.
                Effect::SaveState(_) => {}
                Effect::Detach(_) => {
                    self.sounds.push(Sound::Stop);
                    self.leave = Some(Leave::Detach);
                }
                Effect::Quit(_) => {
                    self.sounds.push(Sound::Stop);
                    self.leave = Some(Leave::Quit);
                }
            }
        }
        out
    }

    /// Messages whose time has come: answers sent later and download
    /// progress.
    pub fn due(&mut self, now: f64) -> Vec<Msg> {
        let mut out = Vec::new();
        let (ready, rest): (Vec<_>, Vec<_>) = self.later.drain(..).partition(|(t, _)| *t <= now);
        self.later = rest;
        out.extend(ready.into_iter().map(|(_, m)| m));
        let mut done = Vec::new();
        for (id, job) in self.jobs.iter_mut() {
            if now < job.started {
                continue;
            }
            let p = ((now - job.started) / DOWNLOAD).min(1.0);
            if p >= 1.0 {
                done.push(*id);
            } else if p - job.reported >= 0.01 {
                job.reported = p;
                out.push(Msg::JobProgress {
                    id: *id,
                    progress: p,
                });
            }
        }
        done.sort_unstable();
        for id in done {
            if let Some(job) = self.jobs.remove(&id) {
                let path = self.add_download(&job.req);
                out.push(Msg::JobDone { id, path });
            }
        }
        out
    }

    /// Whether anything is waiting to happen, so the page keeps its clock.
    pub fn busy(&self) -> bool {
        !self.later.is_empty() || !self.jobs.is_empty()
    }

    fn play(&mut self, path: PathBuf, from: f64, until: Option<f64>, out: &mut Vec<Msg>) {
        match self.files.get(&path) {
            Some(f) => self.sounds.push(Sound::Play {
                path,
                file: f.clone(),
                from,
                until,
            }),
            None => out.push(Msg::PlayFailed {
                path,
                reason: "it is no longer in the folder".into(),
            }),
        }
    }

    fn tags(&self) -> Vec<Tags> {
        self.files
            .iter()
            .map(|(path, f)| Tags {
                path: path.clone(),
                title: Some(f.title.clone()),
                artist: (!f.artist.is_empty()).then(|| f.artist.clone()),
                duration: Some(f.len),
                video_id: f.video_id.clone(),
            })
            .collect()
    }

    fn rename(&mut self, path: PathBuf, title: String) -> Msg {
        let Some(mut file) = self.files.remove(&path) else {
            return Msg::Error("Could not rename it: it is no longer in the folder.".into());
        };
        if clean_name(&title).is_empty() {
            self.files.insert(path, file);
            return Msg::Error("Type a name first.".into());
        }
        let to = path_for(&title, &file.artist, &self.files);
        file.title = title.clone();
        self.files.insert(to.clone(), file);
        Msg::Renamed {
            from: path,
            to,
            title,
        }
    }

    fn cut(&mut self, path: &Path, start: f64, end: f64) -> Msg {
        let Some(src) = self.files.get(path).cloned() else {
            return Msg::CutFailed("The song is no longer in the folder.".into());
        };
        if !(start >= 0.0 && end - start >= ytcut::app::MIN_CUT - 1e-6) {
            return Msg::CutFailed("The part to keep must be at least one second long.".into());
        }
        let label = ytcut::app::range_label(start, end);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let to = free_path(&format!("{stem} ({label})"), &self.files);
        let title = format!("{} ({label})", src.title);
        self.files.insert(
            to.clone(),
            File {
                title: title.clone(),
                len: end.min(src.len) - start,
                offset: src.offset + start,
                fades: Fades::PART,
                ..src
            },
        );
        Msg::CutSaved { path: to, title }
    }

    fn add_download(&mut self, req: &DownloadRequest) -> PathBuf {
        let info = look_up(&req.url);
        let whole = info.duration.unwrap_or(240.0);
        let start = req.start.unwrap_or(0.0).clamp(0.0, whole - 1.0);
        let end = req.end.unwrap_or(whole).clamp(start + 1.0, whole);
        let cut = req.start.is_some() || req.end.is_some();
        let title = if req.title.trim().is_empty() {
            info.title.clone()
        } else {
            req.title.trim().to_string()
        };
        let path = path_for(&title, req.artist.trim(), &self.files);
        self.files.insert(
            path.clone(),
            File {
                title,
                artist: req.artist.trim().to_string(),
                len: end - start,
                piece: (hash(&req.url) % synth::PIECES as u64) as usize,
                offset: start,
                fades: if cut { Fades::PART } else { Fades::SONG },
                video_id: Some(info.id),
            },
        );
        path
    }
}

/// An invented video for any link, always the same one for the same link.
pub fn look_up(url: &str) -> LinkInfo {
    let url = url.trim().to_string();
    let (title, channel, len) = VIDEOS[(hash(&url) % VIDEOS.len() as u64) as usize];
    let id = query(&url, "v")
        .filter(|v| v.len() == 11)
        .unwrap_or_else(|| {
            const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            let mut h = hash(&url);
            (0..11)
                .map(|_| {
                    let c = ABC[(h % 64) as usize] as char;
                    h = h / 64 + 0x9e37_79b9;
                    c
                })
                .collect()
        });
    LinkInfo {
        start: query(&url, "t").and_then(|t| link_time(&t)),
        url,
        id,
        title: title.into(),
        channel: channel.into(),
        duration: Some(secs(len)),
        note: None,
    }
}

/// The value of `key` in a link's query.
fn query(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1.split('#').next()?;
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.to_string())
}

/// `t=90`, `t=90s` or `t=1m30s`.
fn link_time(t: &str) -> Option<f64> {
    if let Ok(n) = t.trim_end_matches('s').parse::<f64>() {
        return Some(n);
    }
    let mut total = 0.0;
    let mut num = String::new();
    for c in t.chars() {
        match c {
            '0'..='9' => num.push(c),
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

fn hash(s: &str) -> u64 {
    // FNV-1a: small and the same everywhere.
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    })
}

pub fn secs(s: &str) -> f64 {
    s.split(':').fold(0.0, |acc, part| {
        acc * 60.0 + part.parse::<f64>().unwrap_or(0.0)
    })
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A name a file can have: no path signs or control characters.
fn clean_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if "/\\:*?\"<>|$".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string()
}

/// "Artist - Title.m4a", or "Title.m4a", numbered if the name is taken.
fn path_for(title: &str, artist: &str, taken: &BTreeMap<PathBuf, File>) -> PathBuf {
    let title = title.trim();
    let base = if artist.is_empty()
        || title
            .to_lowercase()
            .starts_with(&format!("{} - ", artist.to_lowercase()))
    {
        clean_name(title)
    } else {
        clean_name(&format!("{artist} - {title}"))
    };
    free_path(&base, taken)
}

fn free_path(base: &str, taken: &BTreeMap<PathBuf, File>) -> PathBuf {
    (1..)
        .map(|n| {
            let name = if n == 1 {
                format!("{base}.m4a")
            } else {
                format!("{base} {n}.m4a")
            };
            Path::new(DIR).join(name)
        })
        .find(|p| !taken.contains_key(p))
        .expect("a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        PathBuf::from(DIR)
    }

    #[test]
    fn the_folder_has_twelve_invented_songs_in_file_name_order() {
        let mut w = World::new();
        let out = w.run(vec![Effect::ScanLibrary(dir())], 0.0);
        let Msg::Library { files, .. } = &out[0] else {
            panic!("{out:?}")
        };
        assert_eq!(files.len(), 12);
        assert_eq!(files[0], dir().join("Havel Duo - Second Sleep.m4a"));
        assert!(files.contains(&dir().join("Rain on a Tin Roof.m4a")));
        let Msg::Tags(tags) = &out[1] else {
            panic!("{out:?}")
        };
        assert!(tags.iter().any(|t| t.artist.is_none()));
        assert!(tags.iter().any(|t| t.title.as_ref().unwrap().len() > 60));
    }

    #[test]
    fn a_download_takes_a_few_seconds_and_keeps_only_the_part_asked_for() {
        let mut w = World::new();
        let url = "https://www.youtube.com/watch?v=abcdefghijk&t=1m30s";
        assert_eq!(look_up(url).start, Some(90.0));
        assert_eq!(look_up(url).id, "abcdefghijk");
        let req = DownloadRequest {
            id: 1,
            url: url.into(),
            title: "Borrowed".into(),
            artist: "Somebody".into(),
            start: Some(90.0),
            end: Some(120.0),
        };
        assert!(w.run(vec![Effect::StartDownload(req)], 10.0).is_empty());
        let first = w.due(10.3);
        assert!(first.contains(&Msg::JobStarted(1)));
        assert!(first.contains(&Msg::Info(DOWNLOAD_NOTICE.into())));
        assert!(w
            .due(12.0)
            .iter()
            .any(|m| matches!(m, Msg::JobProgress { .. })));
        let done = w.due(14.4);
        let Some(Msg::JobDone { path, .. }) = done.last() else {
            panic!("{done:?}")
        };
        let f = w.file(path).unwrap();
        assert_eq!(f.len, 30.0);
        assert_eq!(f.offset, 90.0);
        assert!(!w.busy());
    }

    #[test]
    fn rename_delete_and_cut_change_the_folder() {
        let mut w = World::new();
        let p = dir().join("Havel Duo - Second Sleep.m4a");
        let out = w.run(
            vec![Effect::RenameFile {
                path: p.clone(),
                title: "First Sleep".into(),
            }],
            0.0,
        );
        let to = dir().join("Havel Duo - First Sleep.m4a");
        assert_eq!(
            out,
            vec![Msg::Renamed {
                from: p,
                to: to.clone(),
                title: "First Sleep".into()
            }]
        );
        w.run(
            vec![Effect::SaveCut {
                path: to.clone(),
                start: 10.0,
                end: 40.0,
                fetch: false,
                convert: false,
            }],
            0.0,
        );
        let saved = w.due(1.0);
        let Some(Msg::CutSaved { path, title }) = saved.first() else {
            panic!("{saved:?}")
        };
        assert_eq!(title, "First Sleep (0.10-0.40)");
        assert_eq!(w.file(path).unwrap().len, 30.0);
        assert_eq!(
            w.run(vec![Effect::DeleteFile(to.clone())], 0.0),
            vec![Msg::Deleted(to)]
        );
        assert_eq!(w.listing().len(), 12);
    }

    #[test]
    fn every_effect_is_answered_or_heard() {
        let mut w = World::new();
        let p = w.listing()[0].clone();
        w.run(vec![Effect::Play { path: p, from: 3.0 }], 0.0);
        assert!(matches!(w.sounds[0], Sound::Play { from: 3.0, .. }));
        let out = w.run(
            vec![Effect::SaveSettings(Settings {
                library_dir: "/elsewhere".into(),
                ..settings()
            })],
            0.0,
        );
        assert!(matches!(&out[0], Msg::Error(e) if e.contains("one music folder")));
        w.run(vec![Effect::Quit(Default::default())], 0.0);
        assert_eq!(w.leave, Some(Leave::Quit));
    }
}
