//! The screens in `tests/design/` drawn from real `App` states, compared cell by
//! cell with the `.ans` files, and snapshots of the main states at four
//! window sizes.

use super::*;
use crate::app::{update, Helper, Init, LinkInfo, Msg, SavedState, Settings, Tags};
use crate::keys::{Key, KeyPress};
use std::path::PathBuf;

const SONGS: &[(&str, &str, &str)] = &[
    ("Paper Lanterns", "Odd Harbour", "4:03"),
    ("Station After Rain", "Mira Lindqvist", "3:43"),
    ("Low Tide Radio", "Marrow & Pine", "3:32"),
    ("Every Window Lit", "Sable Court", "4:18"),
    ("Rain on a Tin Roof", "", "58:10"),
    ("Kopi and Static", "Night Bus 101", "2:57"),
    ("Glasshouse", "Ilse Maren", "5:26"),
    ("Last Ferry Out", "Southbound Radio", "4:09"),
    (
        "The Long Way to the Ferry Terminal, Live at the Old Customs House",
        "Odd Harbour",
        "7:44",
    ),
    ("Second Sleep", "Havel Duo", "3:08"),
    ("Copper Wire", "Sable Court", "3:51"),
    ("Slow Elevator", "Night Bus 101", "2:40"),
    ("North of Here", "Ilse Maren", "4:34"),
    ("Marble", "Tanuki Press", "3:19"),
    ("Saltwater", "Marrow & Pine", "4:47"),
    ("Letters Home", "Havel Duo", "6:02"),
    ("Half Past Orange", "Tanuki Press", "3:36"),
    ("Quiet Machines", "Odd Harbour", "5:11"),
];

/// The demo on the website starts with these twelve songs, in the order its
/// folder lists them ("Artist - Title" file names). demo/ checks that its
/// first screen is this snapshot.
const DEMO: [usize; 12] = [9, 6, 2, 1, 5, 11, 0, 8, 4, 10, 3, 7];

/// Songs the wide screen shows after the first 18.
const MORE: &[(&str, &str, &str)] = &[
    ("Harbour Lights", "Odd Harbour", "3:27"),
    ("Tin Moon", "Ilse Maren", "4:20"),
];

fn secs(s: &str) -> f64 {
    s.split(':')
        .fold(0.0, |acc, part| acc * 60.0 + part.parse::<f64>().unwrap())
}

fn path(title: &str) -> PathBuf {
    PathBuf::from(format!("/m/{title}.m4a"))
}

fn init(w: u16, h: u16) -> Init {
    Init {
        settings: Settings {
            library_dir: PathBuf::from("/m"),
            library_label: "~/Music".into(),
            sign_in: None,
        },
        state: SavedState::default(),
        handover: None,
        seed: 7,
        no_color: false,
        width: w,
        height: h,
    }
}

fn press(app: &mut App, k: Key) {
    update(app, Msg::Key(KeyPress::plain(k)));
}

fn typ(app: &mut App, s: &str) {
    for c in s.chars() {
        press(app, Key::Char(c));
    }
}

/// A library of `total` songs: the named ones first, the rest filler that
/// matches no search in these tests.
fn library(w: u16, h: u16, named: &[(&str, &str, &str)], total: usize) -> App {
    let mut app = App::new(init(w, h));
    let mut list: Vec<(String, String, f64)> = named
        .iter()
        .map(|(t, a, l)| (t.to_string(), a.to_string(), secs(l)))
        .collect();
    for i in list.len()..total {
        list.push((format!("Track {i:03}"), String::new(), 200.0));
    }
    update(
        &mut app,
        Msg::Library {
            dir: PathBuf::from("/m"),
            files: list.iter().map(|(t, _, _)| path(t)).collect(),
        },
    );
    update(
        &mut app,
        Msg::Tags(
            list.iter()
                .map(|(t, a, l)| Tags {
                    path: path(t),
                    title: Some(t.clone()),
                    artist: (!a.is_empty()).then(|| a.clone()),
                    duration: Some(*l),
                    video_id: None,
                })
                .collect(),
        ),
    );
    app
}

/// Playing "Low Tide Radio" at 1:24, as every design screen does.
fn playing(w: u16, h: u16, named: &[(&str, &str, &str)], total: usize) -> App {
    let mut app = library(w, h, named, total);
    typ(&mut app, "jj");
    press(&mut app, Key::Enter);
    let p = path("Low Tide Radio");
    update(
        &mut app,
        Msg::Started {
            path: p.clone(),
            duration: Some(212.0),
        },
    );
    update(&mut app, Msg::Position(84.0));
    let peaks = (0..1000)
        .map(|i| 0.3 + 0.6 * ((i as f32 * 0.37).sin() * 0.5 + 0.5))
        .collect();
    update(&mut app, Msg::Peaks { path: p, peaks });
    app
}

/// The cut view on "Low Tide Radio": start marked at 0:27.0, end at
/// 2:42.4, listening to the part at 1:08.
fn cutting(mut app: App) -> App {
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(27.0));
    press(&mut app, Key::Char('i'));
    update(&mut app, Msg::Position(162.4));
    press(&mut app, Key::Char('o'));
    press(&mut app, Key::Char(' '));
    update(&mut app, Msg::Position(68.0));
    app
}

fn screen(name: &str) -> App {
    match name {
        "library" => {
            let mut app = playing(100, 30, SONGS, 142);
            typ(&mut app, "jjj");
            app
        }
        "small" => {
            let mut app = playing(60, 16, SONGS, 142);
            typ(&mut app, "j");
            app
        }
        "search" => {
            let mut app = playing(100, 30, SONGS, 142);
            typ(&mut app, "/ma");
            app
        }
        "keys" => {
            let mut app = playing(100, 30, SONGS, 142);
            press(&mut app, Key::Char('?'));
            app
        }
        "settings" => {
            let mut app = playing(100, 30, SONGS, 142);
            press(&mut app, Key::Char(','));
            app
        }
        "rename" | "delete" => {
            let mut app = playing(100, 30, SONGS, 142);
            typ(&mut app, "jjj");
            press(
                &mut app,
                Key::Char(if name == "rename" { 'R' } else { 'd' }),
            );
            app
        }
        "failed" => {
            let mut app = playing(100, 30, SONGS, 142);
            typ(&mut app, "jjj");
            update(
                &mut app,
                Msg::JobFailed {
                    id: 1,
                    message: "That video is private. Press a to try another link.".into(),
                },
            );
            app
        }
        "add" | "helpers" => {
            let mut app = playing(100, 30, SONGS, 142);
            press(&mut app, Key::Char('a'));
            let link = if name == "add" {
                "https://youtu.be/q8Zr2mVx0aE"
            } else {
                "https://youtu.be/dQw4w9WgXcQ"
            };
            update(&mut app, Msg::Paste(link.into()));
            update(
                &mut app,
                Msg::LinkInfo(LinkInfo {
                    url: link.into(),
                    id: link[17..].into(),
                    title: "Blue Ticket".into(),
                    channel: "Odd Harbour".into(),
                    duration: Some(223.0),
                    ..Default::default()
                }),
            );
            if name == "add" {
                for _ in 0..3 {
                    press(&mut app, Key::Tab);
                }
                typ(&mut app, "0:32");
                press(&mut app, Key::Tab);
                typ(&mut app, "2:41");
            } else {
                press(&mut app, Key::Enter);
                update(
                    &mut app,
                    Msg::Helpers(vec![
                        Helper {
                            name: "yt-dlp".into(),
                            done: 35_000_000,
                            total: Some(35_000_000),
                            finished: true,
                        },
                        Helper {
                            name: "ffmpeg".into(),
                            done: 31_000_000,
                            total: Some(78_000_000),
                            finished: false,
                        },
                    ]),
                );
            }
            app
        }
        "cut" | "small_cut" => {
            let (w, h) = if name == "cut" { (100, 30) } else { (60, 16) };
            cutting(playing(w, h, SONGS, 142))
        }
        "empty" => {
            let mut app = App::new(init(100, 30));
            update(
                &mut app,
                Msg::Library {
                    dir: PathBuf::from("/m"),
                    files: Vec::new(),
                },
            );
            app
        }
        "next" | "small_next" => {
            let (w, h) = if name == "next" { (140, 34) } else { (60, 16) };
            let named: Vec<_> = SONGS.iter().chain(MORE).copied().collect();
            let mut app = playing(w, h, &named, 142);
            typ(&mut app, "jjj");
            let order = [
                "Low Tide Radio",
                "Every Window Lit",
                "Second Sleep",
                "North of Here",
                "Last Ferry Out",
                "Paper Lanterns",
                "Letters Home",
                "Copper Wire",
                "Kopi and Static",
                "Marble",
                "Station After Rain",
                "Quiet Machines",
                "Saltwater",
                "Slow Elevator",
                "Glasshouse",
                "Half Past Orange",
            ];
            let ids = order
                .iter()
                .map(|t| app.songs.iter().find(|s| s.title == *t).unwrap().id)
                .collect();
            app.queue.shuffle = true;
            app.queue.play_in_order(ids);
            if name == "next" {
                app.show_next = true;
                app.tools_ready = true;
                update(&mut app, Msg::Paste("https://youtu.be/dQw4w9WgXcQ".into()));
                update(
                    &mut app,
                    Msg::LinkInfo(LinkInfo {
                        url: "https://youtu.be/dQw4w9WgXcQ".into(),
                        title: "Blue Ticket".into(),
                        channel: "Odd Harbour".into(),
                        duration: Some(207.0),
                        ..Default::default()
                    }),
                );
                press(&mut app, Key::Enter);
                update(&mut app, Msg::JobStarted(1));
                update(
                    &mut app,
                    Msg::JobProgress {
                        id: 1,
                        progress: 0.62,
                    },
                );
            } else {
                press(&mut app, Key::Tab);
            }
            app
        }
        _ => panic!("no screen {name}"),
    }
}

fn draw_app(app: &App) -> Buffer {
    let area = Rect::new(0, 0, app.width, app.height);
    let mut buf = Buffer::empty(area);
    draw(app, &mut buf, area);
    buf
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Cell {
    ch: char,
    fg: Color,
    bg: Color,
    bold: bool,
}

/// Read a `.ans` file: 24-bit colour, bold and reset only.
fn parse_ans(text: &str) -> Vec<Vec<Cell>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut cells = Vec::new();
        let (mut fg, mut bg, mut bold) = (Color::Reset, Color::Reset, false);
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                chars.next(); // [
                let mut code = String::new();
                for c in chars.by_ref() {
                    if c == 'm' {
                        break;
                    }
                    code.push(c);
                }
                let p: Vec<u8> = code
                    .split(';')
                    .filter_map(|x| x.parse::<u8>().ok())
                    .collect();
                let mut i = 0;
                while i < p.len() {
                    match p[i] {
                        0 => {
                            (fg, bg, bold) = (Color::Reset, Color::Reset, false);
                            i += 1;
                        }
                        1 => {
                            bold = true;
                            i += 1;
                        }
                        38 | 48 if p.get(i + 1) == Some(&2) && i + 4 < p.len() => {
                            let c = Color::Rgb(p[i + 2], p[i + 3], p[i + 4]);
                            if p[i] == 38 {
                                fg = c;
                            } else {
                                bg = c;
                            }
                            i += 5;
                        }
                        _ => i += 1,
                    }
                }
                continue;
            }
            cells.push(Cell {
                ch: c,
                fg,
                bg,
                bold,
            });
        }
        rows.push(cells);
    }
    rows
}

fn cell(buf: &Buffer, x: u16, y: u16) -> Cell {
    let c = &buf[(x, y)];
    Cell {
        ch: c.symbol().chars().next().unwrap_or(' '),
        fg: c.fg,
        bg: c.bg,
        bold: c.modifier.contains(Modifier::BOLD),
    }
}

/// One row as text. The cell after a wide character belongs to it.
fn row_text(buf: &Buffer, y: u16) -> String {
    let mut out = String::new();
    let mut x = 0;
    while x < buf.area.width {
        let s = buf[(x, y)].symbol();
        out.push_str(s);
        x += (unicode_width::UnicodeWidthStr::width(s) as u16).max(1);
    }
    out
}

/// Every cell that differs from the design, ignoring the waveform rows:
/// their heights come from the audio.
fn differences(name: &str, ans: &str) -> Vec<String> {
    let app = screen(name);
    let buf = draw_app(&app);
    let want = parse_ans(ans);
    let l = layout(&app);
    let wave: Vec<u16> = l
        .player
        .map(|p| (p.y + 1..p.y + 1 + p.wave_rows).collect())
        .unwrap_or_default();
    // The cut view's waveform: markers must match, and the colour of every
    // cell that has a block in both.
    let cut_wave: Vec<u16> = match (&app.overlay, l.drawer) {
        (crate::app::Overlay::Cut(_), Some((y, h))) if h >= 16 => (y + 3..y + 8).collect(),
        (crate::app::Overlay::Cut(_), Some((y, _))) => (y + 2..y + 5).collect(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    assert_eq!(want.len(), app.height as usize, "{name}: rows");
    for (y, row) in want.iter().enumerate() {
        let y = y as u16;
        assert_eq!(row.len(), app.width as usize, "{name}: row {y} width");
        let mut bad = Vec::new();
        for (x, w) in row.iter().enumerate() {
            let got = cell(&buf, x as u16, y);
            // Waveform heights come from the audio; blank cells only need
            // the right background.
            let same = if cut_wave.contains(&y) && w.ch != '╱' && got.ch != '╱' {
                if w.ch != ' ' && got.ch != ' ' {
                    got.bg == w.bg && got.fg == w.fg
                } else {
                    got.bg == w.bg
                }
            } else if wave.contains(&y) || (w.ch == ' ' && got.ch == ' ') {
                got.bg == w.bg
            } else {
                got == *w
            };
            if !same {
                bad.push(format!("{x}: want {w:?} got {got:?}"));
            }
        }
        if !bad.is_empty() {
            out.push(format!(
                "row {y}: {} cells differ, first {}\n  want |{}|\n  got  |{}|",
                bad.len(),
                bad[0],
                row.iter().map(|c| c.ch).collect::<String>(),
                row_text(&buf, y)
            ));
        }
    }
    out
}

macro_rules! design {
    ($($test:ident: $name:literal,)*) => {$(
        #[test]
        fn $test() {
            let diff = differences(
                $name,
                include_str!(concat!("../../tests/design/", $name, ".ans")),
            );
            assert!(diff.is_empty(), "{} differs from tests/design/{}.ans:\n{}", $name, $name, diff.join("\n"));
        }
    )*};
}

design! {
    looks_like_design_library: "library",
    looks_like_design_small: "small",
    looks_like_design_search: "search",
    looks_like_design_keys: "keys",
    looks_like_design_settings: "settings",
    looks_like_design_rename: "rename",
    looks_like_design_delete: "delete",
    looks_like_design_failed: "failed",
    looks_like_design_empty: "empty",
    looks_like_design_next: "next",
    looks_like_design_small_next: "small_next",
    looks_like_design_add: "add",
    looks_like_design_helpers: "helpers",
    looks_like_design_cut: "cut",
    looks_like_design_small_cut: "small_cut",
}

// ---------- snapshots of the main states at four sizes ----------

const SIZES: [(u16, u16); 4] = [(60, 16), (80, 24), (100, 30), (200, 50)];

fn text_of(app: &App) -> String {
    let buf = draw_app(app);
    (0..buf.area.height)
        .map(|y| row_text(&buf, y).trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn state(name: &str, w: u16, h: u16) -> App {
    match name {
        "empty" => {
            let mut app = App::new(init(w, h));
            update(
                &mut app,
                Msg::Library {
                    dir: PathBuf::from("/m"),
                    files: Vec::new(),
                },
            );
            app
        }
        "five_songs" => library(w, h, &SONGS[..5], 5),
        "demo" => {
            let songs: Vec<_> = DEMO.iter().map(|&i| SONGS[i]).collect();
            library(w, h, &songs, songs.len())
        }
        "five_hundred_songs" => library(w, h, SONGS, 500),
        "playing" => playing(w, h, SONGS, 142),
        "paused" => {
            let mut app = playing(w, h, SONGS, 142);
            press(&mut app, Key::Char(' '));
            app
        }
        "downloading" => {
            let mut app = playing(w, h, SONGS, 142);
            app.tools_ready = true;
            update(&mut app, Msg::Paste("https://youtu.be/dQw4w9WgXcQ".into()));
            update(
                &mut app,
                Msg::LinkInfo(LinkInfo {
                    url: "https://youtu.be/dQw4w9WgXcQ".into(),
                    title: "Blue Ticket".into(),
                    channel: "Odd Harbour".into(),
                    duration: Some(207.0),
                    ..Default::default()
                }),
            );
            press(&mut app, Key::Enter);
            update(&mut app, Msg::JobStarted(1));
            update(
                &mut app,
                Msg::JobProgress {
                    id: 1,
                    progress: 0.4,
                },
            );
            app
        }
        "failed_download" => {
            let mut app = playing(w, h, SONGS, 142);
            update(
                &mut app,
                Msg::JobFailed {
                    id: 1,
                    message: "That video is private. Press a to try another link.".into(),
                },
            );
            app
        }
        "no_audio_device" => {
            let mut app = library(w, h, SONGS, 142);
            update(&mut app, Msg::NoDevice("No sound device was found.".into()));
            app
        }
        "long_titles" => {
            let long = [
                (
                    "An Extremely Long Song Title That Goes On and On Past Any Window Width, Extended Mix",
                    "A Band With an Unreasonably Long Name and Several Featured Artists",
                    "12:34",
                ),
                ("東京の夜明けと長い長いタイトルの歌、ライブ版", "長い名前のアーティスト", "4:05"),
                ("Short", "", "1:02:03"),
            ];
            let mut app = library(w, h, &long, 3);
            press(&mut app, Key::Enter);
            update(
                &mut app,
                Msg::Started {
                    path: path(long[0].0),
                    duration: Some(754.0),
                },
            );
            app
        }
        "search" => {
            let mut app = playing(w, h, SONGS, 142);
            typ(&mut app, "/ma");
            app
        }
        "cut" => cutting(playing(w, h, SONGS, 142)),
        "settings" | "keys" | "rename" | "delete" | "add" => {
            let mut app = playing(w, h, SONGS, 142);
            let key = match name {
                "settings" => ',',
                "keys" => '?',
                "rename" => 'R',
                "delete" => 'd',
                _ => 'a',
            };
            press(&mut app, Key::Char(key));
            app
        }
        _ => panic!("no state {name}"),
    }
}

macro_rules! snapshots {
    ($($name:ident,)*) => {$(
        #[test]
        fn $name() {
            for (w, h) in SIZES {
                let app = state(stringify!($name), w, h);
                insta::assert_snapshot!(format!("{}_{w}x{h}", stringify!($name)), text_of(&app));
            }
        }
    )*};
}

mod snapshot {
    use super::*;
    snapshots! {
        empty,
        five_songs,
        demo,
        five_hundred_songs,
        playing,
        paused,
        downloading,
        failed_download,
        no_audio_device,
        long_titles,
        search,
        settings,
        keys,
        rename,
        delete,
        add,
        cut,
    }
}

#[test]
fn a_kept_search_shows_how_many_songs_it_shows() {
    let mut app = playing(100, 30, SONGS, 142);
    typ(&mut app, "/ma");
    press(&mut app, Key::Enter);
    let top = text_of(&app).lines().nth(1).unwrap_or_default().to_string();
    let shown = app.visible.len();
    assert!(shown < 142);
    assert!(
        top.ends_with(&format!("{shown} of 142 songs")),
        "header: {top:?}"
    );
    press(&mut app, Key::Esc);
    assert!(text_of(&app)
        .lines()
        .nth(1)
        .unwrap_or_default()
        .ends_with("142 songs"));
}

#[test]
fn what_settings_say_shows_while_they_are_open() {
    let mut app = playing(100, 30, SONGS, 5);
    typ(&mut app, ",");
    press(&mut app, Key::Down);
    press(&mut app, Key::Down);
    press(&mut app, Key::Enter);
    update(&mut app, Msg::Key(KeyPress::ctrl('u')));
    typ(&mut app, "abc");
    press(&mut app, Key::Enter);
    assert!(
        text_of(&app).contains("Volume is a number from 0 to 100."),
        "{}",
        text_of(&app)
    );
}
