//! The drawer: search, add, rename, delete and settings rise from the bottom.

use ratatui::buffer::Buffer;
use ratatui::style::Modifier;

use super::theme::*;
use super::{band, hints, put, right, st, M};
use crate::app::{
    AddForm, App, CutView, Keep, Marker, Overlay, SettingsRow, Stage, ADD_END, ADD_START,
    SETTINGS_ROWS,
};
use crate::field::TextField;
use crate::text::{self, fit, fit_end, width};

pub(super) fn draw(app: &App, buf: &mut Buffer, y: u16, h: u16) {
    let w = app.width;
    match &app.overlay {
        Overlay::Search => {
            let x = put(buf, M, y + 1, "Search", st(MUTED, SHEET)) + 2;
            let total = format!("{} of {}", app.visible.len(), app.songs.len());
            let room = w.saturating_sub(x + M + width(&total) as u16 + 3);
            field(buf, x, y + 1, &app.search, room, SHEET, false);
            right(buf, w - M, y + 1, &total, st(MUTED, SHEET));
        }
        Overlay::Rename { field: f, .. } => {
            let x = put(buf, M, y + 1, "Rename", st(MUTED, SHEET)) + 2;
            field(buf, x, y + 1, f, w.saturating_sub(x + M + 1), SHEET, false);
            hints(buf, y + 3, SHEET, &[("Enter", "save"), ("Esc", "close")]);
        }
        Overlay::Delete { id } => {
            let title = app
                .song(*id)
                .map(|s| s.title.as_str())
                .unwrap_or("this song");
            let msg = format!("Delete {title} from {}?", app.settings.library_label);
            let bold = st(TAIL, SHEET).add_modifier(Modifier::BOLD);
            put(buf, M, y + 1, &fit(&msg, (w - 2 * M) as usize), bold);
            hints(buf, y + 3, SHEET, &[("y", "delete"), ("n", "keep")]);
        }
        Overlay::QuitWhileDownloading => {
            let n = app.jobs.len();
            let msg = if n == 1 {
                "A download is still running. Quit and stop it?".to_string()
            } else {
                format!("{n} downloads are still running. Quit and stop them?")
            };
            let bold = st(TEXT, SHEET).add_modifier(Modifier::BOLD);
            put(buf, M, y + 1, &fit(&msg, (w - 2 * M) as usize), bold);
            hints(
                buf,
                y + 3,
                SHEET,
                &[("y", "quit"), ("n", "keep downloading")],
            );
        }
        Overlay::StopDownload { id } => {
            let title = app
                .jobs
                .iter()
                .find(|j| j.id == *id)
                .map(|j| j.title.as_str())
                .unwrap_or("this song");
            let msg = format!("Stop downloading {title}?");
            let bold = st(TEXT, SHEET).add_modifier(Modifier::BOLD);
            put(buf, M, y + 1, &fit(&msg, (w - 2 * M) as usize), bold);
            let mut keys = vec![("y", "stop"), ("n", "keep")];
            if app.jobs.len() > 1 {
                keys.push(("Tab", "next download"));
            }
            hints(buf, y + 3, SHEET, &keys);
        }
        Overlay::Settings(form) => settings(app, buf, y, h, form.row, form.editing.as_ref()),
        Overlay::Add(form) if form.waiting.is_some() => helpers(app, buf, y, h, form),
        Overlay::Add(form) => add(app, buf, y, h, form),
        Overlay::Cut(view) => cut(app, buf, y, h, view),
        Overlay::None | Overlay::Keys { .. } => {}
    }
}

/// A text field: its text and the cursor cell. When `active`, the field has
/// the SELECT background so that it stands out among others.
fn field(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    f: &TextField,
    room: u16,
    bg: ratatui::style::Color,
    active: bool,
) -> u16 {
    let room = room.max(2) as usize;
    let before = &f.text[..f.cursor];
    // Keep the cursor in view: show the end of long text.
    let (shown, start) = if width(before) + 1 > room {
        fit_end(&f.text, room - 1)
    } else {
        (fit(&f.text, room - 1), 0)
    };
    let cursor_x = x + width(&f.text[start..f.cursor.max(start)]) as u16;
    if active {
        band(buf, x, y, (width(&shown) as u16 + 1).max(5), SELECT);
    }
    let fg_bg = if active { SELECT } else { bg };
    let end = put(
        buf,
        x,
        y,
        &shown,
        st(TEXT, fg_bg).add_modifier(Modifier::BOLD),
    );
    if cursor_x < buf.area.width {
        buf[(cursor_x, y)].set_bg(ACCENT).set_fg(BG);
    }
    end.max(cursor_x + 1)
}

fn settings(app: &App, buf: &mut Buffer, y: u16, h: u16, row: usize, editing: Option<&TextField>) {
    let w = app.width;
    let big = h >= 16;
    put(
        buf,
        M,
        y + 1,
        "Settings",
        st(TEXT, SHEET).add_modifier(Modifier::BOLD),
    );
    let vx = M + 21;
    for (i, r) in SETTINGS_ROWS.iter().enumerate() {
        let ry = y + 3 + if big { 3 * i as u16 } else { i as u16 };
        let selected = i == row;
        let bg = if selected { SELECT } else { SHEET };
        if selected {
            band(buf, 1, ry, w - 2, SELECT);
        }
        let (label, value, note) = match r {
            SettingsRow::Folder => (
                "Music folder",
                app.settings.library_label.clone(),
                "Songs are read from here and saved here.",
            ),
            SettingsRow::SignIn => (
                "YouTube sign-in",
                app.settings.sign_in.clone().unwrap_or_else(|| "Off".into()),
                "Only for videos that ask for it. Uses a browser you choose.",
            ),
            SettingsRow::Volume => (
                "Volume",
                format!("{}%", app.volume),
                "Also - and + while playing.",
            ),
        };
        let mut ls = st(TEXT, bg);
        if selected {
            ls = ls.add_modifier(Modifier::BOLD);
        }
        put(buf, M, ry, label, ls);
        match editing.filter(|_| selected) {
            Some(f) => {
                field(buf, vx, ry, f, w.saturating_sub(vx + M), SELECT, false);
            }
            None => {
                put(
                    buf,
                    vx,
                    ry,
                    &fit(&value, w.saturating_sub(vx + M) as usize),
                    st(TEXT, bg),
                );
            }
        }
        if big {
            put(
                buf,
                vx,
                ry + 1,
                &fit(note, w.saturating_sub(vx + M) as usize),
                st(MUTED, SHEET),
            );
        }
    }
    let hy = y + h - 2;
    if editing.is_some() {
        hints(buf, hy, SHEET, &[("Enter", "save"), ("Esc", "cancel")]);
    } else if let Some(n) = &app.notice {
        // Settings cover the bottom line, so what a change says shows here.
        let fg = if n.error { TAIL } else { TEXT };
        put(
            buf,
            M,
            hy,
            &fit(&n.text, (w - 2 * M) as usize),
            st(fg, SHEET),
        );
    } else {
        hints(
            buf,
            hy,
            SHEET,
            &[("↑ ↓", "move"), ("Enter", "change"), ("Esc", "close")],
        );
    }
}

/// The helper programs being fetched before the first download, as in
/// the helpers screen in tests/design/helpers.ans.
fn helpers(app: &App, buf: &mut Buffer, y: u16, h: u16, form: &AddForm) {
    let w = app.width;
    let room = (w - 2 * M) as usize;
    let bold = st(TEXT, SHEET).add_modifier(Modifier::BOLD);
    put(buf, M, y + 1, "Add from YouTube", bold);
    let title = form.fields[crate::app::ADD_TITLE].text.trim();
    let artist = form.fields[crate::app::ADD_ARTIST].text.trim();
    let title = if title.is_empty() {
        form.fields[crate::app::ADD_LINK].text.trim()
    } else {
        title
    };
    // A small drawer leaves out the song to keep room for the helpers.
    let big = h >= 16;
    if big {
        let x = put(buf, M, y + 3, &fit(title, room), st(TEXT, SHEET));
        if !artist.is_empty() && x + 3 < w - M {
            let left = (w - M - x - 3) as usize;
            put(buf, x + 3, y + 3, &fit(artist, left), st(MUTED, SHEET));
        }
    }
    let intro_y = if big { y + 5 } else { y + 3 };
    let list = &app.helpers;
    let intro = match list.len() {
        0 => "Getting the helper programs ready.".to_string(),
        1 => "The first download needs a helper program. This happens once.".to_string(),
        2 => "The first download needs two helper programs. This happens once.".to_string(),
        3 => "The first download needs three helper programs. This happens once.".to_string(),
        n => format!("The first download needs {n} helper programs. This happens once."),
    };
    put(buf, M, intro_y, &fit(&intro, room), st(TEXT, SHEET));
    let bar_x = M + 11;
    let bar_end = w.saturating_sub(M + 19).max(bar_x + 4);
    for (i, helper) in list.iter().enumerate() {
        let hy = intro_y + 2 + i as u16;
        if hy + 2 >= y + h {
            break;
        }
        put(buf, M, hy, &fit(&helper.name, 10), st(MUTED, SHEET));
        let status = if helper.finished {
            "done".to_string()
        } else {
            match helper.total {
                Some(t) => format!("{} of {}", megabytes(helper.done), megabytes_unit(t)),
                None if helper.done > 0 => megabytes_unit(helper.done),
                None => "waiting".to_string(),
            }
        };
        let part = if helper.finished {
            1.0
        } else {
            helper
                .total
                .filter(|t| *t > 0)
                .map_or(0.0, |t| helper.done as f64 / t as f64)
                .clamp(0.0, 1.0)
        };
        let n = bar_end - bar_x;
        let filled = (part * n as f64).ceil() as u16;
        for c in 0..n {
            let (ch, fg) = if c < filled {
                ('━', TEXT)
            } else {
                ('─', DIM)
            };
            buf[(bar_x + c, hy)].set_char(ch).set_style(st(fg, SHEET));
        }
        right(buf, w - M, hy, &status, st(MUTED, SHEET));
    }
    let ny = intro_y + 3 + list.len().max(1) as u16;
    if ny + 2 < y + h {
        put(
            buf,
            M,
            ny,
            &fit("Your song downloads as soon as they are ready.", room),
            st(MUTED, SHEET),
        );
    }
    hints(buf, y + h - 2, SHEET, &[("Esc", "close, keep downloading")]);
}

/// Whole megabytes, as in "31 of 78 MB".
fn megabytes(bytes: u64) -> String {
    format!("{}", (bytes as f64 / 1e6).round() as u64)
}

fn megabytes_unit(bytes: u64) -> String {
    format!("{} MB", megabytes(bytes))
}

fn add(app: &App, buf: &mut Buffer, y: u16, h: u16, form: &AddForm) {
    let w = app.width;
    let r = w - M;
    let bold = st(TEXT, SHEET).add_modifier(Modifier::BOLD);
    put(buf, M, y + 1, "Add from YouTube", bold);
    let len = form.info.as_ref().and_then(|i| i.duration);
    let status = match (&form.info, form.fields[0].text.trim().is_empty()) {
        (Some(i), _) => i
            .duration
            .map(|d| format!("Found, {} long", text::time(d)))
            .unwrap_or_else(|| "Found".into()),
        (None, true) => String::new(),
        (None, false) if !app.helpers.is_empty() => "Getting the helper programs first".into(),
        (None, false) if crate::app::looks_like_link(&form.fields[0].text) => {
            "Looking up the link".into()
        }
        (None, false) => String::new(),
    };
    // Something to tell about the link outranks how long it is.
    let note = if app.already_added(form).is_some() {
        Some("Already in your library. Enter plays it.".to_string())
    } else {
        form.info.as_ref().and_then(|i| i.note.clone())
    };
    match note {
        Some(n) if w >= 72 => right(buf, r, y + 1, &fit(&n, (w - 24) as usize), st(TEXT, SHEET)),
        Some(n) => {
            put(
                buf,
                M,
                y + 2,
                &fit(&n, (w - 2 * M) as usize),
                st(TEXT, SHEET),
            );
        }
        None if w >= 72 => right(buf, r, y + 1, &status, st(MUTED, SHEET)),
        None => {}
    }
    let fx = M + 9;
    for (i, label) in ["Link", "Title", "Artist"].iter().enumerate() {
        let fy = y + 3 + i as u16;
        put(buf, M, fy, label, st(MUTED, SHEET));
        let f = &form.fields[i];
        if form.focus == i {
            field(buf, fx, fy, f, r.saturating_sub(fx + 1), SHEET, true);
        } else {
            put(
                buf,
                fx,
                fy,
                &fit(&f.text, r.saturating_sub(fx + 1) as usize),
                st(TEXT, SHEET),
            );
        }
    }
    let ky = y + 7;
    put(buf, M, ky, "Keep", st(MUTED, SHEET));
    let time_field = |buf: &mut Buffer, x: u16, i: usize, fg, placeholder: &str| -> u16 {
        let f = &form.fields[i];
        if form.focus == i {
            let end = field(buf, x, ky, f, 12, SHEET, true);
            // Keep the start green and the end red while typing.
            for c in x..end.saturating_sub(1) {
                if buf[(c, ky)].symbol() != " " {
                    buf[(c, ky)].set_fg(fg);
                }
            }
            end
        } else if f.text.trim().is_empty() {
            put(buf, x, ky, placeholder, st(MUTED, SHEET))
        } else {
            put(
                buf,
                x,
                ky,
                &fit(&f.text, 12),
                st(fg, SHEET).add_modifier(Modifier::BOLD),
            )
        }
    };
    let x = time_field(buf, fx, ADD_START, HEAD, "start");
    let x = put(buf, (x + 1).max(fx + 5), ky, "to", st(MUTED, SHEET)) + 1;
    time_field(buf, x, ADD_END, TAIL, "end");
    let keep = form.keep();
    let note = match (&form.error, &keep, len) {
        (Some(e), _, _) => Some((e.clone(), TAIL)),
        (None, Keep::Invalid(e), _) => Some((e.clone(), TAIL)),
        (None, Keep::Part { start, end }, Some(len)) => Some((
            format!(
                "{} of {}",
                text::time(end.unwrap_or(len) - start),
                text::time(len)
            ),
            TEXT,
        )),
        (
            None,
            Keep::Part {
                start,
                end: Some(end),
            },
            None,
        ) => Some((format!("keeps {}", crate::app::kept(*start, *end)), TEXT)),
        (None, Keep::Whole, Some(len)) => Some((format!("all {}", text::time(len)), TEXT)),
        _ => None,
    };
    if let Some((note, fg)) = note {
        let room = r.saturating_sub(x + 10) as usize;
        right(buf, r, ky, &fit(&note, room.max(10)), st(fg, SHEET));
    }
    if let (Some(len), true) = (len, h >= 16) {
        let n = w - 2 * M;
        let (a, b) = match keep {
            Keep::Part { start, end } => (start, end.unwrap_or(len)),
            _ => (0.0, len),
        };
        let col = |t: f64| ((t / len) * (n - 1) as f64).round() as u16;
        let (ca, cb) = (col(a), col(b));
        let cut = matches!(keep, Keep::Part { .. });
        for i in 0..n {
            let inside = if cut { i > ca && i < cb } else { true };
            let (c, fg) = if inside {
                ('█', MUTED)
            } else {
                ('─', WAVE)
            };
            buf[(M + i, y + 9)].set_char(c).set_style(st(fg, SHEET));
        }
        if cut {
            buf[(M + ca, y + 9)]
                .set_char('╱')
                .set_style(st(HEAD, SHEET));
            buf[(M + cb, y + 9)]
                .set_char('╱')
                .set_style(st(TAIL, SHEET));
        }
        put(buf, M, y + 10, "0:00", st(MUTED, SHEET));
        right(buf, r, y + 10, &text::time(len), st(MUTED, SHEET));
    }
    hints(
        buf,
        y + h - 2,
        SHEET,
        &[
            ("Enter", "download"),
            ("Tab", "next field"),
            ("Esc", "close"),
        ],
    );
}

/// The cut view, as in tests/design/cut.ans and tests/design/small_cut.ans.
fn cut(app: &App, buf: &mut Buffer, y: u16, h: u16, view: &CutView) {
    let w = app.width;
    let big = h >= 16;
    let n = w - 2 * M;
    let bold = st(TEXT, SHEET).add_modifier(Modifier::BOLD);
    // Cut  Title   Artist                keeps 2:15 of 3:32
    put(buf, M, y + 1, "Cut", bold);
    let keeps = crate::app::kept(view.start, view.end);
    let keeps = if big {
        format!("keeps {keeps} of {}", text::time(view.len))
    } else {
        format!("keeps {keeps}")
    };
    let keeps = if view.zoom {
        format!("zoomed in, {keeps}")
    } else {
        keeps
    };
    let room = w.saturating_sub(M + 5 + M + width(&keeps) as u16 + 3) as usize;
    let x = put(buf, M + 5, y + 1, &fit(&view.title, room), st(TEXT, SHEET));
    if big && !view.artist.is_empty() {
        let left = (M + 5 + room as u16).saturating_sub(x + 3) as usize;
        if left > 3 {
            put(
                buf,
                x + 3,
                y + 1,
                &fit(&view.artist, left),
                st(MUTED, SHEET),
            );
        }
    }
    right(buf, w - M, y + 1, &keeps, st(TEXT, SHEET));

    // The waveform, the markers and their times.
    let rows: u16 = if big { 5 } else { 3 };
    let top = if big { y + 3 } else { y + 2 };
    let (a, b) = view.window(n);
    let peaks = app
        .peaks
        .as_ref()
        .filter(|(p, _)| *p == view.path)
        .map(|(_, p)| super::wave::part(p, view.len, a, b, n as usize));
    let at = |t: f64| ((t - a) / (b - a) * n as f64).round();
    let col = |t: f64| at(t).clamp(0.0, (n - 1) as f64) as i32;
    let (cs, ce) = (at(view.start), at(view.end));
    let pc = at(view.position);
    for i in 0..n {
        let c = i as f64;
        let fg = if c < cs || c >= ce {
            DIM
        } else if c < pc {
            ACCENT
        } else {
            TEXT
        };
        for r in 0..rows {
            let ch = match &peaks {
                Some(p) => super::wave::block(p[i as usize], r, rows),
                None => (r == rows - 1).then_some('▁'),
            };
            if let Some(ch) = ch {
                buf[(M + i, top + r)].set_char(ch).set_style(st(fg, SHEET));
            }
        }
    }
    let mid = (rows / 2) as i32;
    // A marker leans across the waveform with a gap on both sides.
    let marker_x = |c: i32, r: u16| M as i32 + c + (mid - r as i32);
    let markers = [(view.start, HEAD), (view.end, TAIL)];
    let shown: Vec<(i32, ratatui::style::Color, f64)> = markers
        .iter()
        .filter(|(t, _)| *t >= a - 1e-9 && *t <= b + 1e-9)
        .map(|&(t, fg)| (col(t), fg, t))
        .collect();
    for &(c, _, _) in &shown {
        for r in 0..rows {
            let x = marker_x(c, r);
            for gap in [x - 1, x + 1] {
                if gap >= 0 && (gap as u16) < w {
                    buf[(gap as u16, top + r)]
                        .set_char(' ')
                        .set_style(st(TEXT, SHEET));
                }
            }
        }
    }
    for &(c, fg, _) in &shown {
        for r in 0..rows {
            let x = marker_x(c, r);
            if x >= 0 && (x as u16) < w {
                buf[(x as u16, top + r)]
                    .set_char('╱')
                    .set_style(st(fg, SHEET));
            }
        }
    }
    let label_y = top + rows;
    let mut next_free = 0u16;
    for &(c, fg, t) in &shown {
        let label = text::tenths(t);
        let lw = width(&label) as u16;
        let mut x = (M as i32 + c - 3).max(M as i32) as u16;
        x = x.max(next_free).min(w.saturating_sub(M + lw));
        let mut style = st(fg, SHEET).add_modifier(Modifier::BOLD);
        let active = matches!(
            (view.active, fg == HEAD),
            (Marker::Start, true) | (Marker::End, false)
        );
        if active && view.zoom {
            style = style.add_modifier(Modifier::UNDERLINED);
        }
        next_free = put(buf, x, label_y, &label, style) + 2;
    }

    // What to do next, or where saving stands.
    let message = match view.stage {
        Stage::NeedsFfmpeg => Some((
            "Cutting needs ffmpeg, a helper program of about 65 MB.".to_string(),
            TEXT,
        )),
        Stage::NeedsConversion => Some((
            "This file can only be cut by converting it, which loses a little quality.".to_string(),
            TEXT,
        )),
        Stage::Saving => Some((saving(app, view), MUTED)),
        Stage::Marking => view.error.clone().map(|e| (e, TAIL)),
    };
    let keys: Vec<(&str, &str)> = match view.stage {
        Stage::NeedsFfmpeg => vec![("Enter", "get ffmpeg and save"), ("Esc", "back")],
        Stage::NeedsConversion => vec![("Enter", "convert and save"), ("Esc", "back")],
        Stage::Saving => vec![("Esc", "close, keep saving")],
        Stage::Marking if big => vec![
            ("space", "listen"),
            ("Enter", "save as new song"),
            ("Esc", "close"),
        ],
        Stage::Marking => vec![("i o", "mark"), ("space", "listen"), ("Enter", "save")],
    };
    let room = (w - 2 * M) as usize;
    if big {
        match message {
            Some((m, fg)) => {
                put(buf, M, y + h - 4, &fit(&m, room), st(fg, SHEET));
            }
            None => {
                let zoom = if view.zoom { "zoom out" } else { "zoom" };
                hints(
                    buf,
                    y + h - 4,
                    SHEET,
                    &[
                        ("i", "start here"),
                        ("o", "end here"),
                        ("← →", "nudge"),
                        ("z", zoom),
                    ],
                );
            }
        }
    } else if let Some((m, fg)) = message {
        put(buf, M, y + h - 3, &fit(&m, room), st(fg, SHEET));
    }
    hints(buf, y + h - 2, SHEET, &keys);
}

/// "Saving Low Tide Radio (0.27-2.42)", or how far ffmpeg has come.
fn saving(app: &App, view: &CutView) -> String {
    match app.helpers.iter().find(|h| h.name == "ffmpeg") {
        Some(h) if !h.finished => match h.total {
            Some(t) => format!(
                "Getting ffmpeg, {} of {}",
                megabytes(h.done),
                megabytes_unit(t)
            ),
            None => "Getting ffmpeg".to_string(),
        },
        _ => format!("Saving {} ({})", view.title, view.label()),
    }
}
