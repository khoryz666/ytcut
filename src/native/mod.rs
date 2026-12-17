//! Everything that needs an operating system: sound, files, yt-dlp, the
//! terminal and the command line. It runs the app's effects and sends what
//! happens back as messages over one channel.

pub mod audio;
pub mod background;
pub mod cli;
pub mod control;
pub mod cut;
pub mod doctor;
pub mod downloads;
pub mod library;
pub mod peaks;
pub mod store;
pub mod term;
pub mod tools;
pub mod update;

use std::sync::mpsc::Sender;

use crate::app::{amplitude, Effect, Msg, SavedState};

/// What the loop should do after an effect.
pub enum Exit {
    Quit(SavedState),
    Detach(Box<crate::app::Handover>),
}

/// The workers that carry out effects.
pub struct Outside {
    pub tx: Sender<Msg>,
    audio: audio::Audio,
    library: library::Library,
    peaks: peaks::Peaks,
    downloads: downloads::Downloads,
    /// `ytcut play` from the shell does not change the saved state.
    pub save_state: bool,
}

impl Outside {
    pub fn start(tx: Sender<Msg>, settings: &crate::app::Settings) -> Outside {
        Outside {
            audio: audio::Audio::start(tx.clone()),
            library: library::Library::start(tx.clone()),
            peaks: peaks::Peaks::start(tx.clone(), store::cache_dir()),
            downloads: downloads::Downloads::start(
                tx.clone(),
                settings.library_dir.clone(),
                settings.sign_in.clone(),
            ),
            tx,
            save_state: true,
        }
    }

    /// Carry out effects; returns how to leave if one of them asks to.
    pub fn run(&mut self, effects: Vec<Effect>) -> Option<Exit> {
        let mut exit = None;
        for fx in effects {
            match fx {
                Effect::Play { path, from } => self.audio.play(path, from),
                Effect::Listen { path, from, until } => self.audio.listen(path, from, until),
                Effect::SaveCut {
                    path,
                    start,
                    end,
                    fetch,
                    convert,
                } => self.downloads.cut(path, start, end, fetch, convert),
                Effect::Pause => self.audio.pause(),
                Effect::Resume => self.audio.resume(),
                Effect::Stop => self.audio.stop(),
                Effect::Seek(t) => self.audio.seek(t),
                Effect::SetVolume(v) => self.audio.volume(v),
                Effect::ReopenAudio { path, from } => self.audio.reopen(path, from),
                Effect::LoadPeaks(p) => self.peaks.load(p),
                Effect::ScanLibrary(dir) => self.library.scan(dir),
                Effect::LookUpLink(url) => self.downloads.look_up(url),
                Effect::StartDownload(req) => self.downloads.download(req),
                Effect::CancelDownload(id) => self.downloads.cancel(id),
                Effect::DeleteFile(path) => {
                    let _ = self.tx.send(match library::delete(&path) {
                        Ok(()) => Msg::Deleted(path),
                        Err(e) => Msg::Error(e),
                    });
                }
                Effect::RenameFile { path, title } => {
                    let _ = self.tx.send(match library::rename(&path, &title) {
                        Ok(to) => Msg::Renamed {
                            from: path,
                            to,
                            title,
                        },
                        Err(e) => Msg::Error(e),
                    });
                }
                Effect::SaveSettings(s) => {
                    // A typed folder that does not exist is made, which a
                    // typo would do too, so say so.
                    let new = !store::expand(&s.library_label).exists();
                    match store::save_settings(s) {
                        Ok(s) => {
                            self.downloads
                                .settings(s.library_dir.clone(), s.sign_in.clone());
                            let label = s.library_label.clone();
                            let _ = self.tx.send(Msg::SettingsSaved(s));
                            if new {
                                let _ = self.tx.send(Msg::FolderMade(label));
                            }
                        }
                        Err(e) => {
                            let _ = self.tx.send(Msg::Error(e));
                        }
                    }
                }
                Effect::SaveState(s) => {
                    if self.save_state {
                        let _ = store::save_state(&s);
                    }
                }
                Effect::Detach(s) => exit = Some(Exit::Detach(s)),
                Effect::Quit(s) => exit = Some(Exit::Quit(s)),
            }
        }
        exit
    }

    /// The volume as the engine needs it, for callers outside `update`.
    pub fn volume(&self, level: u8) {
        self.audio.volume(amplitude(level));
    }
}

#[cfg(test)]
mod formats;
