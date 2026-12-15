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
    let max = out.iter().fold(0.0f32, |m, &v| m.max(v));
    if max > 0.0 {
        for v in &mut out {
            *v /= max;
        }
    }
    out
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
        assert_eq!(c, vec![0.5, 1.0]);
        assert_eq!(columns(&[0.5], 3), vec![1.0, 1.0, 1.0]);
    }
}
