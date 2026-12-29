//! The ten colours, each with one job. The website shows these values, as in
//! site/style.css; a terminal shows its own colours in their place.

use ratatui::buffer::Cell;
use ratatui::style::{Color, Modifier};

pub const BG: Color = Color::Rgb(35, 26, 23);
pub const SHEET: Color = Color::Rgb(47, 36, 31);
pub const SELECT: Color = Color::Rgb(64, 49, 42);
pub const TEXT: Color = Color::Rgb(239, 230, 218);
pub const MUTED: Color = Color::Rgb(171, 154, 139);
pub const WAVE: Color = Color::Rgb(125, 104, 91);
pub const DIM: Color = Color::Rgb(87, 69, 59);
pub const ACCENT: Color = Color::Rgb(143, 184, 222);
pub const HEAD: Color = Color::Rgb(147, 196, 125);
pub const TAIL: Color = Color::Rgb(240, 138, 117);

/// Draw a cell in the terminal's own colours, so that it is readable on any
/// theme, light or dark. Backgrounds become the terminal's own or reverse
/// video, and only shapes are faint: no palette colour is readable everywhere
/// as a background, and neither grey nor faint text is on every theme.
pub fn to_terminal(cell: &mut Cell) {
    let (fg, modifier) = match (cell.fg, cell.bg) {
        // The text cursor.
        (_, ACCENT) => (Color::Blue, Modifier::REVERSED),
        // The playing song's marker stands out of the band.
        (ACCENT, SELECT) if cell.symbol() == "▍" => (Color::Blue, Modifier::empty()),
        // One even band, whatever the colours of the text on it.
        (_, SELECT) => (Color::Reset, Modifier::REVERSED),
        (ACCENT, _) => (Color::Blue, Modifier::empty()),
        (HEAD, _) => (Color::Green, Modifier::empty()),
        (TAIL, _) => (Color::Red, Modifier::empty()),
        (WAVE | DIM, _) => (Color::Reset, Modifier::DIM),
        _ => (Color::Reset, Modifier::empty()),
    };
    cell.fg = fg;
    cell.bg = Color::Reset;
    cell.modifier.insert(modifier);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color) -> f64 {
        let Color::Rgb(r, g, b) = c else {
            unreachable!()
        };
        let ch = |v: u8| {
            let v = v as f64 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn text_colours_are_readable_on_every_background() {
        for fg in [TEXT, MUTED, ACCENT, HEAD, TAIL] {
            for bg in [BG, SHEET, SELECT] {
                let c = contrast(fg, bg);
                assert!(c >= 4.5, "{fg:?} on {bg:?} has contrast {c:.2}");
            }
        }
    }

    #[test]
    fn terminals_use_their_own_colours() {
        let shown = |fg, bg| {
            let mut c = Cell::default();
            c.set_fg(fg).set_bg(bg);
            to_terminal(&mut c);
            (c.fg, c.bg, c.modifier)
        };
        let none = Modifier::empty();
        for bg in [BG, SHEET] {
            for text in [TEXT, MUTED] {
                assert_eq!(shown(text, bg), (Color::Reset, Color::Reset, none));
            }
            assert_eq!(shown(ACCENT, bg), (Color::Blue, Color::Reset, none));
            for shape in [WAVE, DIM] {
                let faint = (Color::Reset, Color::Reset, Modifier::DIM);
                assert_eq!(shown(shape, bg), faint);
            }
        }
        // The selected row is one even band, and the cursor shows on it.
        for fg in [TEXT, MUTED, ACCENT] {
            let band = (Color::Reset, Color::Reset, Modifier::REVERSED);
            assert_eq!(shown(fg, SELECT), band);
        }
        let mut marker = Cell::new("▍");
        marker.set_fg(ACCENT).set_bg(SELECT);
        to_terminal(&mut marker);
        assert_eq!((marker.fg, marker.modifier), (Color::Blue, none));
        let cursor = (Color::Blue, Color::Reset, Modifier::REVERSED);
        assert_eq!(shown(BG, ACCENT), cursor);
        // NO_COLOR has already taken the colours away.
        let plain = (Color::Reset, Color::Reset, none);
        assert_eq!(shown(Color::Reset, Color::Reset), plain);
    }
}
