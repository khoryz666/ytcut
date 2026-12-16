//! Downloads against tests/fake-yt-dlp.sh: success, slow progress, each
//! known error, non-ASCII titles, two finishing together and cancelling.

use super::*;
use lofty::prelude::*;
use std::sync::atomic::AtomicUsize;

/// A music folder, a log folder and a yt-dlp that runs the fake script.
struct Setup {
    root: PathBuf,
    tools: Tools,
}

impl Setup {
    fn new(name: &str) -> Setup {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "ytcut-fake-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("music")).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-yt-dlp.sh");
        let wrapper = root.join("yt-dlp");
        // Write then rename: an open write handle inherited by a parallel
        // test's fork would make exec fail with "text file busy".
        let tmp = root.join("yt-dlp.tmp");
        fs::write(
            &tmp,
            format!(
                "#!/bin/sh\nFAKE_DIR='{}' exec sh '{}' \"$@\"\n",
                root.display(),
                script.display()
            ),
        )
        .unwrap();
        crate::native::tools::make_executable(&tmp).unwrap();
        fs::rename(&tmp, &wrapper).unwrap();
        let tools = Tools {
            yt_dlp: wrapper,
            ffmpeg: root.join("no-ffmpeg"),
            deno: root.join("no-deno"),
            own_yt_dlp: false,
        };
        Setup { root, tools }
    }

    fn music(&self) -> PathBuf {
        self.root.join("music")
    }

    fn run(&self, id: &str, title: &str, cancel: &Cancel) -> (Result<PathBuf, String>, Vec<f64>) {
        let req = DownloadRequest {
            id: 1,
            url: format!("https://youtu.be/{id}"),
            title: title.into(),
            artist: String::new(),
            start: None,
            end: None,
        };
        let mut seen = Vec::new();
        let r = download(
            &self.tools,
            &self.music(),
            &self.root.join("logs"),
            &req,
            None,
            cancel,
            |p| seen.push(p),
        );
        (r, seen)
    }

    /// Files left in the music folder, temporary folder included.
    fn left(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.music())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_download_is_saved_with_its_title_tags_and_cover() {
    let s = Setup::new("ok");
    let (r, seen) = s.run("okay0000000", "", &Cancel::default());
    let path = r.unwrap();
    assert_eq!(path.file_name().unwrap(), "Résumé — 東京.m4a");
    assert_eq!(seen.first(), Some(&0.0));
    assert_eq!(seen.last(), Some(&1.0));
    let tags = library::read_tags(&path);
    assert_eq!(tags.title.as_deref(), Some("Résumé — 東京"));
    assert_eq!(tags.video_id.as_deref(), Some("okay0000000"));
    let file = lofty::read_from_path(&path).unwrap();
    let tag = file.primary_tag().unwrap();
    assert_eq!(tag.pictures().len(), 1, "the thumbnail is the cover");
    assert_eq!(
        s.left(),
        vec!["Résumé — 東京.m4a"],
        "no temporary files stay"
    );
}

#[test]
fn progress_arrives_while_a_slow_download_runs() {
    let s = Setup::new("slow");
    let (r, seen) = s.run("slow0000000", "Slow", &Cancel::default());
    assert!(r.is_ok());
    assert_eq!(seen, vec![0.1, 0.3, 0.5, 0.7, 0.9, 1.0]);
}

#[test]
fn each_known_error_becomes_a_sentence() {
    let s = Setup::new("errors");
    let cases = [
        ("private0000", "That video is private."),
        ("removed0000", "That video was removed."),
        ("blocked0000", "That video is blocked in your country."),
        ("agegate0000", "That video is age-restricted."),
        ("notabot0000", "YouTube asks for a sign-in."),
        ("offline0000", "No connection to YouTube."),
        ("diskful0000", "The disk is full."),
        ("oldver00000", "The yt-dlp on your system ("),
    ];
    for (id, want) in cases {
        let (r, _) = s.run(id, "x", &Cancel::default());
        let err = r.unwrap_err();
        assert!(err.starts_with(want), "{id}: {err}");
    }
    assert!(s.left().is_empty(), "{:?}", s.left());
}

#[test]
fn ytcuts_own_yt_dlp_updates_daily_and_after_an_outdated_failure() {
    let mut s = Setup::new("stale");
    let updates = || {
        fs::read_to_string(s.root.join("updates"))
            .map(|t| t.lines().count())
            .unwrap_or(0)
    };
    // A copy on PATH is never updated: the person is told instead.
    let (r, _) = s.run("stale000000", "x", &Cancel::default());
    assert!(r
        .unwrap_err()
        .contains("is out of date for this video. Update it"));
    assert_eq!(updates(), 0);
    // ytcut's own copy: once before the first download of the day...
    s.tools.own_yt_dlp = true;
    assert!(s.run("okay0000000", "a", &Cancel::default()).0.is_ok());
    assert_eq!(updates(), 1);
    assert!(s.run("okay0000000", "b", &Cancel::default()).0.is_ok());
    assert_eq!(updates(), 1, "not again the same day");
    // ...and again after an outdated failure, then the download is tried once more.
    fs::remove_file(s.root.join("updates")).unwrap();
    let (r, _) = s.run("stale000000", "", &Cancel::default());
    assert_eq!(r.unwrap().file_name().unwrap(), "Fresh Again.m4a");
    assert_eq!(updates(), 1);
    // Still too old after updating: said once, with no loop.
    let (r, _) = s.run("oldver00000", "x", &Cancel::default());
    assert!(r
        .unwrap_err()
        .starts_with("yt-dlp could not handle this video"));
    assert_eq!(updates(), 2);
}

#[test]
fn an_unknown_error_shows_its_reason_and_keeps_the_log() {
    let s = Setup::new("strange");
    let (r, _) = s.run("strange0000", "x", &Cancel::default());
    let err = r.unwrap_err();
    assert!(err.starts_with("Something unexpected happened."), "{err}");
    assert!(err.contains("Details are in"), "{err}");
    let log = fs::read_to_string(s.root.join("logs/download-1.log")).unwrap();
    assert!(log.contains("WARNING: something first"));
    assert!(log.contains("ERROR: [youtube] strange0000"));
}

#[test]
fn network_errors_are_tried_again_twice() {
    let s = Setup::new("flaky");
    let (r, _) = s.run("flaky000000", "", &Cancel::default());
    assert_eq!(r.unwrap().file_name().unwrap(), "Third Time.m4a");
    assert_eq!(
        fs::read_to_string(s.root.join("tries")).unwrap().trim(),
        "3"
    );
}

#[test]
fn two_downloads_finishing_together_keep_both_songs() {
    let s = Setup::new("two");
    let s = Arc::new(s);
    let runs: Vec<_> = (0..2)
        .map(|_| {
            let s = s.clone();
            thread::spawn(move || s.run("okay0000000", "Same", &Cancel::default()).0)
        })
        .collect();
    let mut got: Vec<PathBuf> = runs
        .into_iter()
        .map(|t| t.join().unwrap().unwrap())
        .collect();
    got.sort();
    let names: Vec<_> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["Same 2.m4a", "Same.m4a"]);
}

#[test]
fn cancelling_ends_the_process_and_its_children_and_removes_the_files() {
    let s = Setup::new("cancel");
    let cancel = Cancel::default();
    let stopper = {
        let (cancel, child) = (cancel.clone(), s.root.join("child"));
        thread::spawn(move || {
            // Wait until the fake has started its own child.
            for _ in 0..100 {
                if fs::read_to_string(&child).is_ok_and(|c| !c.trim().is_empty()) {
                    break;
                }
                thread::sleep(std::time::Duration::from_millis(50));
            }
            cancel.cancel();
        })
    };
    let started = std::time::Instant::now();
    let (r, _) = s.run("hang0000000", "x", &cancel);
    stopper.join().unwrap();
    assert_eq!(r.unwrap_err(), "Download stopped.");
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    let child = fs::read_to_string(s.root.join("child")).unwrap();
    // Gone, or a killed child lingering as a zombie of a dead parent. The
    // signal takes a moment to land.
    let stat = || fs::read_to_string(format!("/proc/{}/stat", child.trim())).unwrap_or_default();
    let mut state = stat();
    for _ in 0..40 {
        if state.is_empty() || state.contains(") Z ") {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(50));
        state = stat();
    }
    assert!(
        state.is_empty() || state.contains(") Z "),
        "the child still runs: {state}"
    );
    assert!(s.left().is_empty(), "temporary files stay: {:?}", s.left());
}

/// A real download and slice. Needs the network:
/// `cargo test real_download -- --ignored`
#[test]
#[ignore = "needs the network and YouTube"]
fn real_download_and_slice() {
    let tools =
        crate::native::tools::prepare(&crate::native::store::data_dir().join("tools"), &mut |_| {})
            .unwrap();
    let s = Setup::new("real");
    let url = std::env::var("YTCUT_TEST_LINK")
        .unwrap_or_else(|_| "https://www.youtube.com/watch?v=jNQXAC9IVRw".into());
    let req = DownloadRequest {
        id: 1,
        url,
        title: String::new(),
        artist: String::new(),
        start: Some(5.0),
        end: Some(12.0),
    };
    let path = download(
        &tools,
        &s.music(),
        &s.root.join("logs"),
        &req,
        None,
        &Cancel::default(),
        |_| {},
    )
    .unwrap();
    let length = library::read_tags(&path).duration.unwrap();
    assert!((length - 7.0).abs() < 0.5, "kept {length} s of 7 s");
}
