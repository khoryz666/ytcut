# Progress

Work on branch `next`, following START.md. Each task lists its state, the commands that were run with their real results, decisions, and what could not be tested. After an interruption, read this file and `git log` first.

Environment used: Linux x86-64 container, Rust 1.97 stable, ffmpeg 6, tmux, Nix available, no sound card (ALSA null device through `.asoundrc`), outbound network through a proxy (crates.io works; YouTube is not used).

Helpers outside the repository: `/home/user/check/` holds `mksongs.sh` (test songs: tags, no tags, wide characters, a title over 100 characters, a corrupt file), `run.sh` (starts ytcut in tmux with temporary HOME, config, data and state, a null sound device and a fake `yt-dlp`), `keys.sh` and `cap.sh`.

## Task 1: Repair the release and the worst bugs — done

A. Release pipeline
- `cargo check --locked` on 404869f: `error: cannot update the lock file ... because --locked was passed`. Confirmed: Cargo.lock still said 0.4.3.
- Cargo.lock refreshed. Yanked versions confirmed through the crates.io API (serde, serde_core, serde_derive 1.0.229, pin-project-lite 0.2.17: `yanked=True`); now serde* 1.0.230 and pin-project-lite 0.2.19 (`yanked=False`).
- auto-release.yml deleted. scripts/release.sh added. flake.nix reads the version with `lib.importTOML`. CI clippy and test use `--locked`. release.yml stops with "Tag vX does not match the version in Cargo.toml (Y)" when they differ.
- release.sh tried on a throwaway clone (`/tmp/rel`, bare origin with main = next). Refusals, real output:
  - `release: you have uncommitted changes; commit or stash them first`
  - `release: you are on 'other'; releases are made from main`
  - `release: tag v0.4.5 already exists`
  - `release: main is 1 commit(s) behind origin/main; pull first`
  - `release: 0.2.9 is not greater than the current version 0.4.4`
  - `release: usage: scripts/release.sh X.Y.Z`
  - full run: exit 0, ran fmt, clippy, tests and `cargo publish --dry-run --locked` (only warning: "aborting upload due to dry run"), left commit `chore: release 0.4.5` and tag v0.4.5, printed `git push origin main v0.4.5`.
- Decision (START.md item 5): the script was not run in the real repository. No tag or release is created until the end, where the version becomes 0.5.0.

B. LICENSE (MIT, Khor Yu Zhuang, 2026) and `license = "MIT"` added.

C. Bugs, each reproduced in v0.4.4 by reading the code path and fixed:
1. Palette Enter: `palette_enter()` runs the highlighted item; unit tests `enter_runs_the_highlighted_item`, `enter_with_arguments_runs_the_typed_text`. tmux: `/`, Down x5 to /settings, Enter opens Settings.
2. Settings folder: while editing, every key types. tmux: typed `/tmp/jklhq`, the field showed `Library folder: /tmp/jklhq`.
3. Failed downloads are reported once as a normal message that expires after 8 s and is replaced by newer ones. tmux with a fake yt-dlp that fails: message shown, gone 10 s later, replaced by "Shuffle: ON" after `s`.
4. `ytcut play file` ends: `after_song()` with tests `queue_ends_after_the_last_song_without_wrap`, `queue_wraps_or_repeats_when_asked`. `ytcut play /tmp/one.m4a` exited with code 0 and printed "Stopped.".
5. Help scrolls with j/k, PgUp/PgDn, g. tmux at 100x28: the Commands section and /quit are reachable after scrolling.
6. Esc in the lists clears a search, otherwise does nothing; q quits. tmux: Esc twice in the main view left the program open.
7. .opus is no longer listed. Probed every listed extension with rodio: only opus fails ("The format of the data has not been recognized"). Test `list_skips_formats_that_cannot_play`.
8. /dir and the settings folder reject a missing folder: "There is no folder at /tmp/jklhq. Check the path and try again." (tmux).

D.
1. Every download has its own folder `.ytcut-tmp/<pid>-<n>` holding a locked `owner.lock`; startup removes only folders whose lock is free. Test `stale_temp_folders_go_and_running_ones_stay`.
2. Panic hook restores raw mode and the main screen before printing. Not demonstrated in tmux (no way to trigger a panic from the interface).
3. The background player holds `ytcut-background.lock`; `ytcut stop` signals the pid only while that lock is held. Tests `a_pid_file_without_its_lock_is_ignored`, `a_held_lock_makes_the_pid_trusted`.
4. aarch64-linux removed from the flake.

E. README release section rewritten. Website download links point to `releases/latest/download/...` in a separate commit (9d4b112); the preview note no longer names 0.4.3.

Checks: `cargo fmt --check` ok; `cargo clippy --all-targets --locked -- -D warnings` ok; `cargo test --locked`: 24 passed.
- Release build: `cargo build --release --locked` exit 0.

## Tasks 2 to 4: architecture, playback, interface — done

Decision: tasks 2, 3 and 4 were built together. The old code mixed state, I/O and drawing so closely that splitting it first and redesigning afterwards would have meant writing most of it twice. The new structure follows AGENTS.md from the start.

Done so far (commits e1a6b4b..bb05002):
- `src/lib.rs` + `src/main.rs`; pure modules `app.rs` (App, Msg, Effect, `update`), `queue.rs`, `keys.rs`, `field.rs`, `text.rs`, `ui/`; I/O in `src/native/` (audio, library, peaks, downloads, store, term, cli, background, tools, update) talking to the app over one channel.
- Check `grep -rE "crossterm|rodio|std::(fs|thread|process|net)|Instant::now|SystemTime" src/app.rs src/queue.rs src/ui` prints nothing (also for keys, field, text).
- `cargo check --lib --no-default-features --target wasm32-unknown-unknown` passes.
- 21 behaviour tests in `src/app/tests.rs` with a fake clock (play order, search, text fields take letters, random, back within 3 s, play next, repeat modes, seek past end, volume, resume paused, failing songs skipped and all-failing stops once, lost device, no device, add drawer, bad times, notices, delete the playing song, rescan keeps selection, mouse, settings). Queue property test: 300 seeds x 200 random operations.
- `tests/formats.rs`: every listed format (m4a, m4b, mp3, flac, ogg, oga, wav, aac) decodes and seeks; fixtures are 1 s tones made with ffmpeg.
- Decision: rename (`R`) writes the title tag and also renames the file to "Artist - Title.ext" (never overwriting).
- Decision: opening the interface stops a running background player (simple takeover until the socket handover of task 7).
- `ytcut play FILE...` uses repeat off; `ytcut play` on the folder repeats all. Only the background player (`b`) saves its place, every 5 s and on SIGTERM/SIGHUP.

tmux checks (100x30, test songs): titles, artists and lengths show and tags fill in; the corrupt file is skipped with "Could not play corrupt: it is not a sound file ytcut can read. Skipped it."; waveform drawn; shuffle notices; x then n three times shows "then …" for the next song; quit and reopen (persistent state dir) reopened paused at "Amber Road" 0:22, shuffled (capture `/home/user/check/caps/t3-reopened.txt`).

Could not test here: the container's ALSA null device consumes sound about 80 to 100 times faster than real time, so positions in tmux race ahead and `p` always restarts the song (position > 3 s). The "back within 3 s" and timing behaviour is proven by the unit tests with a fake clock instead. Real audio output needs a person with speakers.

Design comparison (`src/ui/tests.rs`): library, small, search, keys, settings, rename, delete, failed, empty, next and small_next are built from real App states and compared cell by cell (character, foreground, background, bold) with the `.ans` files. Only the waveform rows are masked, since their heights come from the audio. All 11 match. Fixes this needed: two cells between title and artist, accent colour for the lower part of the logo, the download bar one cell longer, no "shuffled" in the player while the next songs show it, no selection band while settings are open, and the selected row in the scenes. add, helpers and cut belong to tasks 5 and 6.

Snapshots (insta, `src/ui/snapshots/`): 15 states x 4 sizes = 60 files: empty, 5 songs, 500 songs, playing, paused, downloading, failed download, no sound device, very long and wide-character titles, search, settings, keys, rename, delete, add. Each was read.

CI: new `wasm` job checks `--no-default-features` for wasm32 and runs the grep check.

Measurements (release build, real-time PulseAudio null sink installed in the container so playback runs at real speed):
- 5000 files: listed in 8.5 ms, all tags read in 133 ms (`cargo test --release -- --ignored list_of_5000`).
- CPU, measured from /proc over 20 to 30 s: playing 1.55%; paused 0.06%; idle with nothing loaded 0.20%. First measurement while paused was 1.45%: an open output stream keeps the sound server busy. The engine now closes the device after 3 s of silence and opens it again on play or resume, continuing at the same place.

Images: `ans2png.py` (outside the repo) draws tmux captures with colour. Saved in the shared folder `ytcut/screens/`: before (v0.4.4) and after at 100x30 and 60x16, plus search, settings, keys, next at 60x16 and 140x34, and 200x50.

Designer review, five weakest points found in the captures, all fixed:
1. Searching moved the selection to the first match even when the playing song matched; now the selected song stays, or the playing song is selected (design/search shows that). Typing and pasting both follow it.
2. Esc after searching jumped back to the playing song and lost the song the person had just found; now that song stays selected.
3. Loud, evenly mastered songs drew as a solid block; the waveform is now scaled between a floor (half the 10th percentile) and the loudest column, so the shape shows and silence stays low. Test `loud_songs_still_show_their_shape_and_silence_stays_low`.
4. After playing a search result alone, the player said "then Low Tide Radio" about the same song; a song followed by itself shows no "then".
5. The keys page in small windows cut off the list with no sign that it scrolls; the heading now says "j k scroll" when the keys do not fit.

Before and after captures (text) are in the report at the end of these tasks.

You check (not possible here): real speakers, and shrinking a real terminal window slowly; tmux resizes between 200x50, 140x34, 100x30 and 60x16 drew without wrapping or overlap.
