//! Cutting real files with ffmpeg. They need ffmpeg on PATH; without it
//! they say so and pass, so that a machine without ffmpeg can still run the
//! other tests. CI installs ffmpeg.

use super::*;
use rodio::Source;
use std::process::Command;

/// Second `k` of the test files: a tone of 400 + 200·k Hz for 0.8 s, then
/// silence. The tones tell which seconds a cut kept; the onsets tell where
/// exactly it starts.
const TONES: &str = "0.5*sin(2*PI*(400+200*floor(t))*t)*lt(mod(t\\,1)\\,0.8)";
const RATE: f64 = 44100.0;

fn ffmpeg() -> Option<PathBuf> {
    let found = crate::native::tools::ffmpeg(Path::new("/nonexistent"));
    if found.is_none() {
        eprintln!("ffmpeg is not on PATH; skipping the cutting test");
    }
    found
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ytcut-cut-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// Ten seconds of tones in the format of `ext`.
fn source(ffmpeg: &Path, dir: &Path, ext: &str) -> PathBuf {
    let path = dir.join(format!("Tones.{ext}"));
    let codec: &[&str] = match ext {
        "m4a" => &["-c:a", "aac", "-b:a", "160k"],
        "mp3" => &["-c:a", "libmp3lame", "-b:a", "192k"],
        "ogg" => &["-c:a", "libvorbis", "-q:a", "5"],
        _ => &[],
    };
    let ok = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("aevalsrc={TONES}:s=44100:d=10"))
        .args(["-ac", "2"])
        .args(codec)
        .arg(&path)
        .status()
        .unwrap()
        .success();
    assert!(ok, "could not make {}", path.display());
    path
}

/// Mono samples at 44.1 kHz, decoded by ytcut's own player.
fn decode_ytcut(path: &Path) -> Vec<f32> {
    let dec = crate::native::audio::decoder(path).unwrap();
    let ch = dec.channels().get() as usize;
    assert_eq!(dec.sample_rate().get(), 44100);
    let all: Vec<f32> = dec.collect();
    all.chunks(ch)
        .map(|c| c.iter().sum::<f32>() / ch as f32)
        .collect()
}

/// Mono samples at 44.1 kHz, decoded by ffmpeg, as most players would.
fn decode_ffmpeg(ffmpeg: &Path, path: &Path) -> Vec<f32> {
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-ac", "1", "-ar", "44100", "-f", "f32le", "-"])
        .output()
        .unwrap();
    out.stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

/// Times where a tone starts, to the millisecond.
fn onsets(x: &[f32]) -> Vec<f64> {
    let bin = (RATE / 1000.0) as usize;
    let loud: Vec<bool> = x
        .chunks(bin)
        .map(|c| c.iter().fold(0f32, |m, s| m.max(s.abs())) > 0.15)
        .collect();
    (1..loud.len())
        .filter(|&i| loud[i] && !loud[i - 1])
        .map(|i| (i * bin) as f64 / RATE)
        .collect()
}

/// The tone's frequency between `a` and `b` seconds, from zero crossings.
fn frequency(x: &[f32], a: f64, b: f64) -> f64 {
    let s = &x[(a * RATE) as usize..((b * RATE) as usize).min(x.len())];
    let crossings = s
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    crossings as f64 / 2.0 / (b - a)
}

/// Where the cut really starts and how long it is, compared with what was
/// asked; and the tones it holds.
struct Measured {
    start_error: f64,
    length_error: f64,
    tones: Vec<u32>,
}

fn measure(x: &[f32], start: f64, end: f64) -> Measured {
    let found = onsets(x);
    // Each whole second after the start begins with a tone.
    let wanted: Vec<f64> = ((start.ceil() as u32)..(end.ceil() as u32))
        .map(|k| k as f64 - start)
        .collect();
    let shifts: Vec<f64> = wanted
        .iter()
        .filter_map(|w| {
            found
                .iter()
                .map(|f| f - w)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        })
        .collect();
    let shift = shifts.iter().sum::<f64>() / shifts.len().max(1) as f64;
    let tones = wanted
        .iter()
        .filter(|w| **w + 0.55 < x.len() as f64 / RATE)
        .map(|w| {
            let f = frequency(x, w + shift + 0.05, w + shift + 0.55);
            ((f - 400.0) / 200.0).round() as u32
        })
        .collect();
    Measured {
        // A tone that comes later than wanted means the cut started early.
        start_error: -shift,
        length_error: x.len() as f64 / RATE - (end - start),
        tones,
    }
}

#[test]
fn cuts_keep_the_right_seconds_in_every_format() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let d = dir("formats");
    let (start, end) = (2.37, 6.62);
    let mut report = Vec::new();
    for ext in ["m4a", "mp3", "flac", "ogg"] {
        let src = source(&ffmpeg, &d, ext);
        let before = fs::read(&src).unwrap();
        let (out, title) = cut(&ffmpeg, &src, start, end, None, false).unwrap();
        assert_eq!(out, d.join(format!("Tones (0.02-0.07).{ext}")));
        assert_eq!(title, "Tones (0.02-0.07)");
        assert_eq!(
            fs::read(&src).unwrap(),
            before,
            "{ext}: the original changed"
        );

        for (who, x) in [
            ("ffmpeg", decode_ffmpeg(&ffmpeg, &out)),
            ("ytcut", decode_ytcut(&out)),
        ] {
            let m = measure(&x, start, end);
            report.push(format!(
                "{ext:>4} decoded by {who:<6}: starts {:+5.1} ms, length {:+5.1} ms, tones {:?}",
                m.start_error * 1000.0,
                m.length_error * 1000.0,
                m.tones
            ));
            assert_eq!(
                m.tones,
                vec![3, 4, 5, 6],
                "{ext} by {who}: wrong seconds kept"
            );
            assert!(
                m.start_error.abs() < 0.05,
                "{ext} by {who}: starts {:.1} ms off",
                m.start_error * 1000.0
            );
            assert!(
                m.length_error.abs() < 0.06,
                "{ext} by {who}: length {:.1} ms off",
                m.length_error * 1000.0
            );
        }
    }
    eprintln!("Cut 2.370 to 6.620 s:\n{}", report.join("\n"));
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn tags_and_cover_are_kept_and_nothing_is_overwritten() {
    let Some(ffmpeg) = ffmpeg() else { return };
    let d = dir("tags");
    let src = source(&ffmpeg, &d, "m4a");
    let src = {
        let named = d.join("Marrow & Pine - Low Tide Radio.m4a");
        fs::rename(&src, &named).unwrap();
        named
    };
    library::write_tags(
        &src,
        "Low Tide Radio",
        "Marrow & Pine",
        "https://youtu.be/q8Zr2mVx0aE",
    )
    .unwrap();
    let cover = include_bytes!("../../../tests/fixtures/cover.jpg").to_vec();
    library::write_cover(&src, cover.clone()).unwrap();

    let (out, title) = cut(&ffmpeg, &src, 1.0, 5.5, None, false).unwrap();
    assert_eq!(title, "Low Tide Radio (0.01-0.06)");
    assert_eq!(
        out.file_name().unwrap(),
        "Marrow & Pine - Low Tide Radio (0.01-0.06).m4a"
    );
    let tags = library::read_tags(&out);
    assert_eq!(tags.title.as_deref(), Some("Low Tide Radio (0.01-0.06)"));
    assert_eq!(tags.artist.as_deref(), Some("Marrow & Pine"));
    assert_eq!(tags.video_id.as_deref(), Some("q8Zr2mVx0aE"));
    assert!(
        (tags.duration.unwrap() - 4.5).abs() < 0.1,
        "{:?}",
        tags.duration
    );
    let file = lofty::read_from_path(&out).unwrap();
    use lofty::prelude::*;
    let pics = file.primary_tag().unwrap().pictures();
    assert_eq!(pics.len(), 1);
    assert_eq!(pics[0].data(), &cover[..]);

    // The same cut again gets a new name; the first stays as it is.
    let first = fs::read(&out).unwrap();
    let (again, _) = cut(&ffmpeg, &src, 1.0, 5.5, None, false).unwrap();
    assert_eq!(
        again.file_name().unwrap(),
        "Marrow & Pine - Low Tide Radio (0.01-0.06) 2.m4a"
    );
    assert_eq!(fs::read(&out).unwrap(), first);
    // A name of one's own, and no hidden work files left behind.
    let (named, title) = cut(&ffmpeg, &src, 0.0, 2.0, Some("Intro"), false).unwrap();
    assert_eq!(
        (named.file_name().unwrap().to_str(), title.as_str()),
        (Some("Intro.m4a"), "Intro")
    );
    let hidden = fs::read_dir(&d)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
        .count();
    assert_eq!(hidden, 0);
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn too_short_or_unknown_files_are_refused() {
    let d = dir("refused");
    let src = d.join("a.m4a");
    fs::write(&src, b"x").unwrap();
    let ff = Path::new("ffmpeg");
    assert!(matches!(
        cut(ff, &src, 1.0, 1.5, None, false),
        Err(Error::Failed(_))
    ));
    let odd = d.join("a.xyz");
    fs::write(&odd, b"x").unwrap();
    assert_eq!(
        cut(ff, &odd, 0.0, 5.0, None, false),
        Err(Error::NeedsConversion)
    );
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn names_say_which_part_was_kept() {
    assert_eq!(
        default_name(Path::new("/m/Low Tide Radio.m4a"), 27.0, 162.4),
        "Low Tide Radio (0.27-2.42)"
    );
    assert_eq!(range_label(3725.0, 3790.0), "1.02.05-1.03.10");
    // The name and the length on screen round the same way.
    assert_eq!(range_label(3.6, 7.4), "0.04-0.07");
    assert_eq!(crate::app::kept(3.6, 7.4), "0:03");
    assert_eq!(range_label(3.4, 7.6), "0.03-0.08");
    assert_eq!(crate::app::kept(3.4, 7.6), "0:05");
}
