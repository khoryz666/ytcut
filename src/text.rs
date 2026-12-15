//! Text measured in terminal cells, song names from file names, and times.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Width in terminal cells.
pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Cut `s` to at most `max` cells, ending with `…` when something was cut.
pub fn fit(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > max - 1 {
            break;
        }
        out.push(c);
        used += w;
    }
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

/// Cut from the left, keeping the end visible, as in a text field.
pub fn fit_end(s: &str, max: usize) -> (String, usize) {
    if width(s) <= max {
        return (s.to_string(), 0);
    }
    let mut start = 0;
    let mut w = width(s);
    for (i, c) in s.char_indices() {
        if w <= max {
            start = i;
            break;
        }
        w -= c.width().unwrap_or(0);
        start = i + c.len_utf8();
    }
    (s[start..].to_string(), start)
}

/// `m:ss`, or `h:mm:ss` from an hour up.
pub fn time(secs: f64) -> String {
    let t = secs.max(0.0) as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}

/// `m:ss.t`, for cut positions.
pub fn tenths(secs: f64) -> String {
    let d = (secs.max(0.0) * 10.0).round() as u64;
    let t = d / 10;
    format!("{}:{:02}.{}", t / 60, t % 60, d % 10)
}

/// Parse `90`, `1:30`, `1:02:03.5`. Empty text is `None`.
pub fn parse_time(text: &str) -> Result<Option<f64>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let bad = || format!("{text} is not a time. Use 90, 1:30 or 1:02:03.");
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return Err(bad());
    }
    let mut total = 0.0;
    for (i, part) in parts.iter().enumerate() {
        let last = i == parts.len() - 1;
        let ok = !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_digit() || (last && c == '.'))
            && part.matches('.').count() <= 1;
        if !ok {
            return Err(bad());
        }
        let v: f64 = part.parse().map_err(|_| bad())?;
        if i > 0 && v >= 60.0 {
            return Err(bad());
        }
        total = total * 60.0 + v;
    }
    Ok(Some(total))
}

/// Title and artist guessed from a file name, for songs without tags:
/// `Artist - Title [videoId] (Official Video).m4a`.
pub fn name_from_file(file_name: &str) -> (String, String) {
    let mut s = match file_name.rfind('.') {
        Some(i) if i > 0 && file_name.len() - i <= 5 => &file_name[..i],
        _ => file_name,
    }
    .trim()
    .to_string();
    loop {
        let before = s.clone();
        if s.ends_with(']') {
            if let Some(open) = s.rfind('[') {
                let inner = &s[open + 1..s.len() - 1];
                if inner.len() == 11
                    && inner
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    s.truncate(open);
                    s = s.trim_end().to_string();
                }
            }
        }
        for open in ['(', '['] {
            let close = if open == '(' { ')' } else { ']' };
            if s.ends_with(close) {
                if let Some(i) = s.rfind(open) {
                    let inner = s[i + 1..s.len() - 1].to_lowercase();
                    let noise = [
                        "official",
                        "music",
                        "lyric",
                        "lyrics",
                        "audio",
                        "video",
                        "visualizer",
                        "mv",
                        "hd",
                        "4k",
                    ];
                    if inner.split_whitespace().all(|w| noise.contains(&w)) && !inner.is_empty() {
                        s.truncate(i);
                        s = s.trim_end().to_string();
                    }
                }
            }
        }
        if s == before {
            break;
        }
    }
    if s.is_empty() {
        return (file_name.to_string(), String::new());
    }
    match s.split_once(" - ") {
        Some((artist, title)) if !artist.trim().is_empty() && !title.trim().is_empty() => {
            (title.trim().to_string(), artist.trim().to_string())
        }
        _ => (s, String::new()),
    }
}

/// Lower case without accents, for search.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let base = match c {
            'à'..='å' | 'À'..='Å' | 'ā' | 'Ā' | 'ă' | 'Ă' | 'ą' | 'Ą' => 'a',
            'ç' | 'Ç' | 'ć' | 'Ć' | 'č' | 'Č' => 'c',
            'ď' | 'Ď' | 'đ' | 'Đ' => 'd',
            'è'..='ë' | 'È'..='Ë' | 'ē' | 'Ē' | 'ę' | 'Ę' | 'ě' | 'Ě' => 'e',
            'ğ' | 'Ğ' => 'g',
            'ì'..='ï' | 'Ì'..='Ï' | 'ī' | 'Ī' | 'ı' | 'İ' => 'i',
            'ł' | 'Ł' => 'l',
            'ñ' | 'Ñ' | 'ń' | 'Ń' | 'ň' | 'Ň' => 'n',
            'ò'..='ö' | 'ø' | 'Ò'..='Ö' | 'Ø' | 'ō' | 'Ō' | 'ő' | 'Ő' => 'o',
            'ř' | 'Ř' => 'r',
            'ś' | 'Ś' | 'š' | 'Š' | 'ş' | 'Ş' => 's',
            'ť' | 'Ť' | 'ţ' | 'Ţ' => 't',
            'ù'..='ü' | 'Ù'..='Ü' | 'ū' | 'Ū' | 'ů' | 'Ů' | 'ű' | 'Ű' => 'u',
            'ý' | 'ÿ' | 'Ý' => 'y',
            'ź' | 'Ź' | 'ż' | 'Ż' | 'ž' | 'Ž' => 'z',
            'ß' => {
                out.push_str("ss");
                continue;
            }
            _ => {
                out.extend(c.to_lowercase());
                continue;
            }
        };
        out.push(base);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_counts_cells() {
        assert_eq!(fit("夜に駆ける", 6), "夜に…");
        assert_eq!(width(&fit("夜に駆ける", 6)), 5);
        assert_eq!(fit("short", 10), "short");
        assert_eq!(fit("The Long Way", 8), "The Lon…");
        assert_eq!(fit("ab cd", 4), "ab…");
    }

    #[test]
    fn times() {
        assert_eq!(time(84.9), "1:24");
        assert_eq!(time(3490.0), "58:10");
        assert_eq!(time(3723.0), "1:02:03");
        assert_eq!(tenths(162.44), "2:42.4");
        assert_eq!(parse_time("90"), Ok(Some(90.0)));
        assert_eq!(parse_time("1:30"), Ok(Some(90.0)));
        assert_eq!(parse_time("1:02:03.5"), Ok(Some(3723.5)));
        assert_eq!(parse_time(" "), Ok(None));
        assert!(parse_time("1:75").is_err());
        assert!(parse_time("abc").is_err());
        assert!(parse_time("1.5:00").is_err());
    }

    #[test]
    fn names_from_files() {
        let n = |f| name_from_file(f);
        assert_eq!(
            n("Blue Ticket [q8Zr2mVx0aE].m4a"),
            ("Blue Ticket".into(), "".into())
        );
        assert_eq!(
            n("Odd Harbour - Blue Ticket (Official Video).mp3"),
            ("Blue Ticket".into(), "Odd Harbour".into())
        );
        assert_eq!(
            n("Song (Official Music Video) [abcdefghijk].m4a"),
            ("Song".into(), "".into())
        );
        assert_eq!(n("Live (2019).flac"), ("Live (2019)".into(), "".into()));
        assert_eq!(n(".m4a"), (".m4a".into(), "".into()));
    }

    #[test]
    fn fold_ignores_case_and_accents() {
        assert_eq!(fold("Café Ñandú"), "cafe nandu");
        assert_eq!(fold("Straße"), "strasse");
    }
}
