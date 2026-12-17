//! The program's state and behaviour, without any I/O.
//!
//! Everything that happens arrives as a [`Msg`]. [`update`] changes the
//! state and returns the [`Effect`]s the outside should carry out. Time and
//! random seeds come in through messages, never from the system.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::field::TextField;
use crate::keys::{self, Action, Key, KeyPress};
use crate::queue::{Back, Id, Queue, Repeat, Snapshot, Source};
use crate::text;
use crate::ui;

mod cut;
pub use cut::{kept, range_label, CutView, Marker, Stage, END_PREVIEW, MIN_CUT};

/// Seconds a notice stays: information, then errors.
const INFO_SECS: f64 = 4.0;
const ERROR_SECS: f64 = 10.0;
/// Seconds between the last volume change and saving it.
const VOLUME_SAVE_DELAY: f64 = 1.0;
const DOUBLE_CLICK: f64 = 0.4;

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub id: Id,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
    /// The YouTube video this song was downloaded from, from its comment tag.
    pub video_id: Option<String>,
    /// Folded title, artist and file name, for search.
    search: String,
}

impl Song {
    fn new(id: Id, path: PathBuf) -> Song {
        let file = file_name(&path);
        let (title, artist) = text::name_from_file(&file);
        let mut s = Song {
            id,
            path,
            title,
            artist,
            duration: None,
            video_id: None,
            search: String::new(),
        };
        s.refresh_search();
        s
    }

    fn refresh_search(&mut self) {
        self.search = text::fold(&format!(
            "{}\n{}\n{}",
            self.title,
            self.artist,
            file_name(&self.path)
        ));
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Tags read from a file. Missing values keep what the file name gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub path: PathBuf,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration: Option<f64>,
    pub video_id: Option<String>,
}

/// What survives a restart, kept apart from settings.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedState {
    pub shuffle: bool,
    pub repeat: Repeat,
    /// 0 to 100.
    pub volume: u8,
    pub song: Option<PathBuf>,
    pub position: f64,
}

impl Default for SavedState {
    fn default() -> Self {
        SavedState {
            shuffle: false,
            repeat: Repeat::All,
            volume: 70,
            song: None,
            position: 0.0,
        }
    }
}

/// What one player hands to the next, so that the music carries on: from
/// the interface to the background player and back.
#[derive(Clone, Debug, PartialEq)]
pub struct Handover {
    /// Shuffle, repeat, volume, the song and the place in it.
    pub state: SavedState,
    pub playing: bool,
    /// The queue, by file.
    pub queue: Snapshot<PathBuf>,
}

/// What the shell can ask a running player to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remote {
    Pause,
    Play,
    Next,
    Stop,
}

/// Settings the person chooses, stored in config.toml.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub library_dir: PathBuf,
    /// The folder as the person reads it, for example `~/Music`.
    pub library_label: String,
    /// The browser whose YouTube sign-in may be used, or `None`.
    pub sign_in: Option<String>,
}

/// Browsers offered for YouTube sign-in, in the order Enter goes through them.
pub const BROWSERS: [&str; 8] = [
    "Firefox", "Chrome", "Chromium", "Brave", "Edge", "Vivaldi", "Opera", "Safari",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Init {
    pub settings: Settings,
    pub state: SavedState,
    /// Carry on from another player once the folder is read.
    pub handover: Option<Handover>,
    pub seed: u64,
    pub no_color: bool,
    pub width: u16,
    pub height: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub text: String,
    pub error: bool,
    until: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobState {
    Waiting,
    Running,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: u32,
    pub title: String,
    /// 0.0 to 1.0.
    pub progress: f64,
    pub state: JobState,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadRequest {
    pub id: u32,
    pub url: String,
    pub title: String,
    pub artist: String,
    pub start: Option<f64>,
    pub end: Option<f64>,
}

/// What a link lookup found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkInfo {
    pub url: String,
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration: Option<f64>,
    /// A start time given in the link with `t=`.
    pub start: Option<f64>,
    /// Something to tell about the link, such as a playlist being skipped.
    pub note: Option<String>,
}

/// A helper program being fetched before the first download.
#[derive(Clone, Debug, PartialEq)]
pub struct Helper {
    pub name: String,
    pub done: u64,
    pub total: Option<u64>,
    pub finished: bool,
}

pub const ADD_LINK: usize = 0;
pub const ADD_TITLE: usize = 1;
pub const ADD_ARTIST: usize = 2;
pub const ADD_START: usize = 3;
pub const ADD_END: usize = 4;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct AddForm {
    /// Link, title, artist, start, end.
    pub fields: [TextField; 5],
    pub focus: usize,
    pub info: Option<LinkInfo>,
    /// The link last sent for a lookup, so that each link is looked up once.
    looked_up: String,
    pub error: Option<String>,
    /// Enter was pressed before the helper programs were ready: the drawer
    /// stays to show them, for this download.
    pub waiting: Option<u32>,
}

/// The kept part, as the add drawer shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Keep {
    /// Nothing typed: the whole song.
    Whole,
    Part {
        start: f64,
        end: Option<f64>,
    },
    Invalid(String),
}

impl AddForm {
    pub fn keep(&self) -> Keep {
        let start = text::parse_time(&self.fields[ADD_START].text);
        let end = text::parse_time(&self.fields[ADD_END].text);
        let (start, end) = match (start, end) {
            (Err(e), _) | (_, Err(e)) => return Keep::Invalid(e),
            (Ok(s), Ok(e)) => (s, e),
        };
        let len = self.info.as_ref().and_then(|i| i.duration);
        if let (Some(s), Some(len)) = (start, len) {
            if s >= len {
                return Keep::Invalid(format!(
                    "Start is after the end of the song, {}.",
                    text::time(len)
                ));
            }
        }
        let end = match (end, len) {
            (Some(e), Some(len)) if e > len => Some(len),
            (e, _) => e,
        };
        if let (Some(s), Some(e)) = (start, end) {
            if e <= s {
                return Keep::Invalid("End is before start.".into());
            }
        }
        match (start, end) {
            (None, None) => Keep::Whole,
            (s, e) => Keep::Part {
                start: s.unwrap_or(0.0),
                end: e,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsRow {
    Folder,
    SignIn,
    Volume,
}

pub const SETTINGS_ROWS: [SettingsRow; 3] = [
    SettingsRow::Folder,
    SettingsRow::SignIn,
    SettingsRow::Volume,
];

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsForm {
    pub row: usize,
    /// The field being edited, if any.
    pub editing: Option<TextField>,
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)] // one overlay at a time
pub enum Overlay {
    None,
    Search,
    Add(AddForm),
    Rename {
        id: Id,
        field: TextField,
    },
    Delete {
        id: Id,
    },
    Settings(SettingsForm),
    Keys {
        scroll: u16,
    },
    QuitWhileDownloading,
    /// Asks whether to stop this download.
    StopDownload {
        id: u32,
    },
    /// Cutting a song by ear.
    Cut(CutView),
}

impl Overlay {
    pub fn is_none(&self) -> bool {
        matches!(self, Overlay::None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Down,
    ScrollUp,
    ScrollDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    pub kind: MouseKind,
    pub column: u16,
    pub row: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Key(KeyPress),
    Paste(String),
    Mouse(Mouse),
    Resize(u16, u16),
    /// Seconds since the program started.
    Tick(f64),
    /// The folder was read. Paths are sorted as they should be listed.
    Library {
        dir: PathBuf,
        files: Vec<PathBuf>,
    },
    Tags(Vec<Tags>),
    /// A song started; its length if the decoder knows it.
    Started {
        path: PathBuf,
        duration: Option<f64>,
    },
    Position(f64),
    Ended,
    PlayFailed {
        path: PathBuf,
        reason: String,
    },
    /// The sound device went away while playing.
    DeviceLost,
    /// No sound device could be opened.
    NoDevice(String),
    Peaks {
        path: PathBuf,
        peaks: Vec<f32>,
    },
    LinkInfo(LinkInfo),
    LinkFailed {
        url: String,
        reason: String,
    },
    /// Helper programs are being fetched.
    Helpers(Vec<Helper>),
    /// The helper programs work; downloads can start.
    ToolsReady,
    JobStarted(u32),
    JobProgress {
        id: u32,
        progress: f64,
    },
    JobDone {
        id: u32,
        path: PathBuf,
    },
    JobFailed {
        id: u32,
        message: String,
    },
    Deleted(PathBuf),
    Renamed {
        from: PathBuf,
        to: PathBuf,
        title: String,
    },
    SettingsSaved(Settings),
    /// The music folder chosen in settings did not exist, so it was made.
    FolderMade(String),
    /// A cut was saved as a new song.
    CutSaved {
        path: PathBuf,
        title: String,
    },
    CutFailed(String),
    /// Cutting needs ffmpeg, which is not there yet.
    CutNeedsFfmpeg,
    /// This file can only be cut by converting it.
    CutNeedsConversion,
    /// Something outside failed in a way the person can act on.
    Error(String),
    /// Something worth a quiet mention, such as a new version.
    Info(String),
    /// A command from the shell, for a player without a screen.
    Remote(Remote),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Play {
        path: PathBuf,
        from: f64,
    },
    /// Play part of a song in the cut view: from `from`, stopping at
    /// `until`. Positions are reported from the start of the song.
    Listen {
        path: PathBuf,
        from: f64,
        until: Option<f64>,
    },
    Pause,
    Resume,
    Stop,
    Seek(f64),
    /// Amplitude, 0.0 to 1.0.
    SetVolume(f32),
    /// Try the default sound device again, then play from `from`.
    ReopenAudio {
        path: PathBuf,
        from: f64,
    },
    LoadPeaks(PathBuf),
    ScanLibrary(PathBuf),
    LookUpLink(String),
    /// Save `start` to `end` of a song as a new file. `fetch` gets ffmpeg
    /// first if it is missing; `convert` allows converting the audio.
    SaveCut {
        path: PathBuf,
        start: f64,
        end: f64,
        fetch: bool,
        convert: bool,
    },
    StartDownload(DownloadRequest),
    CancelDownload(u32),
    DeleteFile(PathBuf),
    RenameFile {
        path: PathBuf,
        title: String,
    },
    /// Check and store new settings; the answer is `SettingsSaved` or `Error`.
    SaveSettings(Settings),
    SaveState(SavedState),
    /// Leave the interface and keep playing in the background.
    Detach(Box<Handover>),
    Quit(SavedState),
}

#[derive(Clone, Debug)]
pub struct App {
    pub now: f64,
    pub width: u16,
    pub height: u16,
    pub no_color: bool,
    pub settings: Settings,
    pub songs: Vec<Song>,
    index: HashMap<Id, usize>,
    next_id: Id,
    /// The folder has been read at least once.
    pub loaded: bool,
    pub search: TextField,
    /// Ids of the songs in the list as shown: all, or those matching the search.
    pub visible: Vec<Id>,
    pub selected: usize,
    pub top: usize,
    pub queue: Queue,
    pub show_next: bool,
    pub next_selected: usize,
    pub next_top: usize,
    pub playing: bool,
    /// The current song is open in the player. When false, space opens it.
    loaded_in_player: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub volume: u8,
    volume_changed: Option<f64>,
    pub no_device: Option<String>,
    pub peaks: Option<(PathBuf, Vec<f32>)>,
    peaks_asked: Option<PathBuf>,
    pub jobs: Vec<Job>,
    next_job: u32,
    /// The helper programs were found or fetched in this session.
    pub tools_ready: bool,
    /// Helper programs being fetched, for the add drawer.
    pub helpers: Vec<Helper>,
    pub notice: Option<Notice>,
    pub overlay: Overlay,
    /// Songs that failed in a row, to stop when every one fails.
    failures: usize,
    last_click: Option<(f64, u16, u16)>,
    /// Song the person had selected when a download started, to decide
    /// whether to select the new song when it arrives.
    jobs_selected: HashMap<u32, Option<Id>>,
    /// The song to open paused once the folder has been read.
    restore_song: Option<PathBuf>,
    /// Another player's queue and song, to carry on with once the folder is read.
    takeover: Option<Handover>,
    /// The state changed since the last draw.
    pub dirty: bool,
}

impl App {
    pub fn new(init: Init) -> App {
        let mut queue = Queue::new(init.seed);
        queue.shuffle = init.state.shuffle;
        queue.repeat = init.state.repeat;
        App {
            now: 0.0,
            width: init.width,
            height: init.height,
            no_color: init.no_color,
            settings: init.settings,
            songs: Vec::new(),
            index: HashMap::new(),
            next_id: 0,
            loaded: false,
            search: TextField::default(),
            visible: Vec::new(),
            selected: 0,
            top: 0,
            queue,
            show_next: false,
            next_selected: 0,
            next_top: 0,
            playing: false,
            loaded_in_player: false,
            position: init.state.position,
            duration: None,
            volume: init.state.volume.min(100),
            volume_changed: None,
            no_device: None,
            peaks: None,
            peaks_asked: None,
            jobs: Vec::new(),
            next_job: 1,
            tools_ready: false,
            helpers: Vec::new(),
            notice: None,
            overlay: Overlay::None,
            failures: 0,
            last_click: None,
            jobs_selected: HashMap::new(),
            restore_song: init.state.song,
            takeover: init.handover,
            dirty: true,
        }
    }

    /// The effects to run once at start.
    pub fn start(&self) -> Vec<Effect> {
        vec![
            Effect::SetVolume(amplitude(self.volume)),
            Effect::ScanLibrary(self.settings.library_dir.clone()),
        ]
    }

    pub fn song(&self, id: Id) -> Option<&Song> {
        self.index.get(&id).map(|&i| &self.songs[i])
    }

    pub fn current(&self) -> Option<&Song> {
        self.queue.current().and_then(|id| self.song(id))
    }

    pub fn selected_song(&self) -> Option<&Song> {
        self.visible
            .get(self.selected)
            .and_then(|&id| self.song(id))
    }

    /// The upcoming songs, as the queue view shows them.
    pub fn upcoming(&self) -> Vec<(Source, &Song)> {
        self.queue
            .upcoming()
            .into_iter()
            .filter_map(|(src, id)| self.song(id).map(|s| (src, s)))
            .collect()
    }

    pub fn saved_state(&self) -> SavedState {
        SavedState {
            shuffle: self.queue.shuffle,
            repeat: self.queue.repeat,
            volume: self.volume,
            song: self.current().map(|s| s.path.clone()),
            position: self.position,
        }
    }

    /// Everything another player needs to carry on.
    pub fn handover(&self) -> Handover {
        Handover {
            state: self.saved_state(),
            playing: self.playing,
            queue: self
                .queue
                .snapshot()
                .map(|id| self.song(id).map(|s| s.path.clone()).unwrap_or_default()),
        }
    }

    /// The length of the current song, from the decoder or the tags.
    pub fn length(&self) -> Option<f64> {
        self.duration
            .or_else(|| self.current().and_then(|s| s.duration))
    }

    /// The queue view replaces the list (narrow windows only).
    pub fn next_in_place(&self) -> bool {
        self.show_next && self.width < ui::SIDE_MIN_WIDTH
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice {
            text: text.into(),
            error: false,
            until: self.now + INFO_SECS,
        });
    }

    fn warn(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice {
            text: text.into(),
            error: true,
            until: self.now + ERROR_SECS,
        });
    }

    fn refilter(&mut self) {
        let keep = self.visible.get(self.selected).copied();
        let q = text::fold(self.search.text.trim());
        self.visible = self
            .songs
            .iter()
            .filter(|s| q.is_empty() || s.search.contains(&q))
            .map(|s| s.id)
            .collect();
        // Keep the selected song; if the search hides it, select the playing
        // song when it is shown.
        let at = |id: Id| self.visible.iter().position(|&v| v == id);
        self.selected = keep
            .and_then(at)
            .or_else(|| self.queue.current().and_then(at))
            .unwrap_or(0);
    }

    fn list_rows(&self) -> usize {
        ui::layout(self).list.map_or(1, |l| l.rows as usize).max(1)
    }

    /// Keep the selection on screen.
    fn scroll(&mut self) {
        let rows = self.list_rows();
        let len = self.visible.len();
        self.selected = self.selected.min(len.saturating_sub(1));
        self.top = clamp_top(self.top, self.selected, rows, len);
        let up = self.queue.upcoming().len();
        self.next_selected = self.next_selected.min(up.saturating_sub(1));
        self.next_top = clamp_top(self.next_top, self.next_selected, rows, up);
    }

    fn select_id(&mut self, id: Id) {
        if let Some(i) = self.visible.iter().position(|&v| v == id) {
            self.selected = i;
        }
    }

    // ---------- playback ----------

    fn play(&mut self, id: Option<Id>, from: f64, fx: &mut Vec<Effect>) {
        let Some(song) = id.and_then(|id| self.song(id)) else {
            self.stop(fx);
            return;
        };
        let path = song.path.clone();
        self.position = from;
        self.duration = None;
        self.playing = true;
        self.loaded_in_player = true;
        if self.no_device.is_some() {
            fx.push(Effect::ReopenAudio {
                path: path.clone(),
                from,
            });
        } else {
            fx.push(Effect::Play {
                path: path.clone(),
                from,
            });
        }
        if self.peaks.as_ref().map(|p| &p.0) != Some(&path)
            && self.peaks_asked.as_ref() != Some(&path)
        {
            self.peaks_asked = Some(path.clone());
            fx.push(Effect::LoadPeaks(path));
        }
        fx.push(Effect::SaveState(self.saved_state()));
    }

    fn stop(&mut self, fx: &mut Vec<Effect>) {
        if self.playing || self.loaded_in_player {
            fx.push(Effect::Stop);
        }
        self.playing = false;
        self.loaded_in_player = false;
        self.position = 0.0;
    }

    fn toggle_pause(&mut self, fx: &mut Vec<Effect>) {
        if self.queue.is_finished() {
            let id = self.queue.restart();
            self.play(id, 0.0, fx);
            return;
        }
        if self.current().is_none() {
            // Nothing chosen yet: play from the selected song.
            self.play_here(fx);
            return;
        }
        if self.playing {
            self.playing = false;
            fx.push(Effect::Pause);
            fx.push(Effect::SaveState(self.saved_state()));
        } else if !self.loaded_in_player || self.no_device.is_some() {
            self.play(self.queue.current(), self.position, fx);
        } else {
            self.playing = true;
            fx.push(Effect::Resume);
        }
    }

    fn play_here(&mut self, fx: &mut Vec<Effect>) {
        if self.visible.is_empty() {
            return;
        }
        let id = self.queue.start(self.visible.clone(), self.selected);
        self.failures = 0;
        self.play(id, 0.0, fx);
    }

    fn random(&mut self, fx: &mut Vec<Effect>) {
        let all: Vec<Id> = self.songs.iter().map(|s| s.id).collect();
        if all.is_empty() {
            self.warn("There are no songs to play. Press a to add one.");
            return;
        }
        let id = self.queue.random(all);
        self.failures = 0;
        if let Some(id) = id {
            self.select_id(id);
        }
        self.play(id, 0.0, fx);
    }

    fn advance(&mut self, auto: bool, fx: &mut Vec<Effect>) {
        let id = self.queue.advance(auto);
        self.play(id, 0.0, fx);
    }

    fn seek_by(&mut self, delta: f64, fx: &mut Vec<Effect>) {
        if self.current().is_none() {
            return;
        }
        let target = (self.position + delta).max(0.0);
        if let Some(len) = self.length() {
            if target >= len {
                self.advance(false, fx);
                return;
            }
        }
        self.seek_to(target, fx);
    }

    fn seek_to(&mut self, target: f64, fx: &mut Vec<Effect>) {
        self.position = target;
        if self.loaded_in_player {
            fx.push(Effect::Seek(target));
        }
    }

    fn change_volume(&mut self, delta: i16, fx: &mut Vec<Effect>) {
        let v = (self.volume as i16 + delta).clamp(0, 100) as u8;
        if v != self.volume {
            self.volume = v;
            fx.push(Effect::SetVolume(amplitude(v)));
        }
        self.volume_changed = Some(self.now);
        self.notify(format!("Volume {}%", self.volume));
    }

    // ---------- keys ----------

    fn key(&mut self, press: KeyPress, fx: &mut Vec<Effect>) {
        if self.notice.as_ref().is_some_and(|n| n.error) {
            self.notice = None;
        }
        let overlay = std::mem::replace(&mut self.overlay, Overlay::None);
        self.overlay = match overlay {
            Overlay::None => {
                self.list_key(press, fx);
                return;
            }
            Overlay::Search => self.search_key(press),
            Overlay::Add(form) => self.add_key(form, press, fx),
            Overlay::Rename { id, field } => self.rename_key(id, field, press, fx),
            Overlay::Delete { id } => self.delete_key(id, press, fx),
            Overlay::Settings(form) => self.settings_key(form, press, fx),
            Overlay::Keys { scroll } => keys_page_key(scroll, press),
            Overlay::StopDownload { id } => self.stop_download_key(id, press, fx),
            Overlay::Cut(view) => self.cut_key(view, press, fx),
            Overlay::QuitWhileDownloading => match press.key {
                Key::Char('y') | Key::Char('q') => {
                    fx.push(Effect::Quit(self.saved_state()));
                    Overlay::None
                }
                _ => Overlay::None,
            },
        };
    }

    fn list_key(&mut self, press: KeyPress, fx: &mut Vec<Effect>) {
        let Some(action) = keys::action(press) else {
            return;
        };
        let in_next = self.next_in_place();
        let rows = self.list_rows();
        match action {
            Action::Up
            | Action::Down
            | Action::PageUp
            | Action::PageDown
            | Action::Top
            | Action::Bottom => {
                let (sel, len) = if in_next {
                    (self.next_selected, self.queue.upcoming().len())
                } else {
                    (self.selected, self.visible.len())
                };
                let last = len.saturating_sub(1);
                let sel = match action {
                    Action::Up => sel.saturating_sub(1),
                    Action::Down => (sel + 1).min(last),
                    Action::PageUp => sel.saturating_sub(rows),
                    Action::PageDown => (sel + rows).min(last),
                    Action::Top => 0,
                    _ => last,
                };
                if in_next {
                    self.next_selected = sel;
                } else {
                    self.selected = sel;
                }
            }
            Action::PlayHere if in_next => {
                if let Some(&(src, _)) = self.queue.upcoming().get(self.next_selected) {
                    let id = self.queue.jump(src);
                    self.play(id, 0.0, fx);
                }
            }
            Action::PlayHere => self.play_here(fx),
            Action::Pause => self.toggle_pause(fx),
            Action::Next => {
                if self.current().is_some() {
                    self.advance(false, fx);
                }
            }
            Action::Prev => match self.queue.back(self.position) {
                Back::Restart => {
                    if self.current().is_some() {
                        self.seek_to(0.0, fx);
                    }
                }
                Back::Play(id) => self.play(Some(id), 0.0, fx),
            },
            Action::Back => self.seek_by(-5.0, fx),
            Action::Forward => self.seek_by(5.0, fx),
            Action::BackLong => self.seek_by(-30.0, fx),
            Action::ForwardLong => self.seek_by(30.0, fx),
            Action::Quieter => self.change_volume(-5, fx),
            Action::Louder => self.change_volume(5, fx),
            Action::Random => self.random(fx),
            Action::Shuffle => {
                self.queue.toggle_shuffle();
                self.notify(if self.queue.shuffle {
                    "Shuffle on."
                } else {
                    "Shuffle off."
                });
                fx.push(Effect::SaveState(self.saved_state()));
            }
            Action::Repeat => {
                self.queue.repeat = self.queue.repeat.cycle();
                self.notify(match self.queue.repeat {
                    Repeat::All => "Repeat all.",
                    Repeat::One => "Repeat this song.",
                    Repeat::Off => "Repeat off. Playback stops after the last song.",
                });
                fx.push(Effect::SaveState(self.saved_state()));
            }
            Action::Search => {
                self.show_next = self.show_next && !in_next;
                self.overlay = Overlay::Search;
            }
            Action::Add => self.open_add(),
            Action::Cut => self.open_cut(fx),
            Action::PlayNext => {
                if let Some(id) = self.visible.get(self.selected).copied() {
                    if let Some(song) = self.song(id) {
                        let title = song.title.clone();
                        self.queue.add_next(id);
                        self.notify(format!("{title} plays next."));
                    }
                }
            }
            Action::ToggleNext => {
                self.show_next = !self.show_next;
                self.next_selected = 0;
                self.next_top = 0;
            }
            Action::Rename => {
                if let Some(song) = self.selected_song() {
                    self.overlay = Overlay::Rename {
                        id: song.id,
                        field: TextField::new(&song.title),
                    };
                }
            }
            Action::Delete if in_next => {
                if let Some(&(src, _)) = self.queue.upcoming().get(self.next_selected) {
                    self.queue.remove(src);
                }
            }
            Action::Delete => {
                if let Some(song) = self.selected_song() {
                    self.overlay = Overlay::Delete { id: song.id };
                }
            }
            Action::Settings => {
                self.overlay = Overlay::Settings(SettingsForm {
                    row: 0,
                    editing: None,
                })
            }
            Action::Detach => {
                if self.playing {
                    fx.push(Effect::Detach(Box::new(self.handover())));
                } else {
                    self.notify("Nothing is playing. Press q to quit.");
                }
            }
            Action::Keys => self.overlay = Overlay::Keys { scroll: 0 },
            Action::Close => {
                if !self.search.text.is_empty() {
                    let keep = self.visible.get(self.selected).copied();
                    self.search.clear();
                    self.refilter();
                    if let Some(id) = keep.or(self.queue.current()) {
                        self.select_id(id);
                    }
                } else if self.show_next {
                    self.show_next = false;
                }
            }
            Action::Quit => {
                if self.jobs.is_empty() {
                    fx.push(Effect::Quit(self.saved_state()));
                } else {
                    self.overlay = Overlay::QuitWhileDownloading;
                }
            }
            Action::Refresh => fx.push(Effect::ScanLibrary(self.settings.library_dir.clone())),
            Action::StopDownload => match self.jobs.last() {
                Some(job) => self.overlay = Overlay::StopDownload { id: job.id },
                None => self.notify("Nothing is downloading."),
            },
        }
    }

    fn search_key(&mut self, press: KeyPress) -> Overlay {
        match press.key {
            Key::Enter => Overlay::None,
            Key::Esc => {
                // The song found stays selected.
                self.search.clear();
                self.refilter();
                Overlay::None
            }
            Key::Up | Key::Down => {
                let last = self.visible.len().saturating_sub(1);
                self.selected = if press.key == Key::Up {
                    self.selected.saturating_sub(1)
                } else {
                    (self.selected + 1).min(last)
                };
                Overlay::Search
            }
            _ => {
                if self.search.key(press) {
                    self.refilter();
                }
                Overlay::Search
            }
        }
    }

    fn open_add(&mut self) {
        self.overlay = Overlay::Add(AddForm::default());
    }

    /// The song already in the library that this link was downloaded from.
    pub fn already_added(&self, form: &AddForm) -> Option<Id> {
        let info = form.info.as_ref()?;
        if info.id.is_empty() || form.keep() != Keep::Whole {
            return None;
        }
        // A cut from the same video carries its link too; only a song of
        // about the video's length counts as the whole video.
        let whole = |s: &Song| match (s.duration, info.duration) {
            (Some(a), Some(b)) => (a - b).abs() < 3.0,
            _ => true,
        };
        self.songs
            .iter()
            .find(|s| s.video_id.as_deref() == Some(info.id.as_str()) && whole(s))
            .map(|s| s.id)
    }

    fn stop_download_key(&mut self, id: u32, press: KeyPress, fx: &mut Vec<Effect>) -> Overlay {
        match press.key {
            Key::Char('y') => {
                fx.push(Effect::CancelDownload(id));
                Overlay::None
            }
            Key::Tab => {
                let at = self.jobs.iter().position(|j| j.id == id).unwrap_or(0);
                match self.jobs.get((at + 1) % self.jobs.len().max(1)) {
                    Some(j) => Overlay::StopDownload { id: j.id },
                    None => Overlay::None,
                }
            }
            _ => Overlay::None,
        }
    }

    fn add_key(&mut self, mut form: AddForm, press: KeyPress, fx: &mut Vec<Effect>) -> Overlay {
        if form.waiting.is_some() {
            // Only closing is possible while the helpers arrive; the
            // download goes on either way.
            return match press.key {
                Key::Esc | Key::Enter => Overlay::None,
                _ => Overlay::Add(form),
            };
        }
        match press.key {
            Key::Esc => return Overlay::None,
            Key::Tab | Key::Down => form.focus = (form.focus + 1) % 5,
            Key::BackTab | Key::Up => form.focus = (form.focus + 4) % 5,
            Key::Enter => {
                let url = form.fields[ADD_LINK].text.trim().to_string();
                if url.is_empty() {
                    form.error = Some("Paste a YouTube link first.".into());
                    form.focus = ADD_LINK;
                    return Overlay::Add(form);
                }
                let (start, end) = match form.keep() {
                    Keep::Invalid(e) => {
                        form.error = Some(e);
                        return Overlay::Add(form);
                    }
                    Keep::Whole => (None, None),
                    Keep::Part { start, end } => ((start > 0.0).then_some(start), end),
                };
                if let Some(song) = self.already_added(&form) {
                    self.select_id(song);
                    self.play_here(fx);
                    return Overlay::None;
                }
                let info = form.info.as_ref().filter(|i| i.url == url);
                let title = non_empty(&form.fields[ADD_TITLE].text)
                    .or_else(|| info.map(|i| i.title.clone()))
                    .unwrap_or_default();
                let artist = non_empty(&form.fields[ADD_ARTIST].text)
                    .or_else(|| info.map(|i| i.channel.clone()))
                    .unwrap_or_default();
                let id = self.next_job;
                self.next_job += 1;
                let shown = if title.is_empty() {
                    url.clone()
                } else {
                    title.clone()
                };
                self.jobs.push(Job {
                    id,
                    title: shown,
                    progress: 0.0,
                    state: JobState::Waiting,
                });
                self.jobs_selected
                    .insert(id, self.visible.get(self.selected).copied());
                fx.push(Effect::StartDownload(DownloadRequest {
                    id,
                    url,
                    title,
                    artist,
                    start,
                    end,
                }));
                if !self.tools_ready {
                    form.waiting = Some(id);
                    return Overlay::Add(form);
                }
                return Overlay::None;
            }
            _ => {
                if form.fields[form.focus].key(press) {
                    form.error = None;
                }
            }
        }
        self.look_up(&mut form, fx);
        Overlay::Add(form)
    }

    fn look_up(&mut self, form: &mut AddForm, fx: &mut Vec<Effect>) {
        let link = form.fields[ADD_LINK].text.trim().to_string();
        if link != form.looked_up && looks_like_link(&link) {
            form.looked_up = link.clone();
            form.info = None;
            fx.push(Effect::LookUpLink(link));
        }
    }

    fn rename_key(
        &mut self,
        id: Id,
        mut field: TextField,
        press: KeyPress,
        fx: &mut Vec<Effect>,
    ) -> Overlay {
        match press.key {
            Key::Esc => Overlay::None,
            Key::Enter => {
                let title = field.text.trim().to_string();
                if let Some(song) = self.song(id) {
                    if !title.is_empty() && title != song.title {
                        fx.push(Effect::RenameFile {
                            path: song.path.clone(),
                            title,
                        });
                    }
                }
                Overlay::None
            }
            _ => {
                field.key(press);
                Overlay::Rename { id, field }
            }
        }
    }

    fn delete_key(&mut self, id: Id, press: KeyPress, fx: &mut Vec<Effect>) -> Overlay {
        match press.key {
            Key::Char('y') => {
                if let Some(song) = self.song(id) {
                    fx.push(Effect::DeleteFile(song.path.clone()));
                }
                Overlay::None
            }
            Key::Char('n') | Key::Esc => Overlay::None,
            _ => Overlay::Delete { id },
        }
    }

    fn settings_key(
        &mut self,
        mut form: SettingsForm,
        press: KeyPress,
        fx: &mut Vec<Effect>,
    ) -> Overlay {
        let row = SETTINGS_ROWS[form.row];
        if let Some(mut field) = form.editing.take() {
            match press.key {
                Key::Esc => {}
                Key::Enter => {
                    let value = field.text.trim().to_string();
                    match row {
                        SettingsRow::Folder => {
                            if !value.is_empty() {
                                let mut s = self.settings.clone();
                                s.library_dir = PathBuf::from(&value);
                                s.library_label = value;
                                fx.push(Effect::SaveSettings(s));
                            }
                        }
                        SettingsRow::Volume => {
                            match value.trim_end_matches('%').trim().parse::<u8>() {
                                Ok(v) if v <= 100 => {
                                    let delta = v as i16 - self.volume as i16;
                                    self.change_volume(delta, fx);
                                }
                                _ => self.warn("Volume is a number from 0 to 100."),
                            }
                        }
                        SettingsRow::SignIn => {}
                    }
                }
                _ => {
                    field.key(press);
                    form.editing = Some(field);
                }
            }
            return Overlay::Settings(form);
        }
        match press.key {
            Key::Esc => return Overlay::None,
            Key::Up | Key::Char('k') => form.row = form.row.saturating_sub(1),
            Key::Down | Key::Char('j') | Key::Tab => {
                form.row = (form.row + 1).min(SETTINGS_ROWS.len() - 1)
            }
            Key::Left | Key::Char('-') if row == SettingsRow::Volume => self.change_volume(-5, fx),
            Key::Right | Key::Char('+') | Key::Char('=') if row == SettingsRow::Volume => {
                self.change_volume(5, fx)
            }
            Key::Enter => match row {
                SettingsRow::Folder => {
                    form.editing = Some(TextField::new(&self.settings.library_label))
                }
                SettingsRow::Volume => {
                    form.editing = Some(TextField::new(&self.volume.to_string()))
                }
                SettingsRow::SignIn => {
                    let mut s = self.settings.clone();
                    let i = s
                        .sign_in
                        .as_deref()
                        .and_then(|b| BROWSERS.iter().position(|&x| x.eq_ignore_ascii_case(b)));
                    s.sign_in = match i {
                        None => Some(BROWSERS[0].to_string()),
                        Some(i) if i + 1 < BROWSERS.len() => Some(BROWSERS[i + 1].to_string()),
                        Some(_) => None,
                    };
                    self.settings.sign_in = s.sign_in.clone();
                    fx.push(Effect::SaveSettings(s));
                }
            },
            Key::Char('q') if self.jobs.is_empty() => fx.push(Effect::Quit(self.saved_state())),
            Key::Char('q') => return Overlay::QuitWhileDownloading,
            _ => {}
        }
        Overlay::Settings(form)
    }

    // ---------- mouse ----------

    fn mouse(&mut self, m: Mouse, fx: &mut Vec<Effect>) {
        if !self.overlay.is_none() && !matches!(self.overlay, Overlay::Search) {
            return;
        }
        let layout = ui::layout(self);
        let in_next = self.next_in_place();
        match m.kind {
            MouseKind::ScrollUp | MouseKind::ScrollDown => {
                let down = m.kind == MouseKind::ScrollDown;
                let (sel, len) = if in_next {
                    (&mut self.next_selected, self.queue.upcoming().len())
                } else {
                    (&mut self.selected, self.visible.len())
                };
                *sel = if down {
                    (*sel + 3).min(len.saturating_sub(1))
                } else {
                    sel.saturating_sub(3)
                };
            }
            MouseKind::Down => {
                let double = self.last_click.is_some_and(|(t, c, r)| {
                    self.now - t < DOUBLE_CLICK && r == m.row && c.abs_diff(m.column) <= 2
                });
                self.last_click = Some((self.now, m.column, m.row));
                if let Some(list) = layout.list {
                    let x_end = list.width;
                    if m.row >= list.y && m.row < list.y + list.rows && m.column < x_end {
                        let i = (m.row - list.y) as usize;
                        if in_next {
                            let idx = self.next_top + i;
                            if idx < self.queue.upcoming().len() {
                                self.next_selected = idx;
                                if double {
                                    self.list_key(KeyPress::plain(Key::Enter), fx);
                                }
                            }
                        } else {
                            let idx = self.top + i;
                            if idx < self.visible.len() {
                                self.selected = idx;
                                if double {
                                    self.play_here(fx);
                                }
                            }
                        }
                        return;
                    }
                }
                if let (Some(p), Some(len)) = (layout.player, self.length()) {
                    let on_wave = m.row >= p.wave_y && m.row < p.wave_y + p.wave_rows;
                    let n = self.width.saturating_sub(2 * ui::MARGIN);
                    if on_wave && m.column >= ui::MARGIN && m.column < ui::MARGIN + n && n > 0 {
                        let f = (m.column - ui::MARGIN) as f64 / n as f64;
                        self.seek_to(f * len, fx);
                    }
                }
            }
        }
    }

    // ---------- outside events ----------

    fn library(&mut self, dir: PathBuf, files: Vec<PathBuf>, fx: &mut Vec<Effect>) {
        let first = !self.loaded;
        self.loaded = true;
        if dir != self.settings.library_dir {
            return;
        }
        let selected = self.visible.get(self.selected).copied();
        let old: HashMap<PathBuf, Song> =
            self.songs.drain(..).map(|s| (s.path.clone(), s)).collect();
        let mut songs = Vec::with_capacity(files.len());
        for path in files {
            match old.get(&path) {
                Some(s) => songs.push(s.clone()),
                None => {
                    let id = self.next_id;
                    self.next_id += 1;
                    songs.push(Song::new(id, path));
                }
            }
        }
        self.songs = songs;
        self.index = self
            .songs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        let index = &self.index;
        if self.queue.retain(|id| index.contains_key(&id)) {
            // The playing song is gone from the folder.
            self.advance(false, fx);
        }
        self.refilter();
        if let Some(id) = selected {
            self.select_id(id);
        }
        if first {
            self.restore(fx);
        }
    }

    /// Open paused at the song that was playing when the program last closed,
    /// or carry on from another player.
    fn restore(&mut self, fx: &mut Vec<Effect>) {
        if let Some(h) = self.takeover.take() {
            self.restore_song = None;
            self.take_over(h, fx);
            return;
        }
        let Some(path) = self.restore_song.take() else {
            return;
        };
        let Some(id) = self.songs.iter().find(|s| s.path == path).map(|s| s.id) else {
            self.position = 0.0;
            return;
        };
        let all: Vec<Id> = self.visible.clone();
        let Some(i) = all.iter().position(|&v| v == id) else {
            return;
        };
        let position = self.position;
        self.queue.start(all, i);
        self.select_id(id);
        self.position = position;
        self.playing = false;
        self.loaded_in_player = false;
        self.peaks_asked = Some(path.clone());
        fx.push(Effect::LoadPeaks(path));
    }

    /// Carry on with another player's queue, song and place.
    fn take_over(&mut self, h: Handover, fx: &mut Vec<Effect>) {
        let by_path: HashMap<PathBuf, Id> =
            self.songs.iter().map(|s| (s.path.clone(), s.id)).collect();
        // Songs outside this folder get ids no song has, and are then dropped.
        let mut unknown = self.next_id;
        let queue = h.queue.map(|p| {
            by_path.get(&p).copied().unwrap_or_else(|| {
                unknown += 1;
                unknown
            })
        });
        self.queue.restore(queue);
        let index = &self.index;
        let gone = unknown > self.next_id && self.queue.retain(|id| index.contains_key(&id));
        let Some(id) = self.queue.current().filter(|_| !gone) else {
            self.position = 0.0;
            if h.state.song.is_some() {
                self.notify("The song that was playing is not in this music folder.");
            }
            return;
        };
        self.select_id(id);
        let position = h.state.position;
        if h.playing {
            self.failures = 0;
            self.play(Some(id), position, fx);
        } else {
            self.position = position;
            self.playing = false;
            self.loaded_in_player = false;
            if let Some(path) = self.song(id).map(|s| s.path.clone()) {
                self.peaks_asked = Some(path.clone());
                fx.push(Effect::LoadPeaks(path));
            }
        }
    }

    fn tags(&mut self, tags: Vec<Tags>) {
        let by_path: HashMap<&Path, usize> = self
            .songs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.path.as_path(), i))
            .collect();
        let mut changes = Vec::new();
        for t in &tags {
            if let Some(&i) = by_path.get(t.path.as_path()) {
                changes.push((i, t));
            }
        }
        for (i, t) in changes {
            let s = &mut self.songs[i];
            if let Some(title) = t.title.as_ref().filter(|t| !t.trim().is_empty()) {
                s.title = title.trim().to_string();
            }
            if let Some(artist) = t.artist.as_ref().filter(|t| !t.trim().is_empty()) {
                s.artist = artist.trim().to_string();
            }
            if t.duration.is_some() {
                s.duration = t.duration;
            }
            if t.video_id.is_some() {
                s.video_id = t.video_id.clone();
            }
            s.refresh_search();
        }
        if !self.search.text.is_empty() {
            self.refilter();
        }
    }

    /// Put a new file in the list at once, so that Enter can play it; the
    /// folder scan that follows keeps its id.
    fn add_file(&mut self, path: PathBuf) -> Id {
        if let Some(s) = self.songs.iter().find(|s| s.path == path) {
            return s.id;
        }
        let song_id = self.next_id;
        self.next_id += 1;
        let song = Song::new(song_id, path.clone());
        let pos = self
            .songs
            .iter()
            .position(|s| sort_key(&s.path) > sort_key(&path))
            .unwrap_or(self.songs.len());
        self.songs.insert(pos, song);
        self.index = self
            .songs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        let keep = self.visible.get(self.selected).copied();
        self.refilter();
        if let Some(k) = keep {
            self.select_id(k);
        }
        song_id
    }

    fn job_done(&mut self, id: u32, path: PathBuf, fx: &mut Vec<Effect>) {
        let selected_then = self.jobs_selected.remove(&id).flatten();
        self.jobs.retain(|j| j.id != id);
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !self.songs.iter().any(|s| s.path == path) {
            let song_id = self.add_file(path);
            let title = self.song(song_id).map(|s| s.title.clone()).unwrap_or(name);
            if self.visible.get(self.selected).copied() == selected_then || self.visible.len() == 1
            {
                self.select_id(song_id);
                self.notify(format!("Added {title}. Enter plays it."));
            } else {
                self.notify(format!("Added {title}."));
            }
        } else {
            self.notify(format!("Added {name}."));
        }
        fx.push(Effect::ScanLibrary(self.settings.library_dir.clone()));
    }
}

fn non_empty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn sort_key(path: &Path) -> String {
    file_name(path).to_lowercase()
}

pub fn looks_like_link(s: &str) -> bool {
    let s = s.trim();
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    let host = rest.split(['/', '?']).next().unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host);
    matches!(
        host,
        "youtube.com" | "youtu.be" | "m.youtube.com" | "music.youtube.com"
    ) && rest.len() > host.len() + 1
}

/// Perceptual volume: half the level sounds about half as loud.
pub fn amplitude(level: u8) -> f32 {
    let l = level.min(100) as f32 / 100.0;
    l * l
}

fn clamp_top(top: usize, sel: usize, rows: usize, len: usize) -> usize {
    let top = top.clamp(sel.saturating_sub(rows.saturating_sub(1)), sel);
    top.min(len.saturating_sub(rows))
}

fn keys_page_key(scroll: u16, press: KeyPress) -> Overlay {
    let scroll = match press.key {
        Key::Esc | Key::Char('?') | Key::Char('q') | Key::Enter => return Overlay::None,
        Key::Down | Key::Char('j') => scroll.saturating_add(1),
        Key::Up | Key::Char('k') => scroll.saturating_sub(1),
        Key::PageDown | Key::Char(' ') => scroll.saturating_add(10),
        Key::PageUp => scroll.saturating_sub(10),
        Key::Home | Key::Char('g') => 0,
        _ => scroll,
    };
    Overlay::Keys { scroll }
}

/// Apply one message. The returned effects are for the outside to run.
pub fn update(app: &mut App, msg: Msg) -> Vec<Effect> {
    let mut fx = Vec::new();
    let mut dirty = true;
    match msg {
        Msg::Key(k) => app.key(k, &mut fx),
        Msg::Paste(text) => match &mut app.overlay {
            Overlay::Search => {
                app.search.insert(&text);
                app.refilter();
            }
            Overlay::Add(form) => {
                let focus = form.focus;
                form.fields[focus].insert(&text);
                form.error = None;
                let mut form = form.clone();
                app.look_up(&mut form, &mut fx);
                app.overlay = Overlay::Add(form);
            }
            Overlay::Rename { field, .. } => field.insert(&text),
            Overlay::Settings(SettingsForm {
                editing: Some(field),
                ..
            }) => field.insert(&text),
            Overlay::None if looks_like_link(&text) => {
                let mut form = AddForm::default();
                form.fields[ADD_LINK].insert(&text);
                form.focus = ADD_START;
                app.look_up(&mut form, &mut fx);
                app.overlay = Overlay::Add(form);
            }
            _ => dirty = false,
        },
        Msg::Mouse(m) => app.mouse(m, &mut fx),
        Msg::Resize(w, h) => {
            app.width = w;
            app.height = h;
        }
        Msg::Tick(now) => {
            app.now = now;
            dirty = false;
            if app.notice.as_ref().is_some_and(|n| now >= n.until) {
                app.notice = None;
                dirty = true;
            }
            if app
                .volume_changed
                .is_some_and(|t| now - t >= VOLUME_SAVE_DELAY)
            {
                app.volume_changed = None;
                fx.push(Effect::SaveState(app.saved_state()));
            }
        }
        Msg::Library { dir, files } => app.library(dir, files, &mut fx),
        Msg::Tags(tags) => app.tags(tags),
        Msg::Started { path, duration } if matches!(&app.overlay, Overlay::Cut(v) if v.path == path) =>
        {
            if let (Overlay::Cut(v), Some(d)) = (&mut app.overlay, duration) {
                if d > 0.0 && (d - v.len).abs() > 0.5 {
                    v.len = d;
                    v.end = v.end.min(d);
                    v.start = v.start.min((d - MIN_CUT).max(0.0));
                }
            }
            app.no_device = None;
        }
        Msg::Position(p) if matches!(app.overlay, Overlay::Cut(_)) => {
            if let Overlay::Cut(v) = &mut app.overlay {
                v.position = p;
            }
        }
        Msg::Ended if matches!(app.overlay, Overlay::Cut(_)) => {
            if let Overlay::Cut(v) = &mut app.overlay {
                v.playing = false;
            }
        }
        Msg::PlayFailed { path, reason } if matches!(&app.overlay, Overlay::Cut(v) if v.path == path) => {
            if let Overlay::Cut(view) = std::mem::replace(&mut app.overlay, Overlay::None) {
                app.close_cut(&view, &mut fx);
                app.warn(format!("Could not play {}: {reason}.", view.title));
            }
        }
        Msg::Started { path, duration } => {
            if app.current().is_some_and(|s| s.path == path) {
                app.failures = 0;
                app.duration = duration;
                app.no_device = None;
            }
        }
        Msg::Position(p) => {
            let before = (app.position * 4.0) as i64;
            app.position = p;
            dirty = (p * 4.0) as i64 != before;
        }
        Msg::Ended => {
            if app.playing {
                app.advance(true, &mut fx);
                if !app.playing {
                    app.position = 0.0;
                }
            } else {
                dirty = false;
            }
        }
        Msg::PlayFailed { path, reason } => {
            let name = app
                .songs
                .iter()
                .find(|s| s.path == path)
                .map(|s| s.title.clone())
                .unwrap_or_else(|| file_name(&path));
            app.failures += 1;
            if app.failures >= app.songs.len().max(1) {
                app.stop(&mut fx);
                app.warn("None of the songs could be played. Check the music folder.");
            } else {
                app.warn(format!("Could not play {name}: {reason}. Skipped it."));
                if app.current().is_some_and(|s| s.path == path) {
                    app.advance(true, &mut fx);
                }
            }
        }
        Msg::DeviceLost => {
            app.playing = false;
            app.loaded_in_player = false;
            app.no_device = Some("The sound device went away.".into());
            app.warn("The sound device went away. Press space to try again.");
        }
        Msg::NoDevice(reason) => {
            app.playing = false;
            app.loaded_in_player = false;
            app.no_device = Some(reason);
        }
        Msg::Peaks { path, peaks } => {
            if app.peaks_asked.as_ref() == Some(&path) {
                app.peaks_asked = None;
            }
            app.peaks = Some((path, peaks));
        }
        Msg::LinkInfo(info) => {
            if let Overlay::Add(form) = &mut app.overlay {
                if form.fields[ADD_LINK].text.trim() == info.url {
                    if form.fields[ADD_TITLE].text.is_empty() {
                        form.fields[ADD_TITLE] = TextField::new(&info.title);
                    }
                    if form.fields[ADD_ARTIST].text.is_empty() {
                        form.fields[ADD_ARTIST] = TextField::new(&info.channel);
                    }
                    if let Some(start) = info.start {
                        if form.fields[ADD_START].text.is_empty() {
                            form.fields[ADD_START] = TextField::new(&text::time(start));
                        }
                    }
                    form.info = Some(info);
                }
            }
        }
        Msg::LinkFailed { url, reason } => {
            if let Overlay::Add(form) = &mut app.overlay {
                if form.fields[ADD_LINK].text.trim() == url {
                    form.error = Some(reason);
                }
            }
        }
        Msg::Helpers(list) => app.helpers = list,
        Msg::ToolsReady => {
            app.tools_ready = true;
            app.helpers.clear();
            if matches!(&app.overlay, Overlay::Add(f) if f.waiting.is_some()) {
                app.overlay = Overlay::None;
            }
        }
        Msg::JobStarted(id) => {
            if let Some(j) = app.jobs.iter_mut().find(|j| j.id == id) {
                j.state = JobState::Running;
            }
        }
        Msg::JobProgress { id, progress } => {
            if let Some(j) = app.jobs.iter_mut().find(|j| j.id == id) {
                let before = (j.progress * 100.0) as i64;
                j.progress = progress.clamp(0.0, 1.0);
                j.state = JobState::Running;
                dirty = (j.progress * 100.0) as i64 != before;
            }
        }
        Msg::JobDone { id, path } => app.job_done(id, path, &mut fx),
        Msg::JobFailed { id, message } => {
            if matches!(&app.overlay, Overlay::Add(f) if f.waiting == Some(id)) {
                app.overlay = Overlay::None;
            }
            if matches!(app.overlay, Overlay::StopDownload { id: s } if s == id) {
                app.overlay = Overlay::None;
            }
            app.helpers.clear();
            app.jobs.retain(|j| j.id != id);
            app.jobs_selected.remove(&id);
            app.warn(message);
        }
        Msg::Deleted(path) => {
            if let Some(song) = app.songs.iter().find(|s| s.path == path) {
                let (id, title) = (song.id, song.title.clone());
                let was_current = app.queue.forget(id);
                let sel = app.selected;
                app.songs.retain(|s| s.id != id);
                app.index = app
                    .songs
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (s.id, i))
                    .collect();
                app.refilter();
                app.selected = sel.min(app.visible.len().saturating_sub(1));
                if was_current {
                    if app.playing {
                        app.advance(false, &mut fx);
                    } else {
                        app.stop(&mut fx);
                    }
                }
                app.notify(format!("Deleted {title}."));
            }
        }
        Msg::Renamed { from, to, title } => {
            if let Some(song) = app.songs.iter_mut().find(|s| s.path == from) {
                song.path = to;
                song.title = title;
                song.refresh_search();
            }
        }
        Msg::SettingsSaved(settings) => {
            let rescan = settings.library_dir != app.settings.library_dir;
            app.settings = settings;
            if rescan {
                app.stop(&mut fx);
                app.queue.retain(|_| false);
                app.songs.clear();
                app.index.clear();
                app.visible.clear();
                app.loaded = false;
                app.search.clear();
                fx.push(Effect::ScanLibrary(app.settings.library_dir.clone()));
                app.notify(format!("Reading {}.", app.settings.library_label));
            }
        }
        Msg::FolderMade(label) => app.notify(format!(
            "{label} is a new, empty folder. If the name is wrong, change it in settings (,)."
        )),
        Msg::CutSaved { path, title } => app.cut_saved(path, title, &mut fx),
        Msg::CutFailed(reason) => app.cut_stopped(Stage::Marking, Some(reason)),
        Msg::CutNeedsFfmpeg => app.cut_stopped(Stage::NeedsFfmpeg, None),
        Msg::CutNeedsConversion => app.cut_stopped(Stage::NeedsConversion, None),
        Msg::Error(text) => app.warn(text),
        Msg::Info(text) => app.notify(text),
        Msg::Remote(r) => match r {
            Remote::Pause if app.playing => app.toggle_pause(&mut fx),
            Remote::Play if !app.playing => app.toggle_pause(&mut fx),
            Remote::Next if app.current().is_some() => app.advance(false, &mut fx),
            Remote::Stop => fx.push(Effect::Quit(app.saved_state())),
            _ => {}
        },
    }
    app.scroll();
    app.dirty |= dirty;
    fx
}

#[cfg(test)]
mod tests;
