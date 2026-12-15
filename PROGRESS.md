# Progress

Work on branch `next`, following START.md. Each task lists its state, the commands that were run with their real results, decisions, and what could not be tested. After an interruption, read this file and `git log` first.

Environment used: Linux x86-64 container, Rust 1.97 stable, ffmpeg 6, tmux, Nix available, no sound card (ALSA null device through `.asoundrc`), outbound network through a proxy (crates.io works; YouTube is not used).

Helpers outside the repository: `/home/user/check/` holds `mksongs.sh` (test songs: tags, no tags, wide characters, a title over 100 characters, a corrupt file), `run.sh` (starts ytcut in tmux with temporary HOME, config, data and state, a null sound device and a fake `yt-dlp`), `keys.sh` and `cap.sh`.

## Standing requests from hongye

- Task 10: diagrams and ARCHITECTURE.md stay plain, with no colour unless it is necessary (asked 2026-12-15).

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

## Task 5 — done

Much of the download flow already existed after tasks 2 to 4 (lookup with one `--dump-json`, slicing fields, link parsing, `ba[ext=m4a]/ba`, `after_move` path, two jobs at a time, error sentences, `ytcut add`). This task finished the rest:

- Helpers are found or fetched only when a link is first looked up or downloaded. A working copy on PATH comes first (checked with `--version`), ytcut's own copy second, a download last. Downloads show name, size and progress in the drawer as in design/helpers, and the song continues by itself. With all helpers present, the interface knows at start without the network. Decision: the fetch starts when a link is pasted, because the lookup itself needs yt-dlp; deno is shown too, so the drawer says "three helper programs" when all three are missing.
- Decision: ureq now uses the system's certificates and the HTTPS_PROXY variable, so helper downloads also work behind company proxies (this is how it was tested here).
- Real run (release build, PATH without any helper): yt-dlp, ffmpeg and deno were downloaded from GitHub with live progress ("42 of 65 MB"), checked against their published checksums and installed; the next start found them at once. Capture `helpers-real-a`.
- Already in the library: the video ID is read from the comment tag; the drawer says "Already in your library. Enter plays it." and Enter plays it.
- `X` stops a download after asking ("Stop downloading X? y stop, n keep, Tab next download"). The keys page lists `X` only while something downloads, so the keys design still matches.
- Playlist links say "Only this video is downloaded, not the playlist." in the drawer.
- The thumbnail is saved as cover art: yt-dlp converts it to JPEG with ffmpeg, ytcut puts it in the tags with lofty. No extra tool.
- Fixed: two downloads with the same name finishing together could overwrite each other in the copy fallback; the move now never overwrites and takes the next free name. The empty temporary folder no longer stays in the music folder.
- Fixed: proxy and tunnel failures were reported as "yt-dlp is out of date" because yt-dlp adds "please report this issue"; network failures are checked first now.
- Design tests: add and helpers match design/add.ans and design/helpers.ans cell by cell.

Tests (`src/native/downloads/fake.rs`, Linux): a fake yt-dlp script (`tests/fake-yt-dlp.sh`) covers success with a non-ASCII title, tags and cover; slow progress; each error of item 11; an unknown error with its log; network errors retried twice; two downloads finishing together; cancelling, which ends the script and its child and removes the temporary files. `real_download_and_slice` is `#[ignore]`d and needs YouTube.

Slice measurement (local, ffmpeg stream copy as yt-dlp does with `--download-sections`): codec stays AAC and the bitrate is unchanged (78.4 vs 78.5 kb/s for the test tone; packets are copied). Length is within one AAC frame (23 ms) of the request. Players that read the MP4 edit list (ffmpeg) start exactly on time; ytcut's own decoder starts 10 to 23 ms early. Written in the README.

Could not test here: YouTube is blocked in this container, so no real download or slice ran (helpers were fetched for real, the lookup failed with "No connection to YouTube", as it should). Commands to run on your machine:

    ytcut add "https://youtu.be/<a video>" --start 0:30 --end 1:00
    cargo test --release -- --ignored real_download_and_slice

You check: paste a real link, keep 0:30 to 1:00, press Enter, and listen to the start and end of the result. Also check with ffprobe that the result is `aac` at the source's bitrate.

## Task 6 — done

`c` opens the cut view on the selected song (design/cut, design/small_cut): the song plays from where it was (or from the start), the drawer shows its waveform, and `i` / `o` set start and end while listening. `←` `→` nudge the active marker by a second (a tenth when zoomed) and play a short preview: from a start onwards, or the last 1.5 s up to an end. `Tab` switches marker, `z` zooms to tenths of a second around the active marker, `space` plays exactly the part, `Enter` saves, `Esc` goes back to what was playing (playing, paused or nothing).

Decisions:
- A part is at least one second; the markers cannot cross. A short notice says so when a key is refused.
- The new song sits next to the original as `Artist - Title (1.30-2.42).ext`, title `Title (1.30-2.42)`, same artist, video ID and cover; it is selected with the notice "Saved X. Enter plays it." Nothing is ever overwritten (" 2" etc.). `ytcut cut <NAME> --start --end [--name] [--convert]` does the same without the interface.
- The waveform keeps 4000 peaks now (was 1000) so zooming has real detail; long songs are still sampled in 1000 reads.
- How each format is cut was decided by measuring prototypes, not by guessing: m4a/m4b/aac/mp3 stream copy with the seek before the input; ogg stream copy with the seek on the output (input seek started ~370 ms early); flac and wav re-encoded losslessly (flac copy started 70 ms early, wav copy ended 22 ms late). Anything else asks before converting (AAC 256k, MP3 V0 or Vorbis q7).
- ffmpeg missing: the view asks once ("Cutting needs ffmpeg, a helper program of about 80 MB.") and fetches it with progress.
- A cut of a downloaded video keeps its video ID, so "already in your library" now also compares lengths (within 3 s) and the cut does not count as the whole video.

Measured with the test in `src/native/cut/tests.rs` (tone steps, cut 2.370 to 6.620 s, decoded by ffmpeg and by ytcut's own decoder):

| Format | Start | Length |
|---|---|---|
| m4a | +0.3 ms (ytcut −1.2 ms) | +21 ms |
| mp3 | −5 ms | +22 ms |
| flac | exact | exact |
| ogg | +41 ms | −18 ms |

Every cut kept exactly the tones of seconds 3 to 6. CI now installs ffmpeg so these tests run there.

Live check in tmux (100x30, null sound sink): opened the view on a 60 s tone file, marked while it played, nudged, zoomed, saved; the new file appeared in the folder with title and artist, the list selected it, and Esc after a second `c` went back to the song that was playing. `ytcut cut` saved m4a and flac parts and refused a part under a second.

You check (not possible here, no speakers): cut the chorus out of a song you know well using only your ears, then play the new song and listen to its start and end.

## Task 7 — plan (more than 500 lines, so written down first)

The background part alone is about 400 lines with tests; with updates, helpers and doctor the task is about 1200. Looked once for something simpler: keeping the pid file and only saving the queue to state.toml would be small, but it cannot answer `status`, `next`, `pause` or a takeover without a gap, so it does not meet items 11 to 15. Building it as planned:

- `native/update.rs` shrinks to a version check: once a day (stamp in the cache folder), in a thread, 3 s timeout, silent on failure, skipped under /nix/store and with `check_updates = false`. A new version becomes one quiet notice naming `cargo install ytcut` or the releases page. `self-replace` and `flate2` go; `autoupdate` in old files is ignored; `ytcut update` stays only as a hidden command that says how to update.
- `native/tools.rs`: one table of official downloads per platform (x86-64 and aarch64 Linux and Windows, macOS without ffmpeg); a missing one is a runtime sentence with the packages to install (NixOS and Homebrew named). Own copies must also pass `--version` after download. `yt-dlp -U` only for ytcut's own copy: at most daily before a download, and after an "out of date" failure, then that download is tried once more. PATH is passed in so tests can use fake programs.
- `native/doctor.rs`: `ytcut doctor`.
- `native/control.rs`: a local socket (Unix socket in the runtime folder, mode 0600; named pipe for the current user on Windows, via the `interprocess` crate), one JSON line per message: status, pause, play, next, stop, handover, release. Its answer is the proof that a player lives; the pid and lock files go.
- `queue.rs` gets a plain snapshot, `app.rs` a `Handover` (state, playing, queue by path) used in both directions: `b` writes it for a new background player and keeps playing until that player says it plays; opening ytcut asks the player for it, starts at the same place, then tells the player to stop.

## Task 7 — done

What changed, as planned above, plus:

- Decision: no self-update at all. Patch releases installed silently were the riskiest code in the program (a replaced binary under a package manager, or half-written on a full disk). The daily check is one GET of the `releases/latest` redirect on github.com, no API token, nothing about the user sent; it shows one line in the notice bar.
- `ytcut play` with no files and a paused background player resumes it and prints its status line, so the shell has a play command too.
- A broken own helper is not silently redownloaded: doctor and the error both say to delete it (or install the system one). On NixOS a downloaded binary cannot start, so there it only names the Nix package.
- `yt-dlp -U` stamp (`yt-dlp.updated`) sits next to ytcut's own copy, so deleting the tools folder resets it.
- CI now runs on Intel and Arm Linux, macOS (Apple silicon) and Windows. A Windows check of the tests here (cross-compiled with mingw) found a type that only failed to infer on Windows (`src/ui/tests.rs`, from Task 4); fixed.

Measured (440 Hz test tone, PulseAudio null sink recorded with `parec`, 10 ms windows, counting windows below half level):

| Moment | Silence |
|---|---|
| `b` (interface → background player) | 50 ms |
| `ytcut` again (background player → interface) | 40 ms |

No other gap or repeated audio in either recording; the song kept its place (2.10 s and 6.86 s).

`ytcut doctor`, three ways (music folder with 6 test songs, PulseAudio null output):

```
Helper programs                       # nothing installed
  yt-dlp missing  downloaded when first needed
  ffmpeg missing  downloaded when first needed
  deno   missing  downloaded when first needed
...
Nothing is wrong.                     # exit 0

Helper programs                       # all present
  yt-dlp 2026.12.12      …/ytcut/tools/yt-dlp (downloaded by ytcut)
  ffmpeg 6.1.1-3ubuntu5  /usr/bin/ffmpeg (on PATH)
  deno   2.9.9           …/ytcut/tools/deno (downloaded by ytcut)
...
Nothing is wrong.                     # exit 0

Helper programs                       # own yt-dlp and ffmpeg replaced by files that do not run
  yt-dlp broken   …/ytcut/tools/yt-dlp (does not start)
  ffmpeg broken   …/ytcut/tools/ffmpeg (does not start)
  deno   missing  downloaded when first needed
...
What is wrong
  - yt-dlp at …/yt-dlp does not start. Delete it so that ytcut downloads it again, or install yt-dlp with your package manager.
  - ffmpeg at …/ffmpeg does not start. Delete it so that ytcut downloads it again, or install ffmpeg with your package manager.
                                      # exit 1
```

Each report also lists the version and how to update it, the sound device, the settings, state, cache, helper and music folders (with the song count), the sign-in browser by name only, and whether a background player runs.

Checked live in tmux: `b` → "Still playing. Run ytcut to come back, or ytcut stop to stop."; the socket was `srw-------`; `ytcut status`, `status --json`, `next`, `pause`, `play` all answered; opening `ytcut` took over the same song at the same place and the background process was gone afterwards.

Could not test here: the Windows named pipe and its owner-only access (compiled for Windows here, but not run), macOS and Arm Linux builds (CI covers them now), and a real `yt-dlp -U` against GitHub (only with the fake yt-dlp; the update path for a real copy is the same command).

**You check:** start a song, press `b`, run `ytcut` again. The same song should still be playing, once.

## Task 8 — done

Crate:

- Cargo.toml has description, license, repository, homepage, readme, five keywords, two categories (`command-line-utilities`, `multimedia::audio`) and `rust-version = "1.89"`. 1.89 is the real minimum: `File::try_lock` and lofty 0.26 both need it, and `cargo +1.88 check` refuses with "lofty@0.26.0 requires rustc 1.89". `cargo +1.89 test --locked` passes (132 tests); CI has an `msrv` job that reads the version from Cargo.toml.
- `include` ships src (without the insta snapshots), Cargo.toml, Cargo.lock, README.md, LICENSE and CHANGELOG.md: 39 files, a 139 kB crate. The format test moved from `tests/formats.rs` into `src/native/formats.rs`, so `cargo publish --dry-run --locked` has no warning but its own "aborting upload due to dry run".
- The crate name `ytcut` is free on crates.io (checked today).
- Dependencies: rodio without recording and dither (drops rtrb, rand, rand_distr, chacha20, a second cpufeatures and getrandom), lofty without id3v2 compression, tar without xattr, and `open` removed (unused since Task 7; Rust 1.100 warns about it). Added `clap_complete` and `clap_mangen` for `ytcut completions` and the man page. `cargo tree -d` still shows bitflags 1, num-traits, syn 2, thiserror 1 and webpki-roots 0.26 twice; they come from cpal's pulseaudio, crossterm's derive_more and ureq, and none can be turned off from here.

| | Before | After |
|---|---|---|
| Crates (normal and build, Linux) | 227 | 221 (9 removed, 3 added) |
| Release binary, stripped | 9.30 MB | 9.50 MB (completions and man page) |
| Clean release build, 4 cores | 80 s | 78 s |

- cargo-binstall metadata points at the release files (`.tar.gz` everywhere, the plain `.exe` on Windows).
- README install: download, Cargo with build requirements per system (Debian/Ubuntu, Fedora, Arch, macOS, Windows), binstall, Nix with NixOS and Home Manager examples, first run. Decision: `build-essential` is listed too, because ring compiles C and a clean system has no compiler.
- Clean-container test, from nothing to the running program, with the `cargo package` output: Ubuntu 24.04 image, `apt install build-essential pkg-config libasound2-dev` (plus curl to fetch rustup), rustup 1.100.1, `cargo install --locked --path ytcut-0.4.4/` → no warnings, `ytcut --version`, `ytcut doctor`, and the interface drawn at 100×30 ("No songs in ~/Music yet … No sound device was found. You can still add songs.") and quit with `q`, exit 0. The Debian image could not be used here: deb.debian.org is not reachable from this container, Ubuntu's archive is. The Debian command is the same.

Found while doing this: the test recordings in `tests/fixtures` (except `tone.m4b`) were never committed, because `.gitignore` ignores audio files. CI would have failed on a clean checkout. `.gitignore` now keeps `tests/fixtures/*`, and they are committed.

Flake:

- `nix/package.nix` (also the base for Task 12): filtered source (Cargo files, src, tests, design `.ans` files), version from Cargo.toml, tests run in the build, completions for bash, zsh and fish and a man page from the program itself, and a wrapper with `--suffix PATH` for yt-dlp, ffmpeg-headless and deno. Checked: nixpkgs' yt-dlp already wraps ffmpeg-headless and has deno built in, and the wrapper uses the very same store paths (`ffmpeg-headless-9.0.2-bin`, `deno-2.9.8`), so nothing is added twice. ytcut needs them on its own PATH because it cuts with ffmpeg itself and would otherwise download its own copies. Closure: 751 MB, nearly all yt-dlp's Python, ffmpeg and deno.
- `flake.nix`: packages, apps, overlay, devShell, checks (package with tests, `cargo fmt --check`, `nixfmt --check`) and formatter, for x86_64-linux, aarch64-linux and aarch64-darwin. `nix build` and `nix flake check` pass here (x86_64-linux); the other two systems evaluate.
- CI runs `nix flake check` and `nix build`. `flake-update.yml` now opens a pull request instead of pushing to main.

Releases:

- `release.yml` on `v*`: versions (`scripts/check-release.sh`: tag, Cargo.toml, Cargo.lock and a dated CHANGELOG entry) → all CI checks (ci.yml is now callable) → builds for x86-64 and Arm Linux, Apple silicon macOS and x86-64 Windows → GitHub release with SHA256SUMS, build attestations and the changelog entry as notes → crates.io through trusted publishing in the `release` environment, skipped when that version is already there.
- Every third-party action is pinned to a commit hash with its version in a comment; the Rust toolchain comes from rustup on the runner, so `dtolnay/rust-toolchain` is gone.
- Dependabot: one grouped pull request per month for crates and actions; the auto-merge workflow is removed.
- `scripts/release.sh` accepts a version that is already set (0.5.0 is set on this branch), dates the changelog heading and runs `check-release.sh`.
- CHANGELOG.md written from the git history; RELEASING.md has the steps and the one-time setup.
- Also checked: `cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings` passes.

Could not test here: the workflows themselves (they run on GitHub), aarch64 and macOS Nix builds, and crates.io publishing (not done, as asked).

One-time steps for you: in RELEASING.md under "One-time setup".

**You check:** do the one-time steps, then on another machine or in a container run `cargo install ytcut`.

## Task 9 — done

Demo crate (`demo/`, its own Cargo.lock and empty `[workspace]`, `publish = false`):

- Depends on ytcut by path with `default-features = false`, ratzilla 0.3 and ratatui 0.30 with `std`. It runs the same loop as the native program: key → `Msg` → `app::update` → effects → `ui::draw`. Only the effect runner is new (`demo/src/sim.rs`), and it has no browser code, so `cargo test` in `demo/` tests it natively (9 tests).
- Library: the first 12 songs of the ui snapshot tests (invented names, one very long title, one without an artist). The native tests gained a `demo` state with these 12 songs in folder order, and a demo test checks that its first screen equals those snapshots at 60×16, 80×24, 100×30 and 200×50.
- Audio: four pieces generated in code (`demo/src/synth.rs`: electric piano with a beat, saw bass with four-on-the-floor, bells over a pad, plucked strings with a shaker), 25–33 s each and looped, shared among the songs with different offsets. Waveforms are computed from those samples. Play, pause, seek, volume, listening to a cut and the end of a song all go through Web Audio. Nothing makes a sound before the first key press or button.
- Downloads accept any link, report progress for four seconds, say "Demo: no real download. This is a sample song." and add an invented song; start and end shorten it. Cut, delete and rename work until the page is reloaded. Effects the demo cannot do say so: another music folder ("The demo has one music folder, so it stays ~/Music."), and `b` shows the shell with "In a terminal the music would keep playing in the background. A web page cannot do that, so it stopped." `q` shows the shell prompt with "Press Enter to start again."
- Browser: keys are taken only while the player has focus (Try it button or a click). `/`, space, arrows and Tab do not reach the browser; anything with Ctrl or Cmd does. `Esc` with nothing open gives focus back to the page and the page says so in a live region. On touch screens and narrow windows there is a row of buttons (Random, Play/pause, Next, Search, Add) and a 24-row grid with smaller cells, never tiny text. Drawing stops while the tab is hidden or the player is out of view. Before WebAssembly runs, or without it, the player shows a picture generated by `demo/src/bin/site.rs` from the same state as the snapshot test.

Backend: DomBackend. Each cell is a 1ch-wide `<span>` in a `<pre>` per row, so columns stay aligned with any monospace font; it is real text, so it is sharp at any pixel density, can be selected and copied, and screen readers and the page's own font work. CanvasBackend draws text onto a bitmap: it is blurry on high-density screens unless scaled by hand and nothing can be selected. WebGl2Backend (beamterm) is the fastest but builds its own glyph atlas, needs WebGL2, is larger and cannot be selected either. I compared them from how ratzilla 0.3.1 implements each, and built only the DOM one. Its known problems were fixed: rows have an explicit height (19 px, 18 px under 1100 px, 16 px on phones) a little under the glyph height, so the waveform has no stripes, and the size is measured from the container with `Viewport::Fixed`, so the grid is never wider than its box. ratzilla's own key handler does not call preventDefault, so the demo has its own listeners.

Website (`site/`): trunk builds `index.html`; a post-build step fills in, in the built page, the version, the install commands, the key list (from `keys::help`, the program's own key page) and the picture. Order: name and sentence, the demo, install (Cargo, Nix, download, with copy buttons), three steps for cutting, keys, links. JetBrains Mono 2.304 regular and bold, subset to Latin, arrows, box and block characters (40 kB together), served from our files. No third-party requests. The preview image is a screenshot of the demo playing a song.

Checked:

- From a clean clone: `trunk build --release --locked --public-url /ytcut/` and Playwright (`site/tests/demo.spec.mjs`, Chromium desktop and Pixel 7) against the production build served under `/ytcut/`: Try it gives focus, `x` plays, `/` filters, a cut appears as a 13th song, a pasted link is downloaded as a sample song, Esc gives focus back, the phone buttons work, the page without JavaScript shows the picture and install commands, and the text of the first frame at `?size=100x30` equals the native snapshot. Every test fails on a console error, an exception or a third-party request. 14 passed, 2 skipped (buttons on desktop, snapshot on phone).
- Size: 226 kB compressed in total (wasm 172 kB, JS 8 kB, CSS 2 kB, HTML 4 kB, fonts 40 kB).
- Lighthouse 12 (mobile): accessibility 100, best practices 100, SEO 100, performance 64. Performance is not part of the request; the low number is the time the simulated slow phone spends starting the WebAssembly. The picture shows meanwhile.
- Screenshots at 390, 768, 1280 and 1920 px, before and after pressing `x`. Fixed after looking: stripes between waveform rows and only 29 of 30 rows fitting (explicit row height), missing block and arrow characters in the first font subset, and "Play random" wrapping on phones (now "Random").
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (native and wasm) and `cargo test` in `demo/`.

Publishing: `.github/workflows/pages.yml` builds on release tags and manual runs and deploys with upload-pages-artifact and deploy-pages; on pull requests it builds and tests only and keeps the site as an artifact. Trunk 0.22.2 is downloaded and checked against its SHA-256; actions are pinned to commits.

Not done yet, on purpose: the old website in `docs/` (index.html, demo.js, style.css, fonts, zh/ and the images) stays until the new site has been deployed once. Steps in HANDOVER.md.

Pages setting: in the repository's Settings → Pages, set Source to "GitHub Actions" before the first run of the Website workflow (the first `v0.5.0` tag or a manual run). Until then the old site from `docs/` keeps being served.

**You check:** open the page on your phone and on your laptop, and play a song without reading any instructions.

## Task 10 — done

Diagrams: `docs/diagrams/architecture.drawio.svg` and `docs/diagrams/flow.drawio.svg`, written as uncompressed draw.io XML (one page, `html=0` labels) and exported with draw.io 32.6.10 (`drawio --no-sandbox -x -f svg --embed-diagram -u --theme light --border 24`). The intermediate `.drawio` files are deleted; the `.drawio.svg` files are the source. `docs/ARCHITECTURE.md` shows both with alt text, explains how a key becomes sound and lists the modules; the README's stale file table under "Develop" now links to it. `scripts/check-diagrams.sh` runs in CI (new `diagrams` job): valid XML, root `<svg>` with a `content` attribute holding one uncompressed mxfile page, at least one edge connected at both ends, no foreignObject, no HTML labels, and every `*.rs` name in a diagram must exist under `src/` or `demo/src/`. It was tested against a wrong file name, a missing `content`, a foreignObject and broken XML.

Plain look, as you asked: black text and lines on a white background set inside the diagram, no colours. The kit's colours (ACCENT for the core, TAIL for failures) are replaced by a heavy border around the shared core and by labelled "no", "fails" and "message" arrows in the flow. Helvetica 12 and 14 px, 10 px grid, right-angled connectors, no icons.

Inventory (what the diagrams may show):

- Core modules (no I/O, build for wasm): `src/app.rs`, `src/app/cut.rs`, `src/queue.rs`, `src/keys.rs`, `src/field.rs`, `src/text.rs`, `src/ui/` (`mod.rs` render()/draw(), `drawer.rs`, `theme.rs`, `wave.rs`).
- Native modules: `src/native/{term,cli,audio,library,peaks,downloads,cut,tools,store,control,background,update,doctor}.rs`; effects are carried out in `Outside::run`, `src/native/mod.rs:61-113`.
- Browser runner: `demo/src/web.rs`, `sim.rs`, `synth.rs`, `lib.rs`.
- Threads: terminal keys `term.rs:79`; audio `audio.rs:48`; library `library.rs:304`; peaks `peaks.rs:30`; downloads `downloads.rs:639`, one per job `downloads.rs:685`, `742`, `759`, `789`, yt-dlp stderr reader `downloads.rs:508`; control socket `control.rs:116`, one per connection `control.rs:121`; update check `update.rs:121`; background player events `cli.rs:568` and keys `cli.rs:643`.
- Channels (`mpsc`): main loop `term.rs:166`; audio `audio.rs:47`; library `library.rs:303`; peaks `peaks.rs:29`; downloads `downloads.rs:637` and job results `downloads.rs:719`; control replies `control.rs:147`; background player `cli.rs:564-565`.
- Child processes: yt-dlp `downloads.rs:281` (lookup with `--dump-json`, download with `--download-sections`), `yt-dlp -U` `tools.rs:517`, version checks `tools.rs:203`, ffmpeg for cuts `cut.rs:141`, `taskkill` on Windows `downloads.rs:393`, the background player `background.rs:21`/`44`. yt-dlp starts deno and ffmpeg itself.
- Files: settings `config_dir/config.toml` `store.rs:88`; state `state_dir/state.toml` `store.rs:184`, `215`; handover `state_dir/handover-PID.json` `term.rs:242`; waveform cache `cache_dir/peaks` `peaks.rs:72`; update stamp `cache_dir/update-check` `update.rs:120`; single-instance lock `data_dir/ytcut.lock` `cli.rs:409`; download temp `.ytcut-tmp` in the music folder `downloads.rs:25`; cut temp `.ytcut-cut-PID-N.ext` `cut.rs:224`; music folder default `~/Music` `store.rs:47`; helpers in the data folder (`tools.rs`).
- Local socket: `runtime_dir/ytcut.sock`, or the named pipe `ytcut-USER` on Windows, `control.rs:35`, `40`.
- Network: YouTube through yt-dlp only; GitHub downloads `tools.rs:37-39` (yt-dlp, FFmpeg-Builds, deno); release check against `github.com/khoryz666/ytcut/releases` `update.rs:14`.

Three actions traced:

- `x`: terminal thread sends `Msg::Key` → `term.rs` main loop → `update()` → `Action::Random` (`app.rs:904`) → `App::random` asks `queue.rs:289` → `Effect::Play` (`app.rs:709`) → `Outside::run` → `audio.rs` thread → rodio → sound device; `Started`/position come back as `Msg`, then `render()`.
- Add: `a`, paste → `Effect::LookUpLink` → downloads thread runs yt-dlp `--dump-json` → title and length as `Msg` → form with start and end checked in `add_key` (`app.rs:1068`) → `Effect::StartDownload` → tools found or fetched from GitHub → yt-dlp download into `.ytcut-tmp`, progress lines read → tags, cover and move into the music folder → library sees the new file. Every failure is a message on the form or in the list.
- `b`, then `ytcut`: `Effect::Detach` (`app.rs:969`) → state and handover file saved (`term.rs:222-242`) → `background.rs` starts `ytcut play --handover FILE` → it answers JSON lines on the socket. The next `ytcut` calls `control::take_over` (`term.rs:143`), gets song, place and queue, plays on, and tells the background player to stop.

Where AGENTS.md and the code differ (I drew the code): the core is not only `app`, `queue` and `ui` but also `keys.rs`, `field.rs`, `text.rs` and `app/cut.rs`; `ui` has `draw()` as well as `render()`; the lines about `docs/demo.js` and hand-written `site/` files are out of date since Task 9. The README's file table under "Develop" named files that no longer exist (`ui/render.rs`, `player.rs`, `config.rs`); it is replaced by the link. AGENTS.md is fixed in Task 11.

Surprises: the library thread polls and watches the folder rather than scanning once; `ytcut play` runs its own copy of the app loop in `cli.rs`, so the background player is the same core without a screen; yt-dlp downloads into a hidden `.ytcut-tmp` folder inside the music folder, so a crash can leave files there (they are cleaned at the next start).

Checked: both files rendered to PNG and looked at after every change (clipped text, overlaps, arrows through boxes fixed); the exported SVGs re-opened with draw.io and exported again give pixel-identical pictures; GitHub-style dark page shows the white background; the three actions traced through the finished diagrams. The flow has 27 boxes, a little over "about 25", because each failure ends in its own message box.

**You check:** open both files on GitHub, then in app.diagrams.net. Move a box, save, and confirm that the picture changes too.

## Task 11 — done

Inspected the release build in tmux (every key in every view, sizes from 40x10 to 300x80, NO_COLOR, TERM=linux, broken and deleted files, a deleted folder, 5,000 songs, kill -9, two copies, the sound server going away, the background player) and read the README, `--help`, the website and the error messages. The findings are in INSPECTION.md, kept as you asked: nine are fixed, worst first, each behaviour fix with a test that failed before it (`an_added_song_plays_next_also_after_going_back`, `going_back_does_not_list_a_song_twice`, `a_folder_removed_while_watched_empties_the_list`, `a_kept_search_shows_how_many_songs_it_shows`, `readme_quick_commands_parse`); five small ones are listed and left. After the fixes I repeated the install from a clean clone and the key run in tmux.

Could not test here: a clean Debian container (its package mirrors are not reachable), downloads from YouTube (not reachable), a folder without read permission (root), ssh and real sound. Listed in INSPECTION.md.

**You check:** read INSPECTION.md, then listen to a few songs with headphones and try `e` after `p`.

## Task 12 — done (prepared, nothing submitted)

`nix/nixpkgs/package.nix` is the file for `pkgs/by-name/yt/ytcut/package.nix`, and `nix/nixpkgs/README.md` explains every line and the questions reviewers may ask. The manual steps are in HANDOVER.md.

- No `ytcut` exists in that nixpkgs tree. Open pull requests could not be searched here (GitHub's API is not reachable); search https://github.com/NixOS/nixpkgs/pulls?q=ytcut before submitting.
- Built against that nixpkgs with this branch's files standing in for the `v0.5.0` tag: vendoring (`cargoHash` computed from the real Cargo.lock), the build, 138 tests, completions and man page, the wrapper, and `versionCheckHook` printing `ytcut 0.5.0` all passed. `ytcut doctor` from the result finds yt-dlp and deno from nixpkgs on PATH. `nixfmt` 1.5.0 changed nothing.
- `hash` is empty, because the tag will point at the release commit; `nix-update ytcut --version 0.5.0` fills it in after the release.
- Not run here: `nixpkgs-review` (it needs a full nixpkgs checkout and builds every package that changes) and the update script against an older version (GitHub's source archives cannot be downloaded from this machine). Both are steps in HANDOVER.md.

**You check:** read `nix/nixpkgs/README.md` and explain each line of `package.nix` without it.

## Final checks — done

From a clean clone, every check in AGENTS.md passes, and so do the demo's checks, the website build and its Playwright tests (14 passed, 2 skipped on purpose). `nix flake check` first failed: the README test from Task 11 reads README.md, which the flake's source filter left out. The filter now includes README.md, and `nix flake check` passes (138 tests). Not tested here, and listed in HANDOVER.md: a clean Debian container, YouTube downloads, real sound over ssh, macOS, Windows and Arm.
