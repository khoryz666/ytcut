//! Cutting a song in the library by ear: listen, mark the start and the
//! end, and save the part as a new song. The original is never changed.

use std::path::PathBuf;

use super::{App, Effect, Overlay};
use crate::keys::{Key, KeyPress};
use crate::queue::Id;
use crate::text;

/// The shortest part that can be saved, in seconds.
pub const MIN_CUT: f64 = 1.0;
/// How much of the song before the end marker a preview plays.
pub const END_PREVIEW: f64 = 1.5;
/// How far the arrows move a marker, zoomed out and zoomed in.
pub const STEP: f64 = 1.0;
pub const FINE_STEP: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Start,
    End,
}

/// What was playing when the cut view opened, to go back to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    pub id: Id,
    pub position: f64,
    pub playing: bool,
}

/// Where saving stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Marking,
    /// ffmpeg is missing; Enter fetches it.
    NeedsFfmpeg,
    /// This file cannot be cut without converting it; Enter converts.
    NeedsConversion,
    Saving,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CutView {
    pub id: Id,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub len: f64,
    pub start: f64,
    pub end: f64,
    pub active: Marker,
    pub zoom: bool,
    /// Where the player is in this song.
    pub position: f64,
    pub playing: bool,
    pub stage: Stage,
    pub error: Option<String>,
    before: Option<Before>,
}

impl CutView {
    /// The time of the active marker.
    pub fn marker(&self) -> f64 {
        match self.active {
            Marker::Start => self.start,
            Marker::End => self.end,
        }
    }

    /// The part of the song the waveform shows: all of it, or when zoomed
    /// `columns` tenths of a second around the active marker.
    pub fn window(&self, columns: u16) -> (f64, f64) {
        let span = columns as f64 * FINE_STEP;
        if !self.zoom || span >= self.len {
            return (0.0, self.len);
        }
        let a = (self.marker() - span / 2.0).clamp(0.0, self.len - span);
        (a, a + span)
    }

    /// "0.27-2.42": the part kept, as it appears in the new song's name.
    pub fn label(&self) -> String {
        range_label(self.start, self.end)
    }
}

/// Minutes and seconds with dots, since a colon cannot be in a file name.
pub fn range_label(start: f64, end: f64) -> String {
    format!(
        "{}-{}",
        text::time(start.round()).replace(':', "."),
        text::time(end.round()).replace(':', ".")
    )
}

/// The length of a part as the screen says it, from the same whole seconds
/// as its name, so that "keeps 0:04" goes with "(0.03-0.07)".
pub fn kept(start: f64, end: f64) -> String {
    text::time(end.round() - start.round())
}

/// A time on a thousandth of a second, so that steps do not drift.
fn tidy(t: f64) -> f64 {
    (t * 1000.0).round() / 1000.0
}

impl App {
    /// `c`: open the cut view on the selected song.
    pub(super) fn open_cut(&mut self, fx: &mut Vec<Effect>) {
        let Some(song) = self.selected_song() else {
            return;
        };
        let (id, path) = (song.id, song.path.clone());
        let (title, artist) = (song.title.clone(), song.artist.clone());
        let is_current = self.queue.current() == Some(id);
        let len = song
            .duration
            .or(if is_current { self.length() } else { None });
        let Some(len) = len.filter(|l| *l > 0.0) else {
            self.warn(format!(
                "ytcut does not know how long {title} is, so it cannot be cut."
            ));
            return;
        };
        if len < MIN_CUT + 0.05 {
            self.warn(format!("{title} is too short to cut."));
            return;
        }
        let before = self.current().map(|s| Before {
            id: s.id,
            position: self.position,
            playing: self.playing,
        });
        let from = if is_current && self.position < len {
            self.position
        } else {
            0.0
        };
        // The queue's song is no longer in the player; it comes back when
        // the cut view closes.
        self.playing = false;
        self.loaded_in_player = false;
        let mut view = CutView {
            id,
            path: path.clone(),
            title,
            artist,
            len,
            start: 0.0,
            end: len,
            active: Marker::Start,
            zoom: false,
            position: from,
            playing: false,
            stage: Stage::Marking,
            error: None,
            before,
        };
        self.listen(&mut view, from, None, fx);
        if self.peaks.as_ref().map(|p| &p.0) != Some(&path)
            && self.peaks_asked.as_ref() != Some(&path)
        {
            self.peaks_asked = Some(path.clone());
            fx.push(Effect::LoadPeaks(path));
        }
        self.overlay = Overlay::Cut(view);
    }

    /// Play the song in the cut view from `from`, stopping at `until`.
    fn listen(&mut self, view: &mut CutView, from: f64, until: Option<f64>, fx: &mut Vec<Effect>) {
        view.position = from;
        view.playing = true;
        fx.push(Effect::Listen {
            path: view.path.clone(),
            from,
            until,
        });
    }

    /// A short preview after a marker moved: on from the start marker, or
    /// the last moments before the end marker.
    fn preview(&mut self, view: &mut CutView, fx: &mut Vec<Effect>) {
        match view.active {
            Marker::Start => self.listen(view, view.start, None, fx),
            Marker::End => {
                let from = (view.end - END_PREVIEW).max(view.start);
                self.listen(view, from, Some(view.end), fx);
            }
        }
    }

    /// Move the active marker, keeping start before end with at least
    /// `MIN_CUT` between them. Returns whether it moved.
    fn set_marker(view: &mut CutView, marker: Marker, t: f64) -> bool {
        let old = (view.start, view.end);
        match marker {
            Marker::Start => {
                view.start = tidy(t.clamp(0.0, (view.end - MIN_CUT).max(0.0)));
            }
            Marker::End => {
                view.end = tidy(t.clamp((view.start + MIN_CUT).min(view.len), view.len));
            }
        }
        view.active = marker;
        (view.start, view.end) != old
    }

    pub(super) fn cut_key(
        &mut self,
        mut view: CutView,
        press: KeyPress,
        fx: &mut Vec<Effect>,
    ) -> Overlay {
        match view.stage {
            Stage::Saving => {
                // Saving goes on in the background; Esc only leaves.
                if press.key == Key::Esc {
                    self.close_cut(&view, fx);
                    return Overlay::None;
                }
                return Overlay::Cut(view);
            }
            Stage::NeedsFfmpeg | Stage::NeedsConversion => {
                match press.key {
                    Key::Enter => {
                        let fetch = view.stage == Stage::NeedsFfmpeg;
                        self.save_cut(&mut view, fetch, !fetch, fx);
                    }
                    Key::Esc => view.stage = Stage::Marking,
                    _ => {}
                }
                return Overlay::Cut(view);
            }
            Stage::Marking => {}
        }
        view.error = None;
        match press.key {
            Key::Esc => {
                self.close_cut(&view, fx);
                return Overlay::None;
            }
            Key::Enter => self.save_cut(&mut view, false, false, fx),
            Key::Char('i') => {
                let at = view.position;
                Self::set_marker(&mut view, Marker::Start, at);
                if at > view.start + 0.05 {
                    self.notify("The start stays a second before the end.");
                }
            }
            Key::Char('o') => {
                let at = view.position;
                Self::set_marker(&mut view, Marker::End, at);
                if at + 0.05 < view.end {
                    self.notify("The end stays a second after the start.");
                }
            }
            Key::Left | Key::Right => {
                let step = if view.zoom { FINE_STEP } else { STEP };
                let delta = if press.key == Key::Left { -step } else { step };
                let (active, at) = (view.active, view.marker() + delta);
                if Self::set_marker(&mut view, active, at) {
                    self.preview(&mut view, fx);
                }
            }
            Key::Tab | Key::BackTab => {
                view.active = match view.active {
                    Marker::Start => Marker::End,
                    Marker::End => Marker::Start,
                };
            }
            Key::Char(' ') => {
                let (from, until) = (view.start, view.end);
                self.listen(&mut view, from, Some(until), fx);
            }
            Key::Char('z') => view.zoom = !view.zoom,
            _ => {}
        }
        Overlay::Cut(view)
    }

    fn save_cut(&mut self, view: &mut CutView, fetch: bool, convert: bool, fx: &mut Vec<Effect>) {
        view.stage = Stage::Saving;
        view.error = None;
        fx.push(Effect::SaveCut {
            path: view.path.clone(),
            start: view.start,
            end: view.end,
            fetch,
            convert,
        });
    }

    /// Leave the cut view and go back to what was playing before.
    pub(super) fn close_cut(&mut self, view: &CutView, fx: &mut Vec<Effect>) {
        fx.push(Effect::Stop);
        self.playing = false;
        self.loaded_in_player = false;
        match &view.before {
            Some(b) if b.playing => self.play(Some(b.id), b.position, fx),
            Some(b) => {
                // Paused before: stay paused there; space plays it again.
                self.position = b.position;
                if let Some(path) = self.song(b.id).map(|s| s.path.clone()) {
                    if self.peaks.as_ref().map(|p| &p.0) != Some(&path) {
                        self.peaks_asked = Some(path.clone());
                        fx.push(Effect::LoadPeaks(path));
                    }
                }
            }
            None => self.position = 0.0,
        }
    }

    /// The cut was saved as `path`, with `title` in its tags.
    pub(super) fn cut_saved(&mut self, path: PathBuf, title: String, fx: &mut Vec<Effect>) {
        if let Overlay::Cut(view) = std::mem::replace(&mut self.overlay, Overlay::None) {
            self.close_cut(&view, fx);
        }
        let id = self.add_file(path);
        self.select_id(id);
        if let Some(song) = self.index.get(&id).map(|&i| &mut self.songs[i]) {
            song.title = title.clone();
            song.refresh_search();
        }
        self.notify(format!("Saved {title}. Enter plays it."));
        fx.push(Effect::ScanLibrary(self.settings.library_dir.clone()));
    }

    pub(super) fn cut_stopped(&mut self, stage: Stage, error: Option<String>) {
        match &mut self.overlay {
            Overlay::Cut(view) => {
                view.stage = stage;
                view.error = error;
            }
            // The view was closed while saving.
            _ => self.warn(error.unwrap_or_else(|| {
                match stage {
                    Stage::NeedsFfmpeg => {
                        "The cut was not saved: it needs ffmpeg. Cut it again to get ffmpeg.".into()
                    }
                    _ => "The cut was not saved: this file can only be cut by converting it. \
                      Cut it again to convert it."
                        .into(),
                }
            })),
        }
    }
}
