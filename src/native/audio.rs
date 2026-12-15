//! The playback engine: one thread that owns the sound device and the decoder.
//! The interface and `ytcut play` both talk to it through `Audio`.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use crate::app::Msg;

enum Cmd {
    Play {
        path: PathBuf,
        from: f64,
    },
    /// Play from `from` and stop at `until`, to the sample.
    Part {
        path: PathBuf,
        from: f64,
        until: Option<f64>,
    },
    Pause,
    Resume,
    Stop,
    Seek(f64),
    Volume(f32),
    Reopen {
        path: PathBuf,
        from: f64,
    },
}

/// A handle to the playback thread. Dropping it stops playback.
pub struct Audio {
    tx: Sender<Cmd>,
}

impl Audio {
    /// Start the engine. It reports what happens as messages on `out`.
    pub fn start(out: Sender<Msg>) -> Audio {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("audio".into())
            .spawn(move || Engine::new(out).run(rx))
            .expect("could not start the playback thread");
        Audio { tx }
    }

    pub fn play(&self, path: PathBuf, from: f64) {
        let _ = self.tx.send(Cmd::Play { path, from });
    }
    /// Play part of a song: from `from`, stopping at `until`.
    pub fn listen(&self, path: PathBuf, from: f64, until: Option<f64>) {
        let _ = self.tx.send(Cmd::Part { path, from, until });
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }
    pub fn resume(&self) {
        let _ = self.tx.send(Cmd::Resume);
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
    pub fn seek(&self, to: f64) {
        let _ = self.tx.send(Cmd::Seek(to));
    }
    pub fn volume(&self, amplitude: f32) {
        let _ = self.tx.send(Cmd::Volume(amplitude));
    }
    pub fn reopen(&self, path: PathBuf, from: f64) {
        let _ = self.tx.send(Cmd::Reopen { path, from });
    }
}

struct Device {
    // The player must go before the sink that it plays into.
    player: Player,
    _sink: MixerDeviceSink,
    lost: Arc<AtomicBool>,
}

/// An open output stream keeps the sound server busy even when silent, so
/// the engine closes the device after this long without sound and opens it
/// again when needed.
const CLOSE_WHEN_IDLE: Duration = Duration::from_secs(3);

struct Engine {
    out: Sender<Msg>,
    device: Option<Device>,
    /// The song in the player, kept so it can be opened again after the
    /// device was closed while paused.
    path: Option<PathBuf>,
    /// Paused with the device closed: where to continue.
    parked: Option<f64>,
    /// Silent since then: paused, stopped or nothing loaded.
    idle_since: Option<Instant>,
    volume: f32,
    /// Something is playing or paused; when the player runs dry, the song ended.
    loaded: bool,
    paused: bool,
    last_position: f64,
    /// Where the player's own clock starts in the song: a part is cut from
    /// the decoder before playing, so its clock starts at zero.
    offset: f64,
}

impl Engine {
    fn new(out: Sender<Msg>) -> Engine {
        let mut e = Engine {
            out,
            device: None,
            path: None,
            parked: None,
            idle_since: Some(Instant::now()),
            volume: 1.0,
            loaded: false,
            paused: false,
            last_position: -1.0,
            offset: 0.0,
        };
        if let Err(reason) = e.open() {
            let _ = e.out.send(Msg::NoDevice(reason));
        }
        e
    }

    fn open(&mut self) -> Result<(), String> {
        silence_alsa();
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        let mut sink = DeviceSinkBuilder::from_default_device()
            .and_then(|b| {
                b.with_error_callback(move |e: cpal::Error| {
                    use cpal::ErrorKind::*;
                    if matches!(
                        e.kind(),
                        DeviceNotAvailable | HostUnavailable | StreamInvalidated
                    ) {
                        flag.store(true, Ordering::SeqCst);
                    }
                })
                .open_sink_or_fallback()
            })
            .map_err(|_| "No sound device was found.".to_string())?;
        sink.log_on_drop(false);
        let player = Player::connect_new(sink.mixer());
        player.set_volume(self.volume);
        self.device = Some(Device {
            player,
            _sink: sink,
            lost,
        });
        Ok(())
    }

    fn run(mut self, rx: mpsc::Receiver<Cmd>) {
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(cmd) => self.handle(cmd),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.watch();
        }
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play { path, from } => self.play(&path, from, None),
            Cmd::Part { path, from, until } => self.play(&path, from, Some(until)),
            Cmd::Reopen { path, from } => {
                self.device = None;
                match self.open() {
                    Ok(()) => self.play(&path, from, None),
                    Err(reason) => {
                        let _ = self.out.send(Msg::NoDevice(reason));
                    }
                }
            }
            Cmd::Pause => {
                if let Some(d) = &self.device {
                    d.player.pause();
                }
                self.paused = true;
                self.idle_since = Some(Instant::now());
            }
            Cmd::Resume => {
                if let (Some(from), Some(path)) = (self.parked.take(), self.path.clone()) {
                    self.play(&path, from, None);
                    return;
                }
                if let Some(d) = &self.device {
                    d.player.play();
                }
                self.paused = false;
                self.idle_since = None;
            }
            Cmd::Stop => {
                if let Some(d) = &self.device {
                    d.player.clear();
                }
                self.loaded = false;
                self.parked = None;
                self.idle_since = Some(Instant::now());
            }
            Cmd::Seek(to) => {
                let to = to.max(0.0);
                if let Some(p) = &mut self.parked {
                    *p = to;
                    let _ = self.out.send(Msg::Position(to));
                } else if let Some(d) = &self.device {
                    let _ = d
                        .player
                        .try_seek(Duration::from_secs_f64((to - self.offset).max(0.0)));
                    self.report_position(true);
                }
            }
            Cmd::Volume(v) => {
                self.volume = v.clamp(0.0, 1.0);
                if let Some(d) = &self.device {
                    d.player.set_volume(self.volume);
                }
            }
        }
    }

    /// Play `path` from `from`. With `part`, the decoder itself starts at
    /// `from` and ends at the given time, so the end is exact.
    fn play(&mut self, path: &Path, from: f64, part: Option<Option<f64>>) {
        if self.device.is_none() {
            if let Err(reason) = self.open() {
                let _ = self.out.send(Msg::NoDevice(reason));
                return;
            }
        }
        let Some(d) = &self.device else { return };
        d.player.clear();
        self.loaded = false;
        self.parked = None;
        self.path = Some(path.to_path_buf());
        self.idle_since = None;
        match open_decoder(path) {
            Ok(mut decoder) => {
                let duration = decoder.total_duration().map(|d| d.as_secs_f64());
                let mut offset = 0.0;
                match part {
                    Some(until) => {
                        let start = Duration::from_secs_f64(from.max(0.0));
                        if decoder.try_seek(start).is_ok() {
                            offset = from.max(0.0);
                        }
                        let rest = until.map(|u| (u - offset).max(0.0));
                        match rest {
                            Some(r) => d
                                .player
                                .append(decoder.take_duration(Duration::from_secs_f64(r))),
                            None => d.player.append(decoder),
                        }
                    }
                    None => {
                        d.player.append(decoder);
                        if from > 0.0 {
                            let _ = d.player.try_seek(Duration::from_secs_f64(from));
                        }
                    }
                }
                d.player.play();
                self.offset = offset;
                self.loaded = true;
                self.paused = false;
                self.last_position = -1.0;
                let _ = self.out.send(Msg::Started {
                    path: path.to_path_buf(),
                    duration,
                });
            }
            Err(reason) => {
                self.idle_since = Some(Instant::now());
                let _ = self.out.send(Msg::PlayFailed {
                    path: path.to_path_buf(),
                    reason,
                });
            }
        }
    }

    fn report_position(&mut self, force: bool) {
        let Some(d) = &self.device else { return };
        let p = d.player.get_pos().as_secs_f64() + self.offset;
        if force || (p - self.last_position).abs() >= 0.2 {
            self.last_position = p;
            let _ = self.out.send(Msg::Position(p));
        }
    }

    /// Notice the end of a song, a lost device, and the moving position.
    fn watch(&mut self) {
        self.close_when_idle();
        let Some(d) = &self.device else { return };
        if d.lost.load(Ordering::SeqCst) {
            self.device = None;
            self.loaded = false;
            let _ = self.out.send(Msg::DeviceLost);
            return;
        }
        if !self.loaded || self.paused {
            return;
        }
        if d.player.empty() {
            self.loaded = false;
            let _ = self.out.send(Msg::Ended);
            return;
        }
        self.report_position(false);
    }
}

impl Engine {
    fn close_when_idle(&mut self) {
        let idle = self
            .idle_since
            .is_some_and(|t| t.elapsed() >= CLOSE_WHEN_IDLE);
        let Some(d) = &self.device else { return };
        if !idle || d.lost.load(Ordering::SeqCst) {
            return;
        }
        if self.loaded && self.paused {
            self.parked = Some(d.player.get_pos().as_secs_f64() + self.offset);
        }
        self.loaded = false;
        self.device = None;
    }
}

fn open_decoder(path: &Path) -> Result<Decoder<BufReader<File>>, String> {
    let file = File::open(path).map_err(|e| crate::native::store::plain_io(&e))?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    Decoder::builder()
        .with_data(BufReader::new(file))
        .with_byte_len(len)
        .with_seekable(true)
        .with_hint(&ext(path))
        .build()
        .map_err(|_| "it is not a sound file ytcut can read".to_string())
}

fn ext(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// ALSA prints its own errors to the terminal; keep the screen clean.
#[cfg(target_os = "linux")]
fn silence_alsa() {
    type Handler = Option<
        unsafe extern "C" fn(
            *const std::ffi::c_char,
            std::ffi::c_int,
            *const std::ffi::c_char,
            std::ffi::c_int,
            *const std::ffi::c_char,
        ),
    >;
    extern "C" {
        fn snd_lib_error_set_handler(handler: Handler) -> std::ffi::c_int;
    }
    unsafe extern "C" fn quiet(
        _file: *const std::ffi::c_char,
        _line: std::ffi::c_int,
        _function: *const std::ffi::c_char,
        _err: std::ffi::c_int,
        _fmt: *const std::ffi::c_char,
    ) {
    }
    // SAFETY: the handler does nothing and lives for the whole program.
    unsafe {
        snd_lib_error_set_handler(Some(quiet));
    }
}

#[cfg(not(target_os = "linux"))]
fn silence_alsa() {}

/// Decode a whole file, for tests and peaks: samples per channel and the rate.
pub fn decoder(path: &Path) -> Result<Decoder<BufReader<File>>, String> {
    open_decoder(path)
}

/// The name of the sound output in use, for `ytcut doctor`.
pub fn device_name() -> Result<String, String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    silence_alsa();
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no sound output was found".to_string())?;
    let name = device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "unnamed".into());
    Ok(format!("{name} ({})", host.id().name()))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    /// A 440 Hz tone as a 16-bit mono WAV file.
    pub fn write_tone(path: &Path, secs: f64) {
        let rate = 8000u32;
        let n = (rate as f64 * secs) as u32;
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + n * 2).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((n * 2).to_le_bytes());
        for i in 0..n {
            let v = (i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() * 0.8;
            b.extend(((v * i16::MAX as f64) as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }
}
