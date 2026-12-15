//! Every format the library lists must decode and seek.

#![cfg(feature = "native")]

use std::path::Path;
use std::time::Duration;

use rodio::Source;
use ytcut::native::{audio, library::AUDIO_EXTENSIONS};

fn check(ext: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/tone.{ext}"));
    let mut dec = audio::decoder(&path).unwrap_or_else(|e| panic!("{ext}: {e}"));
    let rate = dec.sample_rate().get() as f64 * dec.channels().get() as f64;
    if let Some(d) = dec.total_duration() {
        assert!((d.as_secs_f64() - 1.0).abs() < 0.15, "{ext}: length {d:?}");
    }
    let first: Vec<f32> = dec.by_ref().take(2000).collect();
    assert!(first.iter().any(|s| s.abs() > 0.1), "{ext}: silent");
    dec.try_seek(Duration::from_millis(500))
        .unwrap_or_else(|e| panic!("{ext}: seek: {e}"));
    let rest = dec.count() as f64 / rate;
    assert!(
        (0.3..0.75).contains(&rest),
        "{ext}: {rest} s after seeking to 0.5 s"
    );
}

#[test]
fn every_listed_format_decodes_and_seeks() {
    for ext in AUDIO_EXTENSIONS {
        check(ext);
    }
}
