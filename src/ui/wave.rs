//! The waveform: the song's shape, its progress bar, and where cuts are made.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Style};

use super::theme::{ACCENT, WAVE};

const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// The highest peak in each of `n` columns, scaled so the loudest is 1.
pub fn columns(peaks: &[f32], n: usize) -> Vec<f32> {
    if peaks.is_empty() || n == 0 {
        return vec![0.0; n];
    }
    let len = peaks.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = i * len / n;
        let b = ((i + 1) * len / n).max(a + 1).min(len);
        let v = peaks[a..b].iter().fold(0.0f32, |m, &p| m.max(p));
        out.push(v);
    }
    // Scale between a floor and the loudest column, so that loud, evenly
    // mastered songs still show their shape instead of a solid block. The
    // floor is half the level that 10% of the columns stay under, so quiet
    // parts and silence stay low.
    let max = out.iter().fold(0.0f32, |m, &v| m.max(v));
    if max > 0.0 {
        let mut sorted = out.clone();
        sorted.sort_by(f32::total_cmp);
        let floor = (sorted[sorted.len() / 10] * 0.5).min(max * 0.5);
        for v in &mut out {
            *v = ((*v - floor) / (max - floor)).clamp(0.0, 1.0);
        }
    }
    out
}

/// `n` columns for the part `a` to `b` seconds of a song `len` long.
pub fn part(peaks: &[f32], len: f64, a: f64, b: f64, n: usize) -> Vec<f32> {
    if peaks.is_empty() || len <= 0.0 || b <= a {
        return vec![0.0; n];
    }
    let at = |t: f64| {
        ((t / len) * peaks.len() as f64)
            .floor()
            .clamp(0.0, peaks.len() as f64) as usize
    };
    let (i, j) = (at(a), at(b).max(at(a) + 1).min(peaks.len()));
    let i = i.min(j.saturating_sub(1));
    // A zoomed part has fewer peaks than columns: repeat each one.
    let slice = &peaks[i..j];
    if slice.len() >= n {
        return columns(slice, n);
    }
    let wide: Vec<f32> = (0..n).map(|c| slice[c * slice.len() / n]).collect();
    columns(&wide, n)
}

/// The block for row `r` (0 is the top) of a waveform `h` rows tall, or
/// `None` where the column is lower than this row.
pub fn block(v: f32, r: u16, h: u16) -> Option<char> {
    let total = ((v as f64) * 8.0 * h as f64).round().max(1.0) as i64;
    let e = (total - 8 * (h as i64 - 1 - r as i64)).min(8);
    (e > 0).then(|| LEVELS[e as usize - 1])
}

/// Draw the progress waveform. Without peaks, a flat line still shows
/// progress.
#[allow(clippy::too_many_arguments)] // a drawing call: where, how big, what
pub fn progress(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    n: u16,
    h: u16,
    peaks: Option<&[f32]>,
    played: f64,
    bg: Color,
) {
    let cols = peaks.map(|p| columns(p, n as usize));
    let pc = (played.clamp(0.0, 1.0) * n as f64).round() as u16;
    for i in 0..n {
        let fg = if i < pc { ACCENT } else { WAVE };
        let style = Style::new().fg(fg).bg(bg);
        match &cols {
            Some(c) => {
                for r in 0..h {
                    if let Some(ch) = block(c[i as usize], r, h) {
                        buf[(x + i, y + r)].set_char(ch).set_style(style);
                    }
                }
            }
            None => {
                buf[(x + i, y + h - 1)].set_char('▁').set_style(style);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_stack_from_the_bottom() {
        assert_eq!(block(1.0, 0, 3), Some('█'));
        assert_eq!(block(0.5, 2, 3), Some('█'));
        assert_eq!(block(0.5, 1, 3), Some('▄'));
        assert_eq!(block(0.5, 0, 3), None);
        assert_eq!(block(0.0, 0, 1), Some('▁'));
    }

    #[test]
    fn columns_resample_and_normalise() {
        let c = columns(&[0.1, 0.2, 0.4, 0.2], 2);
        assert!((c[0] - 1.0 / 3.0).abs() < 1e-6 && c[1] == 1.0, "{c:?}");
        assert_eq!(columns(&[0.5], 3), vec![1.0, 1.0, 1.0]);
    }

    #[test]
    fn loud_songs_still_show_their_shape_and_silence_stays_low() {
        let loud: Vec<f32> = (0..100)
            .map(|i| 0.8 + 0.2 * (i / 10) as f32 / 9.0)
            .collect();
        let c = columns(&loud, 10);
        let lowest = c.iter().fold(1.0f32, |m, &v| m.min(v));
        assert!(lowest < 0.7, "loud song flattened: {c:?}");
        let mut quiet = vec![0.0; 50];
        quiet.extend(vec![0.9; 50]);
        let c = columns(&quiet, 10);
        assert_eq!(c[0], 0.0);
        assert_eq!(c[9], 1.0);
    }
}
