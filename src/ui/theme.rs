//! The ten colours, each with one job. The website uses the same values in
//! site/style.css.

use ratatui::style::Color;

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

/// The nearest colour in the 256-colour palette, for terminals without
/// true colour.
pub fn to_256(c: Color) -> Color {
    let Color::Rgb(r, g, b) = c else {
        return c;
    };
    let level = |v: u8| -> (u8, u8) {
        const STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        let i = STEPS
            .iter()
            .enumerate()
            .min_by_key(|(_, &s)| (s as i32 - v as i32).abs())
            .map_or(0, |(i, _)| i);
        (i as u8, STEPS[i])
    };
    let (ri, rv) = level(r);
    let (gi, gv) = level(g);
    let (bi, bv) = level(b);
    let cube = 16 + 36 * ri + 6 * gi + bi;
    let dist = |x: u8, y: u8, z: u8| {
        let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
        d(x, r) + d(y, g) + d(z, b)
    };
    let avg = (r as u32 + g as u32 + b as u32) / 3;
    let gi = (((avg as i32 - 8).max(0) / 10).min(23)) as u8;
    let gray = 8 + 10 * gi;
    if dist(gray, gray, gray) < dist(rv, gv, bv) {
        Color::Indexed(232 + gi)
    } else {
        Color::Indexed(cube)
    }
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
    fn colours_map_to_256() {
        assert_eq!(to_256(Color::Rgb(0, 0, 0)), Color::Indexed(16));
        assert_eq!(to_256(Color::Rgb(255, 255, 255)), Color::Indexed(231));
        assert!(matches!(to_256(BG), Color::Indexed(232..=255)));
    }
}
