//! Four short pieces of music made in code, so that the demo plays real
//! sound without shipping recordings. Each piece loops; a song is one piece
//! played from an offset for its length, faded in and out.

/// Samples per second. Web Audio resamples to the device's rate.
pub const RATE: u32 = 22_050;

/// How many pieces there are.
pub const PIECES: usize = 4;

/// A piece of music, one channel.
pub struct Piece {
    pub samples: Vec<f32>,
    /// The loudest sample of each block of [`BLOCK`] samples.
    blocks: Vec<f32>,
}

const BLOCK: usize = 64;

impl Piece {
    /// Length in seconds.
    pub fn len(&self) -> f64 {
        self.samples.len() as f64 / RATE as f64
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

/// Fades at the start and end of a song, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fades {
    pub fade_in: f64,
    pub fade_out: f64,
}

impl Fades {
    /// A whole song, as it was recorded.
    pub const SONG: Fades = Fades {
        fade_in: 1.5,
        fade_out: 4.0,
    };
    /// A part cut from a song: no fades beyond a click-free edge.
    pub const PART: Fades = Fades {
        fade_in: 0.01,
        fade_out: 0.01,
    };

    /// Gain at `t` seconds into a song of `len` seconds.
    pub fn gain(&self, t: f64, len: f64) -> f64 {
        let a = if self.fade_in > 0.0 {
            (t / self.fade_in).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let b = if self.fade_out > 0.0 {
            ((len - t) / self.fade_out).clamp(0.0, 1.0)
        } else {
            1.0
        };
        a.min(b)
    }
}

/// Make piece `n` (0 to 3).
pub fn piece(n: usize) -> Piece {
    let samples = match n % PIECES {
        0 => keys(),
        1 => pulse(),
        2 => bells(),
        _ => pluck(),
    };
    let blocks = samples
        .chunks(BLOCK)
        .map(|c| c.iter().fold(0f32, |m, s| m.max(s.abs())))
        .collect();
    Piece { samples, blocks }
}

/// Waveform peaks of a song that plays `piece` from `offset` for `len`
/// seconds, as the native program computes them from a file: the loudest
/// sample in each of `count` equal parts.
pub fn peaks(piece: &Piece, offset: f64, len: f64, fades: Fades, count: usize) -> Vec<f32> {
    let n = piece.blocks.len();
    let all = piece.blocks.iter().fold(0f32, |m, &b| m.max(b));
    let per_sec = RATE as f64 / BLOCK as f64;
    (0..count)
        .map(|i| {
            let a = len * i as f64 / count as f64;
            let b = len * (i + 1) as f64 / count as f64;
            let first = ((offset + a) * per_sec).floor() as usize;
            let last = (((offset + b) * per_sec).ceil() as usize).max(first + 1);
            let loudest = if last - first >= n {
                all
            } else {
                (first..last).fold(0f32, |m, k| m.max(piece.blocks[k % n]))
            };
            let g = fades
                .gain(a, len)
                .max(fades.gain(b, len))
                .max(fades.gain((a + b) / 2.0, len));
            loudest * g as f32
        })
        .collect()
}

fn freq(midi: f64) -> f64 {
    440.0 * 2f64.powf((midi - 69.0) / 12.0)
}

/// A small, fixed random number generator, so the pieces never change.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

struct Track {
    out: Vec<f32>,
}

impl Track {
    fn new(secs: f64) -> Track {
        Track {
            out: vec![0.0; (secs * RATE as f64).round() as usize],
        }
    }

    /// Add a voice from `at` seconds: `f(t)` for `t` seconds after its
    /// start, for at most `dur` seconds. Wraps around the end, so that the
    /// piece loops without a gap.
    fn add(&mut self, at: f64, dur: f64, mut f: impl FnMut(f64) -> f64) {
        let start = (at * RATE as f64).round() as usize;
        let n = (dur * RATE as f64) as usize;
        let len = self.out.len();
        for i in 0..n {
            let t = i as f64 / RATE as f64;
            self.out[(start + i) % len] += f(t) as f32;
        }
    }

    /// A soft electric piano note.
    fn piano(&mut self, at: f64, midi: f64, vol: f64) {
        let f = freq(midi);
        self.add(at, 2.2, |t| {
            let env = (-t * 2.2).exp() * (t * 400.0).min(1.0);
            let w = std::f64::consts::TAU * f * t;
            vol * env
                * (w.sin() + 0.35 * (2.0 * w).sin() * (-t * 4.0).exp() + 0.12 * (3.0 * w).sin())
        });
    }

    /// A round bass note.
    fn bass(&mut self, at: f64, midi: f64, dur: f64, vol: f64) {
        let f = freq(midi);
        self.add(at, dur, |t| {
            let env = (t * 300.0).min(1.0) * ((dur - t) * 60.0).clamp(0.0, 1.0);
            let w = std::f64::consts::TAU * f * t;
            vol * env * (w.sin() + 0.25 * (2.0 * w).sin())
        });
    }

    /// A bright saw-like note, made of its first harmonics.
    fn saw(&mut self, at: f64, midi: f64, dur: f64, vol: f64) {
        let f = freq(midi);
        self.add(at, dur, |t| {
            let env = (t * 500.0).min(1.0) * (-t * 3.0).exp() * ((dur - t) * 80.0).clamp(0.0, 1.0);
            let w = std::f64::consts::TAU * f * t;
            let s: f64 = (1..=6).map(|k| (k as f64 * w).sin() / k as f64).sum();
            vol * env * s
        });
    }

    /// A bell: a sine with an inharmonic partial and a long tail.
    fn bell(&mut self, at: f64, midi: f64, vol: f64) {
        let f = freq(midi);
        self.add(at, 3.5, |t| {
            let w = std::f64::consts::TAU * f * t;
            let env = (t * 800.0).min(1.0);
            vol * env
                * ((-t * 1.1).exp() * w.sin()
                    + 0.4 * (-t * 3.0).exp() * (2.76 * w).sin()
                    + 0.2 * (-t * 6.0).exp() * (5.4 * w).sin())
        });
    }

    /// A slow pad chord tone.
    fn pad(&mut self, at: f64, midi: f64, dur: f64, vol: f64) {
        let f = freq(midi);
        self.add(at, dur, |t| {
            let env = (t / 0.8).min(1.0) * ((dur - t) / 0.8).clamp(0.0, 1.0);
            let w = std::f64::consts::TAU * f * t;
            // A triangle wave, softly detuned.
            let tri = |x: f64| (2.0 / std::f64::consts::PI) * x.sin().asin();
            vol * env * 0.5 * (tri(w) + tri(w * 1.004))
        });
    }

    fn kick(&mut self, at: f64, vol: f64) {
        self.add(at, 0.35, |t| {
            // A sine that falls from 140 Hz to 50 Hz.
            let phase =
                std::f64::consts::TAU * (50.0 * t + 90.0 * (1.0 - (-t * 30.0).exp()) / 30.0);
            vol * (-t * 9.0).exp() * phase.sin()
        });
    }

    /// Noise through a simple filter: `bright` near 1 keeps the highs.
    fn hiss(&mut self, at: f64, dur: f64, decay: f64, bright: f64, vol: f64, seed: u32) {
        let mut noise = Noise(seed.max(1));
        let mut low = 0.0;
        self.add(at, dur, |t| {
            let n = noise.next() as f64;
            low += (n - low) * (1.0 - bright);
            let high = n - low;
            vol * (-t * decay).exp() * high
        });
    }

    /// A plucked string (Karplus-Strong).
    fn pluck(&mut self, at: f64, midi: f64, vol: f64, seed: u32) {
        let period = (RATE as f64 / freq(midi)).round() as usize;
        let mut noise = Noise(seed.max(1));
        let mut line: Vec<f64> = (0..period).map(|_| noise.next() as f64).collect();
        let mut i = 0;
        self.add(at, 1.8, |_| {
            let a = line[i % period];
            let b = line[(i + 1) % period];
            line[i % period] = 0.497 * (a + b);
            i += 1;
            vol * a
        });
    }

    fn finish(mut self) -> Vec<f32> {
        let loudest = self.out.iter().fold(0f32, |m, s| m.max(s.abs()));
        if loudest > 0.0 {
            let k = 0.8 / loudest;
            self.out.iter_mut().for_each(|s| *s *= k);
        }
        self.out
    }
}

/// Slow electric piano over a soft beat, the last bars fuller.
fn keys() -> Vec<f32> {
    let beat = 60.0 / 90.0;
    let bar = beat * 4.0;
    let mut t = Track::new(bar * 12.0);
    // Am7, Fmaj7, Cmaj7, G6
    let chords: [[f64; 4]; 4] = [
        [57.0, 60.0, 64.0, 67.0],
        [53.0, 57.0, 60.0, 64.0],
        [48.0, 55.0, 59.0, 64.0],
        [55.0, 59.0, 62.0, 64.0],
    ];
    for b in 0..12 {
        let at = b as f64 * bar;
        let ch = chords[b % 4];
        let full = b >= 4;
        for (k, beat_at) in [0.0, 2.0, 3.5].iter().enumerate() {
            let vol = if k == 0 { 0.16 } else { 0.11 };
            for (j, &m) in ch.iter().enumerate() {
                t.piano(at + beat_at * beat + j as f64 * 0.012, m, vol);
            }
        }
        if full {
            t.bass(at, ch[0] - 12.0, beat * 1.8, 0.35);
            t.bass(at + 2.5 * beat, ch[0] - 12.0, beat * 1.2, 0.3);
            t.kick(at, 0.6);
            t.kick(at + 2.5 * beat, 0.45);
            for e in 0..8 {
                if e % 2 == 1 {
                    t.hiss(at + e as f64 * beat / 2.0, 0.08, 40.0, 0.92, 0.12, 7 + e);
                }
            }
            t.hiss(at + beat, 0.25, 14.0, 0.6, 0.25, 99);
            t.hiss(at + 3.0 * beat, 0.25, 14.0, 0.6, 0.25, 98);
        }
    }
    t.finish()
}

/// A quick synthesizer line over four on the floor.
fn pulse() -> Vec<f32> {
    let beat = 60.0 / 124.0;
    let bar = beat * 4.0;
    let mut t = Track::new(bar * 16.0);
    let roots = [45.0, 45.0, 41.0, 43.0];
    let arp = [0.0, 7.0, 12.0, 15.0, 12.0, 7.0, 3.0, 7.0];
    for b in 0..16 {
        let at = b as f64 * bar;
        let root = roots[b % 4];
        for e in 0..8 {
            let x = at + e as f64 * beat / 2.0;
            let up = if e % 2 == 1 { 12.0 } else { 0.0 };
            t.saw(x, root - 12.0 + up, beat / 2.0 * 0.9, 0.16);
        }
        if b >= 2 {
            for q in 0..4 {
                t.kick(at + q as f64 * beat, 0.7);
            }
            t.hiss(at + beat, 0.2, 18.0, 0.5, 0.3, 11);
            t.hiss(at + 3.0 * beat, 0.2, 18.0, 0.5, 0.3, 12);
        }
        if (8..14).contains(&b) {
            for s in 0..16 {
                let x = at + s as f64 * beat / 4.0;
                t.saw(x, root + 24.0 + arp[s % 8], beat / 4.0, 0.06);
            }
        }
    }
    t.finish()
}

/// Bells over a slow pad, with no beat, quiet at first.
fn bells() -> Vec<f32> {
    let beat = 60.0 / 72.0;
    let bar = beat * 4.0;
    let mut t = Track::new(bar * 9.0);
    let pads: [[f64; 3]; 3] = [[50.0, 57.0, 62.0], [48.0, 55.0, 64.0], [43.0, 50.0, 59.0]];
    let tune = [
        74.0, 76.0, 79.0, 81.0, 79.0, 76.0, 74.0, 71.0, 72.0, 74.0, 76.0, 74.0,
    ];
    for b in 0..9 {
        let at = b as f64 * bar;
        let quiet = if b < 3 { 0.5 } else { 1.0 };
        for &m in &pads[b / 3] {
            t.pad(at, m, bar, 0.05 * quiet);
        }
        for q in 0..4 {
            if (b + q) % 3 == 2 {
                continue;
            }
            let m = tune[(b * 4 + q) % tune.len()];
            t.bell(at + q as f64 * beat, m, 0.2 * quiet);
        }
    }
    t.finish()
}

/// Fingerpicked strings and a shaker.
fn pluck() -> Vec<f32> {
    let beat = 60.0 / 104.0;
    let bar = beat * 4.0;
    let mut t = Track::new(bar * 12.0);
    // E minor, C, G, D, picked bass-high-middle-high.
    let shapes: [[f64; 4]; 4] = [
        [40.0, 59.0, 55.0, 64.0],
        [48.0, 60.0, 55.0, 64.0],
        [43.0, 59.0, 55.0, 62.0],
        [50.0, 57.0, 54.0, 62.0],
    ];
    for b in 0..12 {
        let at = b as f64 * bar;
        let s = shapes[b % 4];
        for e in 0..8 {
            let m = if e == 0 { s[0] } else { s[1 + (e % 3)] };
            let vol = if e == 0 { 0.5 } else { 0.32 };
            t.pluck(at + e as f64 * beat / 2.0, m, vol, (b * 8 + e + 1) as u32);
        }
        if (4..10).contains(&b) {
            for e in 0..8 {
                let vol = if e % 2 == 0 { 0.08 } else { 0.05 };
                t.hiss(
                    at + e as f64 * beat / 2.0,
                    0.12,
                    25.0,
                    0.85,
                    vol,
                    31 + e as u32,
                );
            }
            t.kick(at, 0.35);
            t.kick(at + 2.0 * beat, 0.3);
        }
    }
    t.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_differ_and_are_not_silent() {
        let all: Vec<Piece> = (0..PIECES).map(piece).collect();
        for p in &all {
            assert!(p.len() > 25.0 && p.len() < 33.0, "{}", p.len());
            let loudest = p.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
            assert!((loudest - 0.8).abs() < 1e-3);
            assert!(p.samples.iter().all(|s| s.is_finite()));
        }
        for i in 0..PIECES {
            for j in i + 1..PIECES {
                assert_ne!(all[i].samples.len(), all[j].samples.len());
            }
        }
    }

    #[test]
    fn peaks_follow_the_fades() {
        let p = piece(0);
        let v = peaks(&p, 0.0, 200.0, Fades::SONG, 4000);
        assert_eq!(v.len(), 4000);
        assert!(v[0] < 0.05, "{}", v[0]);
        assert!(v[3999] < 0.1, "{}", v[3999]);
        assert!(v[2000] > 0.2);
    }
}
