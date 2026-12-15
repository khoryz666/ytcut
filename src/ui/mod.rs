//! Drawing. `render` reads the state and changes nothing.

mod drawer;
#[cfg(test)]
mod tests;
pub mod theme;
pub mod wave;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;

use crate::app::{App, JobState, Overlay};
use crate::keys::{self, Group};
use crate::queue::Repeat;
use crate::text::{self, fit, width};
use theme::*;

/// Left and right margin, in cells.
pub const MARGIN: u16 = 3;
/// From this width, the next songs appear beside the list.
pub const SIDE_MIN_WIDTH: u16 = 110;
/// Below this width the list has no artist column.
pub const ARTIST_MIN_WIDTH: u16 = 72;
const M: u16 = MARGIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListArea {
    pub y: u16,
    pub rows: u16,
    /// The list's share of the window width.
    pub width: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerArea {
    pub y: u16,
    pub wave_y: u16,
    pub wave_rows: u16,
    pub time_y: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Too small to use: one line asks for a larger window.
    pub tiny: bool,
    pub header: bool,
    pub list: Option<ListArea>,
    /// Where the next songs start, when they are shown beside the list.
    pub side: Option<u16>,
    pub jobs_y: u16,
    pub jobs: u16,
    pub player: Option<PlayerArea>,
    /// First row and height of the drawer.
    pub drawer: Option<(u16, u16)>,
    pub hints_y: Option<u16>,
}

/// Height of the drawer for an overlay, in a window `h` rows tall.
fn drawer_height(overlay: &Overlay, h: u16) -> u16 {
    let big = h >= 24;
    match overlay {
        Overlay::None | Overlay::Keys { .. } => 0,
        Overlay::Search => 3,
        Overlay::Rename { .. }
        | Overlay::Delete { .. }
        | Overlay::QuitWhileDownloading
        | Overlay::StopDownload { .. } => 5,
        Overlay::Add(_) => {
            if big {
                16
            } else {
                12
            }
        }
        Overlay::Cut(_) => {
            if big {
                16
            } else {
                9
            }
        }
        Overlay::Settings(_) => {
            if big {
                16
            } else {
                9
            }
        }
    }
    .min(h)
}

/// Where everything goes. `update` uses it too, for paging and the mouse.
pub fn layout(app: &App) -> Layout {
    let (w, h) = (app.width, app.height);
    let mut l = Layout {
        tiny: w < 40 || h < 10,
        header: h >= 13,
        list: None,
        side: None,
        jobs_y: 0,
        jobs: 0,
        player: None,
        drawer: None,
        hints_y: None,
    };
    if l.tiny || matches!(app.overlay, Overlay::Keys { .. }) {
        return l;
    }
    let dh = drawer_height(&app.overlay, h);
    let covers_player = dh >= 9;
    if dh > 0 {
        l.drawer = Some((h - dh, dh));
    } else if h >= 16 {
        l.hints_y = Some(h - 2);
    }
    let bottom = if dh > 0 {
        dh + 1
    } else if l.hints_y.is_some() {
        3
    } else {
        1
    };
    let list_y = if l.header { 3 } else { 1 };
    let mut list_end = h.saturating_sub(bottom);
    if !covers_player && app.current().is_some() || !covers_player && app.no_device.is_some() {
        let wave_rows = if h >= 24 { 3 } else { 1 };
        let y = h.saturating_sub(bottom + wave_rows + 2);
        l.player = Some(PlayerArea {
            y,
            wave_y: y + 1,
            wave_rows,
            time_y: y + 1 + wave_rows,
        });
        list_end = y.saturating_sub(if h >= 24 { 2 } else { 1 });
    }
    if !covers_player && !app.jobs.is_empty() {
        let jobs = (app.jobs.len() as u16).min(3);
        let base = l.player.map_or(h.saturating_sub(bottom), |p| p.y);
        l.jobs = jobs;
        l.jobs_y = base.saturating_sub(1 + jobs);
        list_end = list_end.min(l.jobs_y.saturating_sub(1));
    }
    let side = app.show_next && w >= SIDE_MIN_WIDTH;
    let list_w = if side { w * 69 / 100 } else { w };
    if side {
        l.side = Some(list_w + 3);
    }
    if list_end > list_y {
        l.list = Some(ListArea {
            y: list_y,
            rows: list_end - list_y,
            width: list_w,
        });
    }
    l
}

// ---------- painting helpers ----------

pub(crate) fn st(fg: Color, bg: Color) -> Style {
    Style::new().fg(fg).bg(bg)
}

/// Write `s` at (x, y), cut at the right margin. Returns the x after it.
pub(crate) fn put(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) -> u16 {
    let area = buf.area;
    if y >= area.height || x >= area.width {
        return x;
    }
    let max = (area.width - x) as usize;
    let (end, _) = buf.set_stringn(x, y, s, max, style);
    end
}

/// Write `s` so that it ends at `right`.
pub(crate) fn right(buf: &mut Buffer, right: u16, y: u16, s: &str, style: Style) {
    let w = width(s) as u16;
    put(buf, right.saturating_sub(w), y, s, style);
}

pub(crate) fn band(buf: &mut Buffer, x: u16, y: u16, w: u16, bg: Color) {
    let area = buf.area;
    if y >= area.height {
        return;
    }
    for i in x..(x + w).min(area.width) {
        buf[(i, y)].set_bg(bg);
    }
}

/// Key hints: the key in bold, what it does in muted text.
pub(crate) fn hints(buf: &mut Buffer, y: u16, bg: Color, list: &[(&str, &str)]) {
    let limit = buf.area.width.saturating_sub(M);
    let mut x = M;
    for (k, t) in list {
        let w = (width(k) + 1 + width(t)) as u16;
        if x + w > limit {
            break;
        }
        x = put(buf, x, y, k, st(TEXT, bg).add_modifier(Modifier::BOLD)) + 1;
        x = put(buf, x, y, t, st(MUTED, bg)) + 4;
    }
}

/// The search match in `s`, as a range of bytes, ignoring case and accents.
fn find_match(s: &str, query: &str) -> Option<(usize, usize)> {
    let q = text::fold(query.trim());
    if q.is_empty() {
        return None;
    }
    let mut folded = String::new();
    let mut origin = Vec::new();
    for (i, c) in s.char_indices() {
        for f in text::fold(&c.to_string()).chars() {
            folded.push(f);
            origin.push((i, i + c.len_utf8()));
        }
    }
    let at = folded.find(&q)?;
    let first = folded[..at].chars().count();
    let n = q.chars().count();
    Some((origin[first].0, origin[first + n - 1].1))
}

/// Text with the search match underlined in TEXT.
fn put_match(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    s: &str,
    style: Style,
    query: &str,
    keep: bool,
) -> u16 {
    match find_match(s, query) {
        Some((a, b)) => {
            let x = put(buf, x, y, &s[..a], style);
            let hit = if keep { style } else { style.fg(TEXT) };
            let x = put(buf, x, y, &s[a..b], hit.add_modifier(Modifier::UNDERLINED));
            put(buf, x, y, &s[b..], style)
        }
        None => put(buf, x, y, s, style),
    }
}

// ---------- the screen ----------

pub fn render(app: &App, frame: &mut Frame) {
    let area = frame.area();
    draw(app, frame.buffer_mut(), area);
}

/// Draw into a buffer. The terminal and the tests both use this.
pub fn draw(app: &App, buf: &mut Buffer, area: Rect) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].reset();
            buf[(x, y)].set_style(st(TEXT, BG));
        }
    }
    let l = layout(app);
    if l.tiny {
        put(
            buf,
            0,
            0,
            &fit("Make the window larger to use ytcut.", app.width as usize),
            st(TEXT, BG),
        );
    } else if let Overlay::Keys { scroll } = app.overlay {
        keys_page(app, buf, scroll);
    } else {
        main_screen(app, buf, &l);
    }
    if app.no_color {
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                let cell = &mut buf[(x, y)];
                if cell.bg == SELECT || cell.bg == ACCENT {
                    cell.modifier.insert(Modifier::REVERSED);
                }
                cell.fg = Color::Reset;
                cell.bg = Color::Reset;
            }
        }
    }
}

fn count(n: usize) -> String {
    match n {
        0 => "no songs".into(),
        1 => "1 song".into(),
        n => format!("{n} songs"),
    }
}

fn main_screen(app: &App, buf: &mut Buffer, l: &Layout) {
    let w = app.width;
    let in_next = app.next_in_place();
    let list_w = l.list.map_or(w, |a| a.width);
    if l.header {
        let bold = st(TEXT, BG).add_modifier(Modifier::BOLD);
        if in_next {
            put(buf, M, 1, "Next", bold);
            if app.queue.shuffle {
                right(buf, w - M, 1, "shuffled", st(MUTED, BG));
            }
        } else {
            put(buf, M, 1, "ytcut", bold);
            if app.loaded {
                // A search kept with Enter still hides songs: say so.
                let kept =
                    !matches!(app.overlay, Overlay::Search) && !app.search.text.trim().is_empty();
                let label = if kept {
                    format!("{} of {}", app.visible.len(), count(app.songs.len()))
                } else {
                    count(app.songs.len())
                };
                right(buf, list_w - M, 1, &label, st(MUTED, BG));
            }
        }
    }
    let empty = app.loaded && app.songs.is_empty();
    if let Some(list) = l.list {
        if in_next {
            next_list(app, buf, list);
        } else if !app.loaded {
            put(
                buf,
                M,
                list.y,
                &format!("Reading {}.", app.settings.library_label),
                st(MUTED, BG),
            );
        } else if empty {
            empty_library(app, buf, list);
        } else if app.visible.is_empty() {
            let q = fit(app.search.text.trim(), (w as usize).saturating_sub(30));
            put(
                buf,
                M,
                list.y,
                &format!("No song matches “{q}”."),
                st(MUTED, BG),
            );
        } else {
            song_list(app, buf, list);
        }
        if let Some(x) = l.side {
            side_panel(app, buf, x, list);
        }
    }
    jobs(app, buf, l);
    if let Some(p) = l.player {
        player(app, buf, p);
    }
    if let Some((y, h)) = l.drawer {
        for r in y..y + h {
            band(buf, 0, r, w, SHEET);
        }
        drawer::draw(app, buf, y, h);
    }
    if let Some(y) = l.hints_y {
        bottom_line(app, buf, y, in_next, empty);
    }
}

fn bottom_line(app: &App, buf: &mut Buffer, y: u16, in_next: bool, empty: bool) {
    let w = app.width;
    if let Some(n) = &app.notice {
        let fg = if n.error { TAIL } else { TEXT };
        put(buf, M, y, &fit(&n.text, (w - 2 * M) as usize), st(fg, BG));
        return;
    }
    let play = if app.playing { "pause" } else { "play" };
    if empty {
        hints(buf, y, BG, &[("?", "all keys"), ("q", "quit")]);
    } else if in_next {
        hints(
            buf,
            y,
            BG,
            &[("Enter", "play"), ("d", "remove"), ("Tab", "library")],
        );
    } else if w < ARTIST_MIN_WIDTH {
        hints(
            buf,
            y,
            BG,
            &[
                ("space", play),
                ("x", "random"),
                ("/", "search"),
                ("?", "keys"),
            ],
        );
    } else if app.show_next {
        hints(
            buf,
            y,
            BG,
            &[
                ("space", play),
                ("x", "play random"),
                ("/", "search"),
                ("a", "add"),
                ("Tab", "hide next"),
                ("?", "all keys"),
            ],
        );
    } else {
        hints(
            buf,
            y,
            BG,
            &[
                ("space", play),
                ("x", "play random"),
                ("/", "search"),
                ("a", "add"),
                ("?", "all keys"),
            ],
        );
    }
}

/// One row of a song list.
#[allow(clippy::too_many_arguments)]
fn song_row(
    buf: &mut Buffer,
    y: u16,
    w: u16,
    title: &str,
    artist: &str,
    duration: Option<f64>,
    selected: bool,
    playing: bool,
    query: &str,
) {
    let bg = if selected { SELECT } else { BG };
    // Without colour, `draw` turns the SELECT band into reverse video.
    if selected {
        band(buf, 1, y, w.saturating_sub(2), SELECT);
    }
    let r = w - M;
    let with_artist = w >= ARTIST_MIN_WIDTH;
    let ac = w * 56 / 100;
    let len = duration.map(text::time).unwrap_or_default();
    let base = if playing {
        st(ACCENT, bg).add_modifier(Modifier::BOLD)
    } else {
        st(TEXT, bg)
    };
    if playing {
        put(buf, 1, y, "▍", st(ACCENT, bg));
    }
    let title_end = if with_artist {
        ac
    } else {
        r.saturating_sub(width(&len) as u16 + 1)
    };
    // Two cells between title and artist, one before the length.
    let tw = if with_artist {
        title_end.saturating_sub(M + 2)
    } else {
        title_end.saturating_sub(M + 1)
    } as usize;
    put_match(buf, M, y, &fit(title, tw), base, query, playing);
    if with_artist {
        let aw = r.saturating_sub(8 + ac) as usize;
        put_match(buf, ac, y, &fit(artist, aw), st(MUTED, bg), query, false);
    }
    right(
        buf,
        r,
        y,
        &len,
        st(if playing { ACCENT } else { MUTED }, bg),
    );
}

fn song_list(app: &App, buf: &mut Buffer, list: crate::ui::ListArea) {
    let current = app.queue.current();
    let query = if app.search.text.trim().is_empty() {
        ""
    } else {
        app.search.text.as_str()
    };
    for (i, &id) in app
        .visible
        .iter()
        .enumerate()
        .skip(app.top)
        .take(list.rows as usize)
    {
        let Some(s) = app.song(id) else { continue };
        let y = list.y + (i - app.top) as u16;
        // The settings drawer is not about the selected song.
        let selected =
            i == app.selected && !matches!(app.overlay, Overlay::Settings(_) | Overlay::Add(_));
        song_row(
            buf,
            y,
            list.width,
            &s.title,
            &s.artist,
            s.duration,
            selected,
            Some(id) == current,
            query,
        );
    }
}

fn next_list(app: &App, buf: &mut Buffer, list: ListArea) {
    let up = app.upcoming();
    if up.is_empty() {
        let text = if app.queue.repeat == Repeat::Off {
            "Nothing is waiting. Playback stops after this song."
        } else {
            "Nothing is waiting. The list starts over."
        };
        put(
            buf,
            M,
            list.y,
            &fit(text, (app.width - 2 * M) as usize),
            st(MUTED, BG),
        );
        return;
    }
    for (i, (_, s)) in up
        .iter()
        .enumerate()
        .skip(app.next_top)
        .take(list.rows as usize)
    {
        let y = list.y + (i - app.next_top) as u16;
        song_row(
            buf,
            y,
            list.width,
            &s.title,
            &s.artist,
            s.duration,
            i == app.next_selected,
            false,
            "",
        );
    }
}

fn side_panel(app: &App, buf: &mut Buffer, x: u16, list: ListArea) {
    let w = app.width;
    put(buf, x, 1, "Next", st(TEXT, BG).add_modifier(Modifier::BOLD));
    if app.queue.shuffle {
        right(buf, w - M, 1, "shuffled", st(MUTED, BG));
    }
    let up = app.upcoming();
    if up.is_empty() {
        put(buf, x, list.y, "Nothing is waiting.", st(MUTED, BG));
    }
    let tw = (w - M).saturating_sub(x + 7) as usize;
    for (i, (_, s)) in up.iter().take(list.rows as usize).enumerate() {
        let y = list.y + i as u16;
        put(
            buf,
            x,
            y,
            &fit(&s.title, tw),
            st(if i == 0 { TEXT } else { MUTED }, BG),
        );
        right(
            buf,
            w - M,
            y,
            &s.duration.map(text::time).unwrap_or_default(),
            st(MUTED, BG),
        );
    }
}

fn jobs(app: &App, buf: &mut Buffer, l: &Layout) {
    let w = app.width;
    let small = w < ARTIST_MIN_WIDTH;
    for (i, job) in app.jobs.iter().take(l.jobs as usize).enumerate() {
        let y = l.jobs_y + i as u16;
        let label = match job.state {
            JobState::Waiting => "Waiting",
            JobState::Running if small => "Getting",
            JobState::Running => "Downloading",
        };
        let x = put(buf, M, y, label, st(MUTED, BG)) + 2;
        let x = x.max(M + if small { 9 } else { 13 });
        put(buf, x, y, &fit(&job.title, 14), st(TEXT, BG));
        let bar_x = x + 14 + 3;
        let pct = format!("{}%", (job.progress * 100.0).round() as u32);
        // The percentage is right-aligned in four cells after one space.
        let end = (w - M).saturating_sub(4);
        if bar_x >= end {
            continue;
        }
        let n = end - bar_x;
        let done = if job.state == JobState::Waiting {
            0
        } else {
            (job.progress * n as f64).round() as u16
        };
        for k in 0..n {
            let (c, fg) = if k < done {
                ('━', TEXT)
            } else {
                ('─', DIM)
            };
            buf[(bar_x + k, y)].set_char(c).set_style(st(fg, BG));
        }
        if job.state == JobState::Running {
            right(buf, w - M, y, &pct, st(MUTED, BG));
        }
    }
}

fn player(app: &App, buf: &mut Buffer, p: PlayerArea) {
    let w = app.width;
    let n = w - 2 * M;
    let Some(song) = app.current() else {
        if let Some(reason) = &app.no_device {
            let msg = format!("{reason} You can still add songs.");
            put(buf, M, p.y, &fit(&msg, n as usize), st(MUTED, BG));
        }
        return;
    };
    let then = if w >= 80 {
        app.queue
            .then()
            // A song that is followed by itself needs no "then".
            .filter(|&id| Some(id) != app.queue.current())
            .and_then(|id| app.song(id))
            .map(|s| format!("then {}", fit(&s.title, 28)))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let tw = (n as usize).saturating_sub(width(&then) + 3);
    let x = put(
        buf,
        M,
        p.y,
        &fit(&song.title, tw),
        st(TEXT, BG).add_modifier(Modifier::BOLD),
    );
    if !song.artist.is_empty()
        && (x + 3 + width(&song.artist) as u16) < (w - M).saturating_sub(width(&then) as u16 + 2)
    {
        put(buf, x + 3, p.y, &song.artist, st(MUTED, BG));
    }
    right(buf, w - M, p.y, &then, st(MUTED, BG));

    let len = app.length();
    let played = len.map_or(0.0, |l| if l > 0.0 { app.position / l } else { 0.0 });
    let peaks = app
        .peaks
        .as_ref()
        .filter(|(path, _)| *path == song.path)
        .map(|(_, p)| p.as_slice());
    wave::progress(buf, M, p.wave_y, n, p.wave_rows, peaks, played, BG);

    let elapsed = text::time(app.position);
    let x = put(buf, M, p.time_y, &elapsed, st(ACCENT, BG));
    if app.no_device.is_some() {
        put(buf, x + 2, p.time_y, "no sound device", st(MUTED, BG));
    } else if !app.playing {
        put(buf, x + 2, p.time_y, "paused", st(MUTED, BG));
    }
    if let Some(len) = len {
        right(buf, w - M, p.time_y, &text::time(len), st(MUTED, BG));
    }
    let mut flags = Vec::new();
    // The next songs show "shuffled" in their own heading.
    if app.queue.shuffle && !app.show_next {
        flags.push("shuffled");
    }
    match app.queue.repeat {
        Repeat::One => flags.push("repeat one"),
        Repeat::Off => flags.push("repeat off"),
        Repeat::All => {}
    }
    if !flags.is_empty() && w >= 50 {
        let f = flags.join("   ");
        let x = (w - width(&f) as u16) / 2;
        put(buf, x, p.time_y, &f, st(MUTED, BG));
    }
}

/// The logo, as half blocks. See design/empty.txt.
const LOGO: [&str; 10] = [
    "█▄",
    "████▄▄",
    "███████▄",
    "██████▀ ▄██▄",
    "████▀ ▄███████▄▄",
    "██▀ ▄████████▀",
    "▀ ▄██████▀▀",
    "▄█████▀▀",
    "███▀",
    "▀",
];

fn empty_library(app: &App, buf: &mut Buffer, list: ListArea) {
    let room = list.rows;
    let mut y = list.y;
    if room >= 17 {
        y = list.y + 3;
        // The lower part, a slice cut off, is drawn in the accent colour.
        for (i, line) in LOGO.iter().enumerate() {
            let y = y + i as u16;
            match line.split_once(' ') {
                _ if i >= 7 => {
                    put(buf, M, y, line, st(ACCENT, BG));
                }
                Some((head, tail)) => {
                    let x = put(buf, M, y, head, st(TEXT, BG));
                    put(buf, x + 1, y, tail, st(ACCENT, BG));
                }
                None => {
                    put(buf, M, y, line, st(TEXT, BG));
                }
            }
        }
        y += LOGO.len() as u16 + 1;
    }
    let msg = format!("No songs in {} yet.", app.settings.library_label);
    put(
        buf,
        M,
        y,
        &fit(&msg, (app.width - 2 * M) as usize),
        st(TEXT, BG).add_modifier(Modifier::BOLD),
    );
    let bold = st(TEXT, BG).add_modifier(Modifier::BOLD);
    if room >= 4 {
        let x = put(buf, M, y + 2, "a", bold);
        put(buf, x + 1, y + 2, "add one from YouTube", st(MUTED, BG));
        let x = put(buf, M, y + 3, ",", bold);
        put(buf, x + 1, y + 3, "choose another folder", st(MUTED, BG));
    }
}

/// The key page, built from the same table that handles the keys.
/// A line of the keys page: key, what it does, and whether it is a title.
type KeyLine<'a> = (&'a str, &'a str, bool);

fn keys_page(app: &App, buf: &mut Buffer, scroll: u16) {
    let w = app.width;
    put(buf, M, 1, "Keys", st(TEXT, BG).add_modifier(Modifier::BOLD));
    let column = |groups: &[Group], tight: bool| {
        let mut lines: Vec<(&str, &str, bool)> = Vec::new();
        for g in groups {
            if !tight {
                lines.push((g.title(), "", true));
                lines.push(("", "", false));
            }
            for (k, d) in keys::help(*g) {
                // Stopping a download is listed only while there is one.
                if d == keys::STOP_DOWNLOAD_HELP && app.jobs.is_empty() {
                    continue;
                }
                lines.push((k, d, false));
            }
            lines.push(("", "", false));
            if !tight {
                lines.push(("", "", false));
            }
        }
        lines
    };
    let two = w >= ARTIST_MIN_WIDTH;
    let cols: Vec<(u16, Vec<KeyLine>)> = if two {
        vec![
            (M, column(&[Group::Play, Group::Leave], false)),
            (w / 2 + 3, column(&[Group::Songs, Group::LookAround], false)),
        ]
    } else {
        vec![(
            M,
            column(
                &[Group::Play, Group::Songs, Group::LookAround, Group::Leave],
                true,
            ),
        )]
    };
    let top = if two { 4 } else { 3 };
    let rows = app.height.saturating_sub(top + 1);
    let longest = cols.iter().map(|(_, l)| l.len()).max().unwrap_or(0) as u16;
    let scroll = scroll.min(longest.saturating_sub(rows));
    // When the keys do not fit, say how to see the rest.
    let close = if longest > rows {
        "j k scroll    Esc closes"
    } else {
        "Esc closes"
    };
    right(buf, w - M, 1, close, st(MUTED, BG));
    for (x, lines) in cols {
        for (i, (k, d, title)) in lines
            .iter()
            .enumerate()
            .skip(scroll as usize)
            .take(rows as usize)
        {
            let y = top + (i as u16 - scroll);
            if *title {
                put(buf, x, y, k, st(MUTED, BG));
            } else {
                put(buf, x, y, k, st(TEXT, BG).add_modifier(Modifier::BOLD));
                put(buf, x + 10, y, d, st(TEXT, BG));
            }
        }
    }
}
