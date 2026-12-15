//! Waveform peaks: decode a song on a worker thread, reduce it to 4,000
//! values, and keep them in the cache folder. 4,000 is enough for the cut
//! view's zoom to show tenths of a second in songs up to about seven minutes.

use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use rodio::Source;

use crate::app::Msg;

pub const COUNT: usize = 4000;
/// Long songs are sampled at this many places, each filling several peaks.
const SAMPLED: usize = 1000;
/// Songs longer than this are sampled instead of decoded whole.
const LONG: f64 = 20.0 * 60.0;
const CACHE_LIMIT: u64 = 50 * 1024 * 1024;

pub struct Peaks {
    tx: Sender<PathBuf>,
}

impl Peaks {
    pub fn start(out: Sender<Msg>, cache: PathBuf) -> Peaks {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("peaks".into())
            .spawn(move || work(rx, out, cache))
            .expect("could not start the peaks thread");
        Peaks { tx }
    }

    pub fn load(&self, path: PathBuf) {
        let _ = self.tx.send(path);
    }
}

fn work(rx: Receiver<PathBuf>, out: Sender<Msg>, cache: PathBuf) {
    while let Ok(mut path) = rx.recv() {
        // Only the newest request matters.
        while let Ok(p) = rx.try_recv() {
            path = p;
        }
        let peaks = load(&cache, &path).unwrap_or_default();
        if out.send(Msg::Peaks { path, peaks }).is_err() {
            return;
        }
    }
}

fn key(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    meta.len().hash(&mut h);
    mtime.hash(&mut h);
    Some(format!("{:016x}", h.finish()))
}

/// Peaks from the cache, or computed and stored.
pub fn load(cache: &Path, path: &Path) -> Option<Vec<f32>> {
    let dir = cache.join("peaks");
    let file = key(path).map(|k| dir.join(k));
    if let Some(bytes) = file.as_ref().and_then(|f| fs::read(f).ok()) {
        if bytes.len() == COUNT {
            return Some(bytes.iter().map(|&b| b as f32 / 255.0).collect());
        }
    }
    let peaks = compute(path)?;
    if let Some(file) = file {
        let bytes: Vec<u8> = peaks
            .iter()
            .map(|&p| (p.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        if fs::create_dir_all(&dir).is_ok() && fs::write(&file, bytes).is_ok() {
            trim(&dir);
        }
    }
    Some(peaks)
}

/// Keep the cache under its limit, removing the oldest files first.
fn trim(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= CACHE_LIMIT {
        return;
    }
    files.sort();
    for (_, len, p) in files {
        if total <= CACHE_LIMIT {
            break;
        }
        if fs::remove_file(p).is_ok() {
            total -= len;
        }
    }
}

/// The loudest sample in each of `COUNT` equal parts of the song, 0 to 1.
pub fn compute(path: &Path) -> Option<Vec<f32>> {
    let mut dec = crate::native::audio::decoder(path).ok()?;
    let rate = dec.sample_rate().get() as f64 * dec.channels().get() as f64;
    let len = dec.total_duration().map(|d| d.as_secs_f64());
    let mut peaks = vec![0f32; COUNT];
    match len {
        Some(len) if len > LONG => {
            // Seek to each part and read a moment of it.
            let started = Instant::now();
            let take = (rate * 0.05) as usize;
            let per = COUNT / SAMPLED;
            for (i, part) in peaks.chunks_mut(per).enumerate() {
                let at = len * i as f64 / SAMPLED as f64;
                if dec.try_seek(Duration::from_secs_f64(at)).is_err() {
                    return None;
                }
                let v = dec.by_ref().take(take).fold(0f32, |m, s| m.max(s.abs()));
                part.fill(v);
                if started.elapsed() > Duration::from_secs(2) {
                    break;
                }
            }
        }
        _ => {
            // Maxima of small blocks first, so that memory stays small.
            let mut blocks = Vec::new();
            let mut m = 0f32;
            for (i, s) in dec.enumerate() {
                m = m.max(s.abs());
                if i % 1024 == 1023 {
                    blocks.push(m);
                    m = 0.0;
                }
            }
            blocks.push(m);
            let n = blocks.len();
            for (i, p) in peaks.iter_mut().enumerate() {
                let a = (i * n / COUNT).min(n - 1);
                let b = ((i + 1) * n / COUNT).clamp(a + 1, n);
                *p = blocks[a..b].iter().fold(0f32, |m, &s| m.max(s));
            }
        }
    }
    Some(peaks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_songs_fill_every_peak() {
        let dir = std::env::temp_dir().join(format!("ytcut-peaks-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        crate::native::audio::tests::write_tone(&wav, 1.0);
        let p = compute(&wav).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(p.len(), COUNT);
        assert!(p.iter().all(|&v| v > 0.4), "{:?}", &p[990..]);
    }
}
