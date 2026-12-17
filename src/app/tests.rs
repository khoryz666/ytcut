use super::*;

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

fn files(n: usize) -> Vec<PathBuf> {
    (0..n)
        .map(|i| PathBuf::from(format!("/m/Song {i:02}.m4a")))
        .collect()
}

fn app_with(n: usize) -> App {
    let mut app = App::new(init(80, 24));
    update(
        &mut app,
        Msg::Library {
            dir: PathBuf::from("/m"),
            files: files(n),
        },
    );
    app
}

fn press(app: &mut App, k: Key) -> Vec<Effect> {
    update(app, Msg::Key(KeyPress::plain(k)))
}

fn typ(app: &mut App, s: &str) -> Vec<Effect> {
    let mut fx = Vec::new();
    for c in s.chars() {
        fx.extend(press(app, Key::Char(c)));
    }
    fx
}

fn playing(app: &App) -> Option<String> {
    app.current().map(|s| s.title.clone())
}

fn played(fx: &[Effect]) -> Option<PathBuf> {
    fx.iter().find_map(|e| match e {
        Effect::Play { path, .. } => Some(path.clone()),
        _ => None,
    })
}

#[test]
fn enter_plays_and_continues_through_the_shown_list() {
    let mut app = app_with(5);
    typ(&mut app, "jj");
    let fx = press(&mut app, Key::Enter);
    assert_eq!(played(&fx), Some(PathBuf::from("/m/Song 02.m4a")));
    assert!(app.playing);
    update(&mut app, Msg::Ended);
    assert_eq!(playing(&app).as_deref(), Some("Song 03"));
}

#[test]
fn search_narrows_the_list_and_enter_plays_within_it() {
    let mut app = app_with(12);
    typ(&mut app, "/1");
    assert_eq!(app.visible.len(), 3); // 01, 10, 11
    press(&mut app, Key::Enter);
    assert!(app.overlay.is_none());
    press(&mut app, Key::Enter);
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
    update(&mut app, Msg::Ended);
    assert_eq!(playing(&app).as_deref(), Some("Song 10"));
    // Esc clears the search and keeps the playing song in view.
    press(&mut app, Key::Esc);
    assert_eq!(app.visible.len(), 12);
    assert_eq!(
        app.selected_song().map(|s| s.title.as_str()),
        Some("Song 01")
    );
}

#[test]
fn letters_typed_into_text_fields_are_text_not_keys() {
    let mut app = app_with(3);
    // Search.
    typ(&mut app, "/");
    let fx = typ(&mut app, "jklhq");
    assert!(fx.is_empty());
    assert_eq!(app.search.text, "jklhq");
    press(&mut app, Key::Esc);
    // Every field of the add drawer.
    typ(&mut app, "a");
    for _ in 0..5 {
        let fx = typ(&mut app, "jklhq");
        assert!(fx.iter().all(|e| !matches!(e, Effect::Quit(_))));
        press(&mut app, Key::Tab);
    }
    match &app.overlay {
        Overlay::Add(f) => assert!(f.fields.iter().all(|f| f.text == "jklhq")),
        o => panic!("add drawer closed: {o:?}"),
    }
    press(&mut app, Key::Esc);
    // Rename.
    typ(&mut app, "R");
    update(&mut app, Msg::Key(KeyPress::ctrl('u')));
    let fx = typ(&mut app, "jklhq");
    assert!(fx.is_empty());
    let fx = press(&mut app, Key::Enter);
    assert_eq!(
        fx,
        vec![Effect::RenameFile {
            path: PathBuf::from("/m/Song 00.m4a"),
            title: "jklhq".into()
        }]
    );
    // The music folder in settings.
    typ(&mut app, ",");
    press(&mut app, Key::Enter);
    update(&mut app, Msg::Key(KeyPress::ctrl('u')));
    let fx = typ(&mut app, "jklhq");
    assert!(fx.is_empty());
    let fx = press(&mut app, Key::Enter);
    assert!(matches!(&fx[..], [Effect::SaveSettings(s)] if s.library_label == "jklhq"));
}

#[test]
fn random_plays_the_whole_library_shuffled() {
    let mut app = app_with(20);
    typ(&mut app, "/1");
    press(&mut app, Key::Enter);
    let fx = typ(&mut app, "x");
    assert!(played(&fx).is_some());
    assert!(app.queue.shuffle);
    let mut seen = std::collections::HashSet::new();
    seen.insert(playing(&app).unwrap());
    for _ in 0..19 {
        update(&mut app, Msg::Ended);
        seen.insert(playing(&app).unwrap());
    }
    assert_eq!(seen.len(), 20, "a round plays every song once");
}

#[test]
fn back_goes_through_played_songs_and_restarts_after_three_seconds() {
    let mut app = app_with(5);
    press(&mut app, Key::Enter);
    update(&mut app, Msg::Ended);
    update(&mut app, Msg::Ended);
    assert_eq!(playing(&app).as_deref(), Some("Song 02"));
    update(&mut app, Msg::Position(10.0));
    let fx = typ(&mut app, "p");
    assert!(fx.contains(&Effect::Seek(0.0)));
    assert_eq!(playing(&app).as_deref(), Some("Song 02"));
    update(&mut app, Msg::Position(1.0));
    typ(&mut app, "p");
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
    typ(&mut app, "p");
    assert_eq!(playing(&app).as_deref(), Some("Song 00"));
    typ(&mut app, "n");
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
}

#[test]
fn play_next_goes_first_in_order_added() {
    let mut app = app_with(6);
    press(&mut app, Key::Enter);
    typ(&mut app, "jjjjje"); // Song 05
    press(&mut app, Key::Up);
    typ(&mut app, "e"); // Song 04
    assert!(app.notice.as_ref().unwrap().text.contains("plays next"));
    typ(&mut app, "n");
    assert_eq!(playing(&app).as_deref(), Some("Song 05"));
    typ(&mut app, "n");
    assert_eq!(playing(&app).as_deref(), Some("Song 04"));
    typ(&mut app, "n");
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
}

#[test]
fn next_view_jumps_and_removes() {
    let mut app = app_with(6);
    press(&mut app, Key::Enter);
    press(&mut app, Key::Tab);
    assert!(app.next_in_place());
    press(&mut app, Key::Down); // Song 02
    typ(&mut app, "d");
    assert_eq!(app.upcoming()[1].1.title, "Song 03");
    press(&mut app, Key::Enter);
    assert_eq!(playing(&app).as_deref(), Some("Song 03"));
}

#[test]
fn repeat_off_stops_after_the_last_song_and_one_repeats() {
    let mut app = app_with(2);
    typ(&mut app, "rr");
    assert_eq!(app.queue.repeat, Repeat::Off);
    press(&mut app, Key::Enter);
    update(&mut app, Msg::Ended);
    let fx = update(&mut app, Msg::Ended);
    assert!(fx.contains(&Effect::Stop));
    assert!(!app.playing);
    // Space starts again from the beginning.
    let fx = typ(&mut app, " ");
    assert_eq!(played(&fx), Some(PathBuf::from("/m/Song 00.m4a")));
    typ(&mut app, "r");
    assert_eq!(app.queue.repeat, Repeat::All);
    typ(&mut app, "r");
    update(&mut app, Msg::Ended);
    assert_eq!(playing(&app).as_deref(), Some("Song 00"));
    typ(&mut app, "n");
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
}

#[test]
fn seeking_stays_inside_the_song_and_past_the_end_moves_on() {
    let mut app = app_with(3);
    press(&mut app, Key::Enter);
    update(
        &mut app,
        Msg::Started {
            path: PathBuf::from("/m/Song 00.m4a"),
            duration: Some(100.0),
        },
    );
    update(&mut app, Msg::Position(2.0));
    let fx = press(&mut app, Key::Left);
    assert!(fx.contains(&Effect::Seek(0.0)));
    update(&mut app, Msg::Position(80.0));
    let fx = update(&mut app, Msg::Key(KeyPress::shift(Key::Right)));
    assert!(played(&fx).is_some(), "{fx:?}");
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
}

#[test]
fn volume_is_perceptual_and_saved_after_a_moment() {
    let mut app = app_with(1);
    let fx = typ(&mut app, "-");
    assert_eq!(app.volume, 65);
    assert_eq!(fx, vec![Effect::SetVolume(0.65 * 0.65)]);
    typ(&mut app, "++++++++++");
    assert_eq!(app.volume, 100);
    assert!(update(&mut app, Msg::Tick(0.5)).is_empty());
    let fx = update(&mut app, Msg::Tick(1.5));
    assert!(matches!(&fx[..], [Effect::SaveState(s)] if s.volume == 100));
    assert!(update(&mut app, Msg::Tick(3.0)).is_empty());
}

#[test]
fn opens_paused_at_the_saved_song() {
    let mut i = init(80, 24);
    i.state.song = Some(PathBuf::from("/m/Song 03.m4a"));
    i.state.position = 42.0;
    let mut app = App::new(i);
    let fx = update(
        &mut app,
        Msg::Library {
            dir: PathBuf::from("/m"),
            files: files(5),
        },
    );
    assert_eq!(fx, vec![Effect::LoadPeaks(PathBuf::from("/m/Song 03.m4a"))]);
    assert!(!app.playing);
    assert_eq!(playing(&app).as_deref(), Some("Song 03"));
    assert_eq!(app.selected_song().unwrap().title, "Song 03");
    let fx = typ(&mut app, " ");
    assert_eq!(
        fx[0],
        Effect::Play {
            path: PathBuf::from("/m/Song 03.m4a"),
            from: 42.0
        }
    );
}

#[test]
fn songs_that_fail_are_skipped_and_all_failing_stops_once() {
    let mut app = app_with(3);
    press(&mut app, Key::Enter);
    update(
        &mut app,
        Msg::PlayFailed {
            path: PathBuf::from("/m/Song 00.m4a"),
            reason: "not a sound file".into(),
        },
    );
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
    assert!(app.notice.as_ref().unwrap().text.contains("Skipped"));
    update(
        &mut app,
        Msg::PlayFailed {
            path: PathBuf::from("/m/Song 01.m4a"),
            reason: "x".into(),
        },
    );
    let fx = update(
        &mut app,
        Msg::PlayFailed {
            path: PathBuf::from("/m/Song 02.m4a"),
            reason: "x".into(),
        },
    );
    assert!(fx.contains(&Effect::Stop));
    assert!(!app.playing);
    assert!(app
        .notice
        .as_ref()
        .unwrap()
        .text
        .starts_with("None of the songs"));
}

#[test]
fn a_lost_device_pauses_and_space_tries_again() {
    let mut app = app_with(3);
    press(&mut app, Key::Enter);
    update(&mut app, Msg::Position(30.0));
    update(&mut app, Msg::DeviceLost);
    assert!(!app.playing);
    assert_eq!(app.position, 30.0);
    let fx = typ(&mut app, " ");
    assert_eq!(
        fx[0],
        Effect::ReopenAudio {
            path: PathBuf::from("/m/Song 00.m4a"),
            from: 30.0
        }
    );
}

#[test]
fn no_device_at_start_still_shows_the_songs() {
    let mut app = app_with(3);
    update(&mut app, Msg::NoDevice("No sound device was found.".into()));
    assert_eq!(app.visible.len(), 3);
    assert!(ui::layout(&app).player.is_some());
}

#[test]
fn pasting_a_link_opens_the_add_drawer_and_enter_downloads() {
    let mut app = app_with(1);
    update(&mut app, Msg::ToolsReady);
    let fx = update(&mut app, Msg::Paste("https://youtu.be/abcdefghijk".into()));
    assert_eq!(
        fx,
        vec![Effect::LookUpLink("https://youtu.be/abcdefghijk".into())]
    );
    update(
        &mut app,
        Msg::LinkInfo(LinkInfo {
            url: "https://youtu.be/abcdefghijk".into(),
            title: "Kopi".into(),
            channel: "Static".into(),
            duration: Some(223.0),
            ..Default::default()
        }),
    );
    typ(&mut app, "1:30");
    press(&mut app, Key::Tab);
    typ(&mut app, "3:39");
    let fx = press(&mut app, Key::Enter);
    assert_eq!(
        fx,
        vec![Effect::StartDownload(DownloadRequest {
            id: 1,
            url: "https://youtu.be/abcdefghijk".into(),
            title: "Kopi".into(),
            artist: "Static".into(),
            start: Some(90.0),
            end: Some(219.0),
        })]
    );
    assert_eq!(app.jobs.len(), 1);
    // Quitting while it runs asks first.
    let fx = typ(&mut app, "q");
    assert!(fx.is_empty());
    assert_eq!(app.overlay, Overlay::QuitWhileDownloading);
    let fx = typ(&mut app, "n");
    assert!(fx.is_empty());
    // From the settings too.
    typ(&mut app, ",");
    let fx = typ(&mut app, "q");
    assert!(fx.is_empty());
    assert_eq!(app.overlay, Overlay::QuitWhileDownloading);
    typ(&mut app, "n");
    update(
        &mut app,
        Msg::JobDone {
            id: 1,
            path: PathBuf::from("/m/Static - Kopi.m4a"),
        },
    );
    assert_eq!(app.selected_song().unwrap().title, "Kopi");
    assert!(app.notice.as_ref().unwrap().text.contains("Enter plays it"));
}

#[test]
fn bad_times_are_explained_and_nothing_starts() {
    let mut app = app_with(1);
    typ(&mut app, "a");
    update(&mut app, Msg::Paste("https://youtu.be/abcdefghijk".into()));
    press(&mut app, Key::Tab);
    press(&mut app, Key::Tab);
    press(&mut app, Key::Tab);
    typ(&mut app, "soon");
    let fx = press(&mut app, Key::Enter);
    assert!(fx.is_empty());
    match &app.overlay {
        Overlay::Add(f) => assert!(f.error.as_ref().unwrap().contains("is not a time")),
        o => panic!("{o:?}"),
    }
}

#[test]
fn errors_stay_until_a_key_and_info_goes_after_four_seconds() {
    let mut app = app_with(1);
    update(&mut app, Msg::Error("That video is private.".into()));
    update(&mut app, Msg::Tick(5.0));
    assert!(app.notice.is_some());
    press(&mut app, Key::Down);
    assert!(app.notice.is_none());
    typ(&mut app, "s");
    update(&mut app, Msg::Tick(8.0));
    assert!(app.notice.is_some());
    update(&mut app, Msg::Tick(9.1));
    assert!(app.notice.is_none());
}

#[test]
fn deleting_the_playing_song_moves_on() {
    let mut app = app_with(3);
    press(&mut app, Key::Enter);
    typ(&mut app, "d");
    assert!(matches!(app.overlay, Overlay::Delete { .. }));
    let fx = typ(&mut app, "y");
    assert_eq!(
        fx,
        vec![Effect::DeleteFile(PathBuf::from("/m/Song 00.m4a"))]
    );
    update(&mut app, Msg::Deleted(PathBuf::from("/m/Song 00.m4a")));
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
    assert_eq!(app.songs.len(), 2);
}

#[test]
fn a_rescan_keeps_the_selection_and_the_queue() {
    let mut app = app_with(4);
    typ(&mut app, "jj");
    press(&mut app, Key::Enter);
    let mut f = files(4);
    f.insert(0, PathBuf::from("/m/Aaa.m4a"));
    update(
        &mut app,
        Msg::Library {
            dir: PathBuf::from("/m"),
            files: f,
        },
    );
    assert_eq!(app.selected_song().unwrap().title, "Song 02");
    update(&mut app, Msg::Ended);
    assert_eq!(playing(&app).as_deref(), Some("Song 03"));
}

#[test]
fn mouse_click_selects_and_double_click_plays() {
    let mut app = app_with(5);
    let l = ui::layout(&app).list.unwrap();
    let click = |app: &mut App, now: f64| {
        update(app, Msg::Tick(now));
        update(
            app,
            Msg::Mouse(Mouse {
                kind: MouseKind::Down,
                column: 10,
                row: l.y + 2,
            }),
        )
    };
    click(&mut app, 1.0);
    assert_eq!(app.selected, 2);
    assert!(!app.playing);
    let fx = click(&mut app, 1.2);
    assert_eq!(played(&fx), Some(PathBuf::from("/m/Song 02.m4a")));
}

#[test]
fn b_leaves_playing_and_settings_change_the_sign_in() {
    let mut app = app_with(2);
    let fx = typ(&mut app, "b");
    assert!(fx.is_empty());
    press(&mut app, Key::Enter);
    let fx = typ(&mut app, "b");
    assert!(matches!(&fx[..], [Effect::Detach(_)]));
    typ(&mut app, ",j");
    let fx = press(&mut app, Key::Enter);
    assert!(
        matches!(&fx[..], [Effect::SaveSettings(s)] if s.sign_in.as_deref() == Some("Firefox"))
    );
}

#[test]
fn search_keeps_the_playing_song_selected_and_esc_keeps_the_song_found() {
    let mut app = app_with(12);
    typ(&mut app, "j");
    press(&mut app, Key::Enter); // Song 01 plays
    typ(&mut app, "jjj"); // Song 04 selected
    typ(&mut app, "/1");
    // Song 04 is hidden; the playing song is shown and selected.
    assert_eq!(app.visible[app.selected], app.queue.current().unwrap());
    press(&mut app, Key::Down); // Song 10
    press(&mut app, Key::Esc);
    assert_eq!(app.visible.len(), 12);
    assert_eq!(
        app.song(app.visible[app.selected]).unwrap().title,
        "Song 10"
    );
}

#[test]
fn the_first_download_shows_the_helpers_and_the_drawer_closes_when_they_are_ready() {
    let mut app = app_with(1);
    update(&mut app, Msg::Paste("https://youtu.be/abcdefghijk".into()));
    let fx = press(&mut app, Key::Enter);
    assert!(matches!(fx[..], [Effect::StartDownload(_)]));
    assert!(matches!(&app.overlay, Overlay::Add(f) if f.waiting == Some(1)));
    // Typing does nothing while waiting; the download already started.
    assert!(typ(&mut app, "x").is_empty());
    assert!(matches!(&app.overlay, Overlay::Add(f) if f.waiting == Some(1)));
    update(
        &mut app,
        Msg::Helpers(vec![Helper {
            name: "yt-dlp".into(),
            done: 1,
            total: Some(2),
            finished: false,
        }]),
    );
    assert_eq!(app.helpers.len(), 1);
    update(&mut app, Msg::ToolsReady);
    assert_eq!(app.overlay, Overlay::None);
    assert!(app.helpers.is_empty());
    // Later downloads close the drawer at once.
    update(&mut app, Msg::Paste("https://youtu.be/bbbbbbbbbbb".into()));
    press(&mut app, Key::Enter);
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.jobs.len(), 2);
}

#[test]
fn helpers_that_fail_close_the_drawer_and_say_why() {
    let mut app = app_with(1);
    update(&mut app, Msg::Paste("https://youtu.be/abcdefghijk".into()));
    press(&mut app, Key::Enter);
    update(
        &mut app,
        Msg::JobFailed {
            id: 1,
            message: "The helper programs could not be set up.".into(),
        },
    );
    assert_eq!(app.overlay, Overlay::None);
    assert!(app.jobs.is_empty());
}

#[test]
fn a_link_already_in_the_library_plays_instead_of_downloading() {
    let mut app = app_with(3);
    let path = app.songs[2].path.clone();
    update(
        &mut app,
        Msg::Tags(vec![Tags {
            path,
            title: Some("Kopi".into()),
            video_id: Some("abcdefghijk".into()),
            ..Default::default()
        }]),
    );
    update(&mut app, Msg::ToolsReady);
    update(&mut app, Msg::Paste("https://youtu.be/abcdefghijk".into()));
    update(
        &mut app,
        Msg::LinkInfo(LinkInfo {
            url: "https://youtu.be/abcdefghijk".into(),
            id: "abcdefghijk".into(),
            title: "Kopi".into(),
            ..Default::default()
        }),
    );
    let Overlay::Add(form) = &app.overlay else {
        panic!("the add drawer is open");
    };
    assert!(app.already_added(form).is_some());
    let fx = press(&mut app, Key::Enter);
    assert!(
        fx.iter().any(|e| matches!(e, Effect::Play { .. })),
        "{fx:?}"
    );
    assert!(!fx.iter().any(|e| matches!(e, Effect::StartDownload(_))));
    assert_eq!(app.selected_song().unwrap().title, "Kopi");
}

#[test]
fn a_start_time_in_the_link_is_suggested() {
    let mut app = app_with(1);
    update(
        &mut app,
        Msg::Paste("https://youtu.be/abcdefghijk?t=90".into()),
    );
    update(
        &mut app,
        Msg::LinkInfo(LinkInfo {
            url: "https://youtu.be/abcdefghijk?t=90".into(),
            start: Some(90.0),
            duration: Some(200.0),
            ..Default::default()
        }),
    );
    let Overlay::Add(form) = &app.overlay else {
        panic!("the add drawer is open");
    };
    assert_eq!(form.fields[ADD_START].text, "1:30");
}

#[test]
fn x_stops_a_download_after_asking() {
    let mut app = app_with(1);
    update(&mut app, Msg::ToolsReady);
    assert!(typ(&mut app, "X").is_empty());
    assert_eq!(app.overlay, Overlay::None);
    for link in [
        "https://youtu.be/aaaaaaaaaaa",
        "https://youtu.be/bbbbbbbbbbb",
    ] {
        update(&mut app, Msg::Paste(link.into()));
        press(&mut app, Key::Enter);
    }
    typ(&mut app, "X");
    assert_eq!(app.overlay, Overlay::StopDownload { id: 2 });
    press(&mut app, Key::Tab);
    assert_eq!(app.overlay, Overlay::StopDownload { id: 1 });
    let fx = typ(&mut app, "y");
    assert_eq!(fx, vec![Effect::CancelDownload(1)]);
    // n keeps it.
    typ(&mut app, "X");
    assert!(typ(&mut app, "n").is_empty());
    assert_eq!(app.overlay, Overlay::None);
}

// ---------- cutting ----------

/// Five songs of 200 s; "Song 01" plays at 50 s and "Song 03" is selected.
fn cut_setup() -> App {
    let mut app = app_with(5);
    let tags = files(5)
        .into_iter()
        .map(|p| Tags {
            path: p,
            duration: Some(200.0),
            ..Default::default()
        })
        .collect();
    update(&mut app, Msg::Tags(tags));
    typ(&mut app, "j");
    press(&mut app, Key::Enter);
    update(&mut app, Msg::Position(50.0));
    typ(&mut app, "jj");
    app
}

fn view(app: &App) -> &CutView {
    match &app.overlay {
        Overlay::Cut(v) => v,
        o => panic!("not cutting: {o:?}"),
    }
}

fn listened(fx: &[Effect]) -> Option<(f64, Option<f64>)> {
    fx.iter().find_map(|e| match e {
        Effect::Listen { from, until, .. } => Some((*from, *until)),
        _ => None,
    })
}

#[test]
fn c_opens_the_cut_view_and_plays_the_song_from_the_start() {
    let mut app = cut_setup();
    let fx = press(&mut app, Key::Char('c'));
    let v = view(&app);
    assert_eq!(v.path, PathBuf::from("/m/Song 03.m4a"));
    assert_eq!((v.start, v.end, v.len), (0.0, 200.0, 200.0));
    assert_eq!(listened(&fx), Some((0.0, None)));
    assert!(fx.contains(&Effect::LoadPeaks(PathBuf::from("/m/Song 03.m4a"))));
    // The playing song's position is kept to go back to.
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
    assert!(!app.playing);
}

#[test]
fn the_playing_song_is_cut_from_where_it_is() {
    let mut app = cut_setup();
    typ(&mut app, "kk");
    let fx = press(&mut app, Key::Char('c'));
    assert_eq!(listened(&fx), Some((50.0, None)));
}

#[test]
fn i_and_o_mark_the_moment_they_are_pressed_and_the_last_one_is_active() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(27.0));
    let fx = press(&mut app, Key::Char('i'));
    // Marking while listening does not interrupt the music.
    assert_eq!(listened(&fx), None);
    update(&mut app, Msg::Position(162.4));
    press(&mut app, Key::Char('o'));
    let v = view(&app);
    assert_eq!((v.start, v.end, v.active), (27.0, 162.4, Marker::End));
    assert_eq!(v.label(), "0.27-2.42");
    press(&mut app, Key::Tab);
    assert_eq!(view(&app).active, Marker::Start);
}

#[test]
fn arrows_move_the_active_marker_and_play_a_preview() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(30.0));
    press(&mut app, Key::Char('i'));
    let fx = press(&mut app, Key::Right);
    assert_eq!(view(&app).start, 31.0);
    // The start preview plays on from the start marker.
    assert_eq!(listened(&fx), Some((31.0, None)));

    update(&mut app, Msg::Position(120.0));
    press(&mut app, Key::Char('o'));
    let fx = press(&mut app, Key::Left);
    assert_eq!(view(&app).end, 119.0);
    // The end preview plays the last 1.5 seconds and stops at the marker.
    assert_eq!(listened(&fx), Some((117.5, Some(119.0))));
    // Each move starts a new preview, which replaces the last one.
    let fx = press(&mut app, Key::Left);
    assert_eq!(
        fx.iter()
            .filter(|e| matches!(e, Effect::Listen { .. }))
            .count(),
        1
    );
    assert_eq!(listened(&fx), Some((116.5, Some(118.0))));
}

#[test]
fn z_zooms_to_tenths_around_the_active_marker() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(60.0));
    press(&mut app, Key::Char('i'));
    press(&mut app, Key::Char('z'));
    assert!(view(&app).zoom);
    // 74 columns at a tenth of a second each, centred on the marker.
    let (a, b) = view(&app).window(74);
    assert!(
        (a - 56.3).abs() < 1e-9 && (b - 63.7).abs() < 1e-9,
        "{a} {b}"
    );
    press(&mut app, Key::Right);
    assert!((view(&app).start - 60.1).abs() < 1e-9);
    press(&mut app, Key::Char('z'));
    press(&mut app, Key::Right);
    assert!((view(&app).start - 61.1).abs() < 1e-9);
    assert_eq!(view(&app).window(74), (0.0, 200.0));
}

#[test]
fn start_cannot_pass_end_and_the_shortest_cut_is_one_second() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(100.0));
    press(&mut app, Key::Char('o'));
    update(&mut app, Msg::Position(150.0));
    press(&mut app, Key::Char('i'));
    assert_eq!(view(&app).start, 99.0);
    assert!(app
        .notice
        .as_ref()
        .unwrap()
        .text
        .contains("a second before"));
    // Arrows stop at the limit and play nothing when nothing moved.
    let fx = press(&mut app, Key::Right);
    assert_eq!(view(&app).start, 99.0);
    assert_eq!(listened(&fx), None);
    press(&mut app, Key::Tab);
    press(&mut app, Key::Left);
    assert_eq!(view(&app).end, 100.0);
    // Ends never pass the song's length or the start of the song.
    update(&mut app, Msg::Position(0.0));
    press(&mut app, Key::Char('i'));
    for _ in 0..300 {
        press(&mut app, Key::Right);
    }
    press(&mut app, Key::Tab);
    for _ in 0..300 {
        press(&mut app, Key::Right);
    }
    let v = view(&app);
    assert_eq!((v.start, v.end), (99.0, 200.0));
}

#[test]
fn space_plays_the_selection_and_stops() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(10.0));
    press(&mut app, Key::Char('i'));
    update(&mut app, Msg::Position(20.0));
    press(&mut app, Key::Char('o'));
    let fx = press(&mut app, Key::Char(' '));
    assert_eq!(listened(&fx), Some((10.0, Some(20.0))));
    update(&mut app, Msg::Position(19.9));
    let fx = update(&mut app, Msg::Ended);
    // The end of a part is not the end of the song: nothing else starts.
    assert!(fx.is_empty());
    assert!(!view(&app).playing);
    assert_eq!(playing(&app).as_deref(), Some("Song 01"));
}

#[test]
fn esc_leaves_without_saving_and_plays_what_played_before() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(70.0));
    let fx = press(&mut app, Key::Esc);
    assert!(app.overlay.is_none());
    assert!(!fx.iter().any(|e| matches!(e, Effect::SaveCut { .. })));
    assert!(fx.contains(&Effect::Play {
        path: PathBuf::from("/m/Song 01.m4a"),
        from: 50.0
    }));
    assert!(app.playing);
    assert_eq!(app.position, 50.0);
}

#[test]
fn esc_leaves_a_paused_song_paused() {
    let mut app = cut_setup();
    press(&mut app, Key::Char(' '));
    assert!(!app.playing);
    press(&mut app, Key::Char('c'));
    let fx = press(&mut app, Key::Esc);
    assert!(fx.contains(&Effect::Stop));
    assert!(played(&fx).is_none());
    assert!(!app.playing);
    // Space continues where it was.
    let fx = press(&mut app, Key::Char(' '));
    assert!(fx.contains(&Effect::Play {
        path: PathBuf::from("/m/Song 01.m4a"),
        from: 50.0
    }));
}

#[test]
fn enter_saves_a_new_song_and_selects_it() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    update(&mut app, Msg::Position(27.0));
    press(&mut app, Key::Char('i'));
    update(&mut app, Msg::Position(162.4));
    press(&mut app, Key::Char('o'));
    let fx = press(&mut app, Key::Enter);
    assert!(fx.contains(&Effect::SaveCut {
        path: PathBuf::from("/m/Song 03.m4a"),
        start: 27.0,
        end: 162.4,
        fetch: false,
        convert: false,
    }));
    assert_eq!(view(&app).stage, Stage::Saving);
    let fx = update(
        &mut app,
        Msg::CutSaved {
            path: PathBuf::from("/m/Song 03 (0.27-2.42).m4a"),
            title: "Song 03 (0.27-2.42)".into(),
        },
    );
    assert!(app.overlay.is_none());
    assert_eq!(
        app.notice.as_ref().unwrap().text,
        "Saved Song 03 (0.27-2.42). Enter plays it."
    );
    assert_eq!(
        app.selected_song().map(|s| s.title.as_str()),
        Some("Song 03 (0.27-2.42)")
    );
    // What played before plays on, and the folder is read again.
    assert!(app.playing);
    assert!(fx.contains(&Effect::ScanLibrary(PathBuf::from("/m"))));
    let fx = press(&mut app, Key::Enter);
    assert_eq!(
        played(&fx),
        Some(PathBuf::from("/m/Song 03 (0.27-2.42).m4a"))
    );
}

#[test]
fn a_missing_ffmpeg_or_a_needed_conversion_is_asked_about_first() {
    let mut app = cut_setup();
    press(&mut app, Key::Char('c'));
    press(&mut app, Key::Enter);
    update(&mut app, Msg::CutNeedsFfmpeg);
    assert_eq!(view(&app).stage, Stage::NeedsFfmpeg);
    let fx = press(&mut app, Key::Enter);
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::SaveCut {
            fetch: true,
            convert: false,
            ..
        }
    )));
    update(&mut app, Msg::CutNeedsConversion);
    assert_eq!(view(&app).stage, Stage::NeedsConversion);
    // Esc goes back to marking without saving.
    press(&mut app, Key::Esc);
    assert_eq!(view(&app).stage, Stage::Marking);
    press(&mut app, Key::Enter);
    update(&mut app, Msg::CutNeedsConversion);
    let fx = press(&mut app, Key::Enter);
    assert!(fx
        .iter()
        .any(|e| matches!(e, Effect::SaveCut { convert: true, .. })));
    update(
        &mut app,
        Msg::CutFailed("ffmpeg could not cut it: odd".into()),
    );
    let v = view(&app);
    assert_eq!(v.stage, Stage::Marking);
    assert_eq!(v.error.as_deref(), Some("ffmpeg could not cut it: odd"));
}

#[test]
fn a_cut_of_a_downloaded_video_does_not_count_as_the_whole_video() {
    let mut app = app_with(0);
    update(
        &mut app,
        Msg::Library {
            dir: PathBuf::from("/m"),
            files: vec![PathBuf::from("/m/Blue (0.10-0.40).m4a")],
        },
    );
    update(
        &mut app,
        Msg::Tags(vec![Tags {
            path: PathBuf::from("/m/Blue (0.10-0.40).m4a"),
            duration: Some(30.0),
            video_id: Some("q8Zr2mVx0aE".into()),
            ..Default::default()
        }]),
    );
    let form = AddForm {
        info: Some(LinkInfo {
            id: "q8Zr2mVx0aE".into(),
            duration: Some(223.0),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(app.already_added(&form), None);
}

fn upcoming_paths(app: &App) -> Vec<PathBuf> {
    app.upcoming().iter().map(|(_, s)| s.path.clone()).collect()
}

#[test]
fn a_handover_carries_on_with_the_same_song_place_and_queue() {
    let mut app = app_with(10);
    typ(&mut app, "s");
    press(&mut app, Key::Enter);
    typ(&mut app, "nn");
    press(&mut app, Key::Down);
    typ(&mut app, "e-");
    update(&mut app, Msg::Position(42.5));
    let h = app.handover();
    assert!(h.playing);

    let mut next = App::new(Init {
        state: h.state.clone(),
        handover: Some(h.clone()),
        ..init(80, 24)
    });
    let fx = update(
        &mut next,
        Msg::Library {
            dir: PathBuf::from("/m"),
            files: files(10),
        },
    );
    assert!(fx.iter().any(|e| matches!(e,
        Effect::Play { path, from } if Some(path) == h.state.song.as_ref() && *from == 42.5)));
    assert!(next.playing);
    assert_eq!(playing(&next), playing(&app));
    assert_eq!(upcoming_paths(&next), upcoming_paths(&app));
    assert!(next.queue.shuffle);
    assert_eq!(next.volume, app.volume);
    // The new player hands over the same again.
    assert_eq!(next.handover(), h);
}

#[test]
fn a_handover_of_a_song_outside_the_folder_plays_nothing() {
    let mut other = App::new(Init {
        settings: Settings {
            library_dir: PathBuf::from("/x"),
            ..init(80, 24).settings
        },
        ..init(80, 24)
    });
    update(
        &mut other,
        Msg::Library {
            dir: PathBuf::from("/x"),
            files: vec![PathBuf::from("/x/Elsewhere.m4a")],
        },
    );
    press(&mut other, Key::Enter);
    let h = other.handover();
    let mut app = App::new(Init {
        handover: Some(h),
        ..init(80, 24)
    });
    let fx = update(
        &mut app,
        Msg::Library {
            dir: PathBuf::from("/m"),
            files: files(3),
        },
    );
    assert_eq!(played(&fx), None);
    assert!(!app.playing);
    assert!(app
        .notice
        .as_ref()
        .unwrap()
        .text
        .contains("not in this music folder"));
}

#[test]
fn the_shell_can_pause_play_skip_and_stop() {
    let mut app = app_with(3);
    press(&mut app, Key::Enter);
    let fx = update(&mut app, Msg::Remote(Remote::Pause));
    assert!(fx.contains(&Effect::Pause) && !app.playing);
    assert!(update(&mut app, Msg::Remote(Remote::Pause)).is_empty());
    update(&mut app, Msg::Remote(Remote::Play));
    assert!(app.playing);
    assert!(update(&mut app, Msg::Remote(Remote::Play)).is_empty());
    let fx = update(&mut app, Msg::Remote(Remote::Next));
    assert_eq!(played(&fx), Some(PathBuf::from("/m/Song 01.m4a")));
    let fx = update(&mut app, Msg::Remote(Remote::Stop));
    assert!(matches!(&fx[..], [Effect::Quit(_)]));
}

#[test]
fn a_folder_made_by_settings_is_pointed_out() {
    let mut app = app_with(3);
    let mut s = app.settings.clone();
    s.library_dir = PathBuf::from("/m/Musci");
    s.library_label = "/m/Musci".into();
    update(&mut app, Msg::SettingsSaved(s));
    update(&mut app, Msg::FolderMade("/m/Musci".into()));
    let text = &app.notice.as_ref().unwrap().text;
    assert!(text.contains("/m/Musci is a new, empty folder"), "{text}");
}
