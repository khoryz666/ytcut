//! Fills in the placeholders of the built site/index.html: the version and
//! the install commands from Cargo.toml, the key list from the program's key
//! table, and the picture shown before the demo loads, drawn by the real
//! interface. Trunk runs it after each build, on the page in its staging
//! folder; it can also be given the path of a page.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ytcut::keys::{help, Group};
use ytcut_demo::Core;

/// The size of the picture before the demo loads, as a native snapshot.
const PICTURE: (u16, u16) = (100, 30);

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest = fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
    let version = package_version(&manifest).expect("a version in Cargo.toml");
    let out = match std::env::args_os().nth(1) {
        Some(path) => path.into(),
        None => {
            Path::new(&std::env::var_os("TRUNK_STAGING_DIR").expect("a page or TRUNK_STAGING_DIR"))
                .join("index.html")
        }
    };
    let template = fs::read_to_string(&out).expect("the built index.html");
    let page = template
        .replace("{{version}}", &version)
        .replace("{{keys}}", &keys())
        .replace("{{picture}}", &picture());
    assert!(
        !page.contains("{{"),
        "a placeholder in site/index.html was not filled"
    );
    fs::write(&out, page).expect("write index.html");
}

/// `version = "…"` in the `[package]` table.
fn package_version(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(v) = line.strip_prefix("version") {
                let v = v.trim_start().strip_prefix('=')?.trim();
                return Some(v.trim_matches('"').to_string());
            }
        }
    }
    None
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The key list, in the order of the program's own key page.
fn keys() -> String {
    let mut out = String::new();
    for g in [Group::Play, Group::Songs, Group::LookAround, Group::Leave] {
        let _ = write!(out, "<div><h3>{}</h3><dl>", escape(g.title()));
        for (keys, text) in help(g) {
            let keys: Vec<String> = keys
                .split_whitespace()
                .map(|k| format!("<kbd>{}</kbd>", escape(k)))
                .collect();
            let _ = write!(out, "<dt>{}</dt><dd>{}</dd>", keys.join(" "), escape(text));
        }
        out.push_str("</dl></div>");
    }
    out
}

fn css(c: Color) -> Option<String> {
    match c {
        Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => None,
    }
}

/// The demo's first screen as coloured text.
fn picture() -> String {
    let (w, h) = PICTURE;
    let mut core = Core::new(w, h, 7, 0.0);
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    core.draw(&mut buf);
    let mut out = String::new();
    for y in 0..h {
        let mut run = String::new();
        let mut style = String::new();
        let mut x = 0;
        while x < w {
            let cell = &buf[(x, y)];
            let (mut fg, mut bg) = (cell.fg, cell.bg);
            if cell.modifier.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let mut s = String::new();
            if let Some(c) = css(fg) {
                let _ = write!(s, "color:{c};");
            }
            if let Some(c) = css(bg) {
                let _ = write!(s, "background:{c};");
            }
            if cell.modifier.contains(Modifier::BOLD) {
                s.push_str("font-weight:700;");
            }
            if s != style {
                flush(&mut out, &style, &run);
                run.clear();
                style = s;
            }
            let sym = cell.symbol();
            run.push_str(sym);
            x += ytcut_demo::symbol_width(sym).max(1) as u16;
        }
        // Spaces at the end of a row look the same as nothing.
        if style.is_empty() || !style.contains("background") {
            let trimmed = run.trim_end().len();
            run.truncate(trimmed);
        }
        flush(&mut out, &style, &run);
        if y + 1 < h {
            out.push('\n');
        }
    }
    out
}

fn flush(out: &mut String, style: &str, run: &str) {
    if run.is_empty() {
        return;
    }
    if style.is_empty() {
        out.push_str(&escape(run));
    } else {
        let _ = write!(out, "<span style=\"{style}\">{}</span>", escape(run));
    }
}
