//! `ytcut doctor`: what ytcut uses and where it came from, and what is wrong
//! with how to fix it. It prints no cookies, tokens or song lists.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::app::Settings;
use crate::native::tools::{self, Found, System};
use crate::native::{audio, control, library, store, update};

/// What the doctor found, apart from the printing.
pub struct Facts {
    pub found: [Found; 3],
    /// Whether ytcut can download each helper on this system.
    pub downloadable: [bool; 3],
    pub system: System,
    pub sound: Result<String, String>,
    pub songs: Result<usize, String>,
    pub player: Option<String>,
}

pub fn run(settings: &Settings) -> ExitCode {
    let dir = store::data_dir().join("tools");
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let facts = Facts {
        found: tools::find_in(&dir, std::env::var_os("PATH").as_deref()),
        downloadable: tools::NAMES.map(|n| tools::asset(n, os, arch).is_some()),
        system: tools::system(),
        sound: audio::device_name(),
        songs: library::list(&settings.library_dir)
            .map(|l| l.len())
            .map_err(|e| e.to_string()),
        player: control::call(&control::Address::for_user(), "status")
            .ok()
            .flatten()
            .map(|v| control::status_line(&v)),
    };
    let (text, problems) = report(settings, &facts);
    print!("{text}");
    if problems == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The version or state of a helper, and where it is.
fn helper_line(name: &str, f: &Found, can_download: bool) -> (String, String) {
    let at = |p: &Path| store::label(p);
    match f {
        Found::Path(p) => (
            tools::version(p, name).unwrap_or_default(),
            format!("{} (on PATH)", at(p)),
        ),
        Found::Own(p) => (
            tools::version(p, name).unwrap_or_default(),
            format!("{} (downloaded by ytcut)", at(p)),
        ),
        Found::Broken(p) => ("broken".into(), format!("{} (does not start)", at(p))),
        Found::Missing if can_download => ("missing".into(), "downloaded when first needed".into()),
        Found::Missing => ("missing".into(), "not installed".into()),
    }
}

/// The program people run. Nix installs ytcut as a wrapper script that runs
/// `.ytcut-wrapped` beside it; the wrapper is what to name.
fn unwrapped(exe: PathBuf) -> PathBuf {
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    match name
        .strip_prefix('.')
        .and_then(|n| n.strip_suffix("-wrapped"))
    {
        Some(real) if !real.is_empty() => exe.with_file_name(real),
        _ => exe,
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default()
}

/// The report and the number of problems in it.
pub fn report(settings: &Settings, f: &Facts) -> (String, usize) {
    let mut out = String::new();
    let mut problems: Vec<String> = Vec::new();
    let install = update::this_install();
    let exe = std::env::current_exe()
        .map(|p| store::label(&unwrapped(p)))
        .unwrap_or_default();
    let _ = writeln!(out, "ytcut {} at {exe}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "  to update: {}", update::how_to_update(install));
    if !store::check_updates() {
        let _ = writeln!(out, "  the daily check for a new version is off");
    }

    let _ = writeln!(out, "\nHelper programs");
    let lines: Vec<(String, String)> = tools::NAMES
        .iter()
        .zip(&f.found)
        .zip(&f.downloadable)
        .map(|((name, found), &can)| helper_line(name, found, can))
        .collect();
    let width = lines.iter().map(|(v, _)| v.len()).max().unwrap_or(0) + 2;
    for (name, (v, at)) in tools::NAMES.iter().zip(&lines) {
        let _ = writeln!(out, "  {name:<7}{v:<width$}{at}");
    }
    for ((name, found), &can) in tools::NAMES.iter().zip(&f.found).zip(&f.downloadable) {
        let hint = tools::install_hint(name, f.system);
        match found {
            // On NixOS a downloaded program cannot start; elsewhere a new copy may.
            Found::Broken(p) if can && f.system != System::NixOs => problems.push(format!(
                "{name} at {} does not start. Delete it so that ytcut downloads it again, or {}.",
                store::label(p),
                lower_first(&hint)
            )),
            Found::Broken(p) => problems.push(format!(
                "{name} at {} does not start on this system. {hint}.",
                store::label(p)
            )),
            Found::Missing if !can => problems.push(format!(
                "{name} is missing and ytcut cannot download it for this system. {hint}."
            )),
            _ => {}
        }
    }

    let _ = writeln!(out, "\nSound");
    match &f.sound {
        Ok(name) => {
            let _ = writeln!(out, "  output: {name}");
        }
        Err(e) => {
            let _ = writeln!(out, "  output: none");
            problems.push(format!(
                "Sound: {e}. Connect speakers or headphones, or check the system's sound settings."
            ));
        }
    }

    let _ = writeln!(out, "\nFolders");
    let music = match &f.songs {
        Ok(n) => format!("{} ({n} songs)", settings.library_label),
        Err(_) => format!("{} (cannot be read)", settings.library_label),
    };
    if let Err(e) = &f.songs {
        problems.push(format!(
            "The music folder {} cannot be read: {e}. Choose another with , in ytcut.",
            settings.library_label
        ));
    }
    for (what, path) in [
        (
            "settings",
            store::label(&store::config_dir().join("config.toml")),
        ),
        ("state", store::label(&store::state_dir())),
        ("cache", store::label(&store::cache_dir())),
        ("helpers", store::label(&store::data_dir().join("tools"))),
    ] {
        let _ = writeln!(out, "  {what:<9}{path}");
    }
    let _ = writeln!(out, "  {:<9}{music}", "music");
    let _ = writeln!(
        out,
        "  {:<9}{}",
        "sign-in",
        settings
            .sign_in
            .as_deref()
            .map(|b| format!("{b} (its YouTube sign-in may be used)"))
            .unwrap_or_else(|| "none".into())
    );

    let _ = writeln!(out, "\nBackground player");
    let _ = writeln!(out, "  {}", f.player.as_deref().unwrap_or("not running"));

    if problems.is_empty() {
        let _ = writeln!(out, "\nNothing is wrong.");
    } else {
        let _ = writeln!(out, "\nWhat is wrong");
        for p in &problems {
            let _ = writeln!(out, "  - {p}");
        }
    }
    (out, problems.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn names_the_nix_wrapper_not_the_file_behind_it() {
        let bin = Path::new("/nix/store/abc-ytcut-0.5.1/bin");
        assert_eq!(unwrapped(bin.join(".ytcut-wrapped")), bin.join("ytcut"));
        assert_eq!(unwrapped(bin.join("ytcut")), bin.join("ytcut"));
        assert_eq!(unwrapped(bin.join(".-wrapped")), bin.join(".-wrapped"));
    }

    #[test]
    fn problems_come_with_what_to_do() {
        let settings = Settings {
            library_dir: PathBuf::from("/m"),
            library_label: "/m".into(),
            sign_in: None,
        };
        let facts = Facts {
            found: [
                Found::Broken(PathBuf::from("/t/yt-dlp")),
                Found::Missing,
                Found::Missing,
            ],
            downloadable: [true, false, true],
            system: System::NixOs,
            sound: Err("no sound output was found".into()),
            songs: Ok(3),
            player: None,
        };
        let (text, n) = report(&settings, &facts);
        assert_eq!(n, 3, "{text}");
        assert!(text.contains("nix profile install nixpkgs#yt-dlp"));
        assert!(text.contains("ffmpeg is missing and ytcut cannot download it"));
        assert!(text.contains("deno   missing  downloaded when first needed"));
        assert!(text.contains("/m (3 songs)"));
        assert!(!text.to_lowercase().contains("cookie"));
    }
}
