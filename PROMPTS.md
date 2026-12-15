# ytcut: prompts to finish the product

How to use this file:

1. To let the agent do everything in one go, use `START.md` instead. This file is for going step by step.
2. Give your agent one prompt at a time, in order, each in a fresh session. Paste everything inside the block.
3. Look at the result yourself before starting the next one. Each prompt ends with a "You check" line for that.

| # | Prompt | Result |
|---|---|---|
| 1 | Repair the release and the worst bugs | v0.4.5 can be released |
| 2 | Separate the app from its I/O | same program, testable, able to run in a browser |
| 3 | Playback and random play | the player behaves like a player |
| 4 | Interface | the new look and keys |
| 5 | Download and slice | links work the first time |
| 6 | Cut by ear (optional) | mark a cut on the waveform |
| 7 | Tools, updates and background play | no surprises on any install method |
| 8 | crates.io and Nix flake | `cargo install ytcut`, one-command releases |
| 9 | Live demo on GitHub Pages | the real interface in the browser |
| 10 | Flow and architecture diagrams | two editable `.drawio.svg` files that match the code |
| 11 | Final inspection | a list of what is still wrong, then fixed |
| 12 | nixpkgs | a package file for you to review and submit |

Line references are to commit `404869f` (v0.4.4).

---

## Prompt 1: Repair the release and the worst bugs

````text
Read AGENTS.md first. This task repairs what is broken today, with small changes. Do not redesign the interface or restructure the code; later tasks do that.

A. The release pipeline is broken

The v0.4.4 tag exists, but its release has no binaries. Cargo.toml says 0.4.4 while Cargo.lock still says ytcut 0.4.3, so `cargo build --release --locked` in release.yml fails. The cause is auto-release.yml: it edits Cargo.toml and flake.nix but never Cargo.lock.

1. Confirm this with `cargo check --locked`.
2. Update Cargo.lock. Four locked packages have been yanked from crates.io (serde, serde_core, serde_derive, pin-project-lite); move to versions that are not yanked.
3. Delete .github/workflows/auto-release.yml. It publishes a release every month with no person involved, which is not acceptable once releases go to crates.io, where a version can never be replaced.
4. Add scripts/release.sh <version>. It must:
   - refuse to run with uncommitted changes, off the main branch, or behind origin
   - refuse if the version is not greater than the current one, or the tag exists
   - set the version in Cargo.toml and refresh Cargo.lock with `cargo check`
   - run fmt, clippy, tests and `cargo publish --dry-run --locked`
   - commit and tag, then print the exact push command instead of running it
5. Make flake.nix read its version from Cargo.toml with `lib.importTOML`, so the version exists in one place.
6. Add `--locked` to the clippy and test steps in ci.yml, so a stale lock file fails on the pull request instead of at release time.
7. In release.yml, stop with a clear message if the tag and the Cargo.toml version differ.

B. The project has no licence

Without one, nobody may legally redistribute ytcut, and neither crates.io nor nixpkgs will accept it. Add LICENSE with the MIT licence text (copyright holder: Khor Yu Zhuang, 2026) and `license = "MIT"` in Cargo.toml.

C. Bugs confirmed by running v0.4.4

Reproduce each one first. Where the logic can be tested, write a failing test and then fix it.

1. Command palette: pressing `/`, moving to an item with the arrow keys and pressing Enter closes the palette and does nothing, because handle_command_key runs the typed text (empty) instead of the highlighted item. Typing part of a command, such as `/sea`, and pressing Enter reports "Unknown command" although /search is highlighted. Enter must run the highlighted item.
2. Settings, library folder: while editing the path, the keys j, k, h, l and q act as shortcuts. Typing "/jkl" leaves edit mode and loses the text. Editing must take priority over shortcuts.
3. After one failed download, its error stays in the status bar for the rest of the session and hides every later message. Errors must expire or be replaced by newer messages like any other.
4. `ytcut play file` never ends: tick() wraps to the first song, so the loop's exit condition is never reached. Without --repeat, stop after the last song and exit with code 0.
5. Help is cut off on a 100x28 terminal and cannot be scrolled, so the Commands section is unreachable. Make it scroll.
6. Esc in the main view quits immediately. Make Esc clear an active search and otherwise do nothing. `q` quits.
7. .opus files are listed in the library but fail with "The format of the data has not been recognized". Until decoding works, do not list formats that cannot be played.
8. A mistyped /dir path is silently created and saved as the library folder. Reject a folder that does not exist and say so.

D. Problems found by reading the code; confirm, then fix

1. `ytcut add` calls downloads::clean_temp(), which deletes the shared .ytcut-tmp folder. Running it while the interface is downloading destroys that download. Give every download its own temporary folder, and at startup only remove folders whose owner is gone.
2. If the interface panics, the terminal is left in raw mode on the alternate screen. Add a panic hook that restores the terminal before printing the error.
3. background::stop() kills whatever process ID is in ytcut.pid. After a crash or reboot that number can belong to an unrelated program. Have the background player hold a file lock while alive, and only signal the process if the lock is held.
4. tools.rs stops compilation on anything except x86-64 Linux and Windows, but flake.nix offers aarch64-linux. Remove aarch64-linux from the flake for now; task 7 adds it back properly.

E. Website and documentation

ytcut currently asks for `bestaudio`, which on YouTube is normally Opus, and converts it to AAC. Until task 5 is done, do not claim anywhere that slicing avoids conversion or keeps the original quality. The website in docs/ has already been corrected. README.md describes the automatic monthly releases and automatic merging; bring that section in line with what A changed.

The website links to the v0.4.3 files, because v0.4.4 has none. Change the two links in docs/index.html to https://github.com/khoryz666/ytcut/releases/latest/download/<file name>, in a separate commit that I push only after the v0.4.5 release exists. The preview note names version 0.4.3 as well; update it there too.

Done when
- all checks in AGENTS.md pass (except the wasm check) and `cargo build --release --locked` succeeds
- every item in C and D has a test or a tmux capture showing the new behaviour
- scripts/release.sh 0.4.5 has been tried on a throwaway clone, including its refusals, and then run in the real repository, leaving a local commit and tag
Do not push. Print the push command for me to run.
````

**You check:** press `/`, arrow down to Settings, press Enter. Then run the push command and confirm the v0.4.5 release has two files attached.

---

## Prompt 2: Separate the app from its I/O

````text
Read AGENTS.md first, especially "Architecture". This is a restructuring task: users should notice no difference. It makes the interface testable, and lets the same code run in a browser for the website demo.

Today AppUi in src/ui/mod.rs holds interface state, an audio player, threads, file access and key handling together, and src/main.rs holds a second playback loop.

Target

1. A library and a binary in one package. Cargo features:
   default = ["native"]
   native = everything that needs an operating system: rodio, cpal, crossterm, ureq, clap, dirs, archives, libc
   The binary has `required-features = ["native"]`.
2. `app.rs`:
   - `App`: all interface state as plain data, including what is playing, position, duration, volume, download jobs and notices
   - `Msg`: everything that can happen, for example Key, Tick { now }, Resize, LibraryLoaded, PlaybackPosition, TrackEnded, DownloadProgress, DownloadFinished
   - `Effect`: everything the app asks the outside to do, for example Play { path, from }, Pause, Seek, SetVolume, ScanLibrary, StartDownload, DeleteFile, SaveConfig, Quit
   - `fn update(app: &mut App, msg: Msg) -> Vec<Effect>`
3. `queue.rs`: the order of songs, shuffle, repeat and history, with no audio types. Move the existing behaviour as it is; task 3 redesigns it.
4. `ui/`: `pub fn render(app: &App, frame: &mut Frame)`.
5. `native/`: runs effects and sends messages back over one `std::sync::mpsc` channel. The terminal loop waits on events and the channel, and redraws when something changed or the playback position moved. No async runtime.
6. `ytcut play` and the interface share one playback engine. Delete the duplicate loop in main.rs.

Use our own small `Key` type in `app`, with a conversion from crossterm in `native`. The browser library has its own key type, so `app` must not mention crossterm.

Known traps (I tested these)

- Use ratatui 0.30; the browser library, ratzilla 0.3, requires it. In the shared part, use `default-features = false` with the `std` feature on, plus the widgets you use. Without `std` the crate compiles for wasm but fails at link time with "undefined symbol: _critical_section_1_0_acquire".
- `rebuild_order` seeds its shuffle from SystemTime::now(), which panics on wasm. The seed must come in from outside.
- The `pulseaudio` feature of cpal is for Linux; enable it only for that target.

Tests to add

- `update()` tests that send keys and check state and effects: moving, searching, opening and closing every overlay, typing the letters j k h l q into every text field.
- Snapshot tests of `render()` using ratatui's TestBackend at 60x16, 80x24, 100x30 and 200x50, for: empty library, 5 songs, 500 songs, playing, paused, downloading, failed download, no audio device, and very long titles. Use the `insta` crate as a dev-dependency.
- A CI job that runs the wasm check from AGENTS.md.

Work in steps that each compile and pass tests, with a commit per step. If you find a bug while moving code, note it in your report and keep the behaviour, unless it is a crash.

Done when
- all four checks in AGENTS.md pass
- `grep -rE "crossterm|rodio|std::(fs|thread|process|net)|Instant::now|SystemTime" src/app.rs src/queue.rs src/ui` prints nothing
- you have used the program in tmux (play, search, settings, add dialog) and it behaves as before
````

**You check:** use it for two minutes. Nothing should feel different.

---

## Prompt 3: Playback and random play

````text
Read AGENTS.md first. This task makes ytcut behave like a music player. Work in `app.rs`, `queue.rs` and `native/`. Change the interface only as far as needed to reach the new behaviour; task 4 does the visual work.

What is wrong now

- Enter adds only the selected song to the queue. When it ends, the "queue of one" starts again, so the same song repeats forever.
- Shuffle reorders only songs that were added to the queue by hand. There is no way to say "play my library at random".
- Turning shuffle on rebuilds the order but keeps the old position number, so the song marked as playing can become a different one.
- The interface has no seeking, and volume is only in settings.

Behaviour to build

Playing
1. Enter plays the selected song and continues through the list as currently shown, including an active search, starting from that song.
2. `x` plays random: shuffle the whole library and start immediately. It works whether or not something is playing, and ignores an active search. On a fresh start, `ytcut` then `x` must produce music in two key presses.
3. `ytcut play --shuffle` does the same from the shell.

Shuffle
4. Every song plays once before any song repeats. When the round ends with repeat set to all, reshuffle and make sure the first song of the new round is not the last one played.
5. Turning shuffle on keeps the current song playing and shuffles what comes after it. Turning it off keeps the current song and continues in list order from there.
6. `p` goes back through the songs actually played, also under shuffle. If more than 3 seconds into a song, it restarts that song instead.
7. Use a proper uniform shuffle (Fisher-Yates) with a seed passed in. Do not use the low bits of a linear congruential generator as the current code does.

Queue
8. `e` plays the selected song next. Several in a row play in the order they were added. They are not shuffled.
9. The queue view shows the real upcoming order. Enter jumps, `d` removes. Removing the playing song moves to the next one.

Ending
10. Repeat has three states: off, all, one. Default is all. With off, playback stops after the last song, and space starts again from the beginning.
11. `n` always moves on, even when repeating one song.

Controls
12. Left and right seek 5 s, 30 s with Shift, clamped to the song. Seeking past the end goes to the next song.
13. `-` and `+` change volume by 5 points. Use a perceptual curve (amplitude = level squared), so that 50% sounds about half as loud. Save the volume shortly after the last change, not on every key press.
14. Shuffle, repeat, volume, current song and position survive a restart. The program opens paused at that song. Store this in the state directory (`~/.local/state/ytcut` on Linux), not in config.toml.

When things go wrong
15. A file that is missing or cannot be decoded is skipped with a message naming it. If every file fails, stop with one message; never loop.
16. If the audio device disappears, such as Bluetooth headphones switching off, pause and keep the position. space tries to reopen the default device. If there is no device at startup, the program still opens, explains, and lets the user browse and download.

Formats
17. .opus files do not play because the decoder in use does not support Opus. Find the best maintained way to decode them that does not break the Nix build, the Windows build or `cargo install`. Compare the options in your report. If none is good enough, keep them out of the library and say so in the README.

Tests
- `queue.rs`: property tests over random sequences of play, next, previous, toggle shuffle, add and remove. At every step the current song is the one playing, and no song repeats within a round.
- `update()` tests for each numbered item where they apply, using a fake clock.
- One integration test per supported format that decodes a one-second generated file and seeks in it.

Done when all checks pass and you have shown in tmux: start, `x`, `n` three times, `p` twice, shuffle off, quit, reopen. Include the captures.
````

**You check:** open it, press `x`, close your eyes for ten minutes. It should keep playing different songs.

---

## Prompt 4: Interface

````text
Read AGENTS.md first, then look at every screen in design/. "Interface design" in AGENTS.md is the specification: layout, the drawer, colours, sizes, keys and text rules. Read design/README.md first: each finished screen is there as .png, .txt and .ans. Build them, and add snapshot tests with the same content at the same sizes that compare text and colours with the .ans files. Where the specification is silent, choose the quieter option.

What is wrong now

- Two bordered panes, a bordered player bar and bordered popups, all inside each other. On 60x16 only three songs fit.
- A blank line after every song and wrapped titles waste half the screen.
- Text width is counted in characters, so titles with wide characters or emoji are wrapped at the wrong place and clipped.
- File names are shown raw, with extensions and video IDs.
- Secondary text has a contrast of 3.3:1, which is hard to read.
- The palette is the widely used Tokyo Night set, and the block progress bar is the stock one. It looks like every other terminal program.

Build

1. Song list: one row per song with title, artist and length, following AGENTS.md. Read tags and length on a worker thread and fill them in as they arrive, without moving the selection or reordering rows. Use a maintained tag reader such as `lofty`. With 5,000 files the list must be usable within 200 ms of starting.
2. Waveform progress:
   - Decode the song on a worker thread, reduce it to 1,000 peak values, and cache those in the cache directory, keyed by path, size and modification time. Limit the cache to 50 MB.
   - Draw it three rows tall (one row in small windows) using ▁▂▃▄▅▆▇█, resampled to the available width, normalised per song. Played part in ACCENT, the rest in WAVE.
   - Until the peaks are ready, draw a flat line of ▁ that still shows progress. Do not animate a placeholder.
   - For songs over 20 minutes, sample sparsely so that the work stays under two seconds.
3. Now-playing area: title, artist, waveform, elapsed time, length and the next song. Show shuffle and repeat as words, and only when they differ from the default.
4. Search: `/` opens a one-line field at the bottom and filters while typing, ignoring case and accents, matching title, artist and file name. Enter keeps the filter and returns to the list. Esc clears it. Show "12 of 142".
5. Queue: `Tab` shows upcoming songs on the right when there are at least 110 columns, otherwise in place of the list.
6. The command palette goes away. With one key per action and the `?` page it has no job. Move what only it could do: folder to settings, refresh to F5 plus automatic refresh when the folder changes, update handled in task 7.
7. Help: `?` shows every key, grouped, in two columns when there is room, scrolling when there is not. Generate it from the same table that handles the keys, so that the two cannot differ.
8. Settings, rename and delete: as in design/settings, design/rename and design/delete.
9. Notices take the place of the hints in the last line, as in design/failed. Information disappears after 4 seconds, errors after 10 or on the next key. New notices replace old ones.
10. Text fields: one shared component with a visible cursor, left, right, Home, End, Delete, Ctrl+U, Ctrl+W and bracketed paste. A pasted URL must arrive as one edit, not 80 redraws.
11. Empty library: say which folder was searched and the two things to do next: `a` to add a song, `,` to change the folder.
12. Mouse: click to select, double-click to play, click on the waveform to seek, wheel to scroll. Everything must also work without a mouse.

Performance: no redraw when nothing changed. Under 1% CPU while paused and under 3% while playing on a normal laptop. Measure it and report the numbers.

Judge it like a designer

After it works, capture all snapshot states at all four sizes and look at each one. Render at least three of them to real images with colours, because text captures do not show colour. Then write down the five weakest things you see and fix them. Typical ones: misaligned columns, hints that do not match the current overlay, a selection that is invisible while an overlay is open, uneven margins, an overlay that jumps in size while typing.

Done when all checks pass, snapshots are updated and reviewed one by one, and the report contains before and after captures at 100x30 and 60x16.
````

**You check:** open it at your usual window size, then shrink the window slowly. Nothing should wrap, overlap or disappear halfway.

---

## Prompt 5: Download and slice

````text
Read AGENTS.md first. This task makes adding a song dependable. The flow is: press `a`, paste a link, optionally set start and end, press Enter, keep using the player.

What is wrong now

- The first run downloads about 200 MB of tools on the main thread before the interface appears, printing raw URLs. If that fails, the interface only ever says "Tools are not ready yet."
- `-f bestaudio/best -x --audio-format m4a` downloads Opus and converts it to AAC, which costs quality and time.
- The dialog shows nothing about the link before downloading, so a wrong link or a wrong time is discovered afterwards.
- With several downloads running, only one is visible, and none can be cancelled.
- Finding the saved file falls back to comparing folder listings, which picks the wrong file when two downloads finish together.

Build

1. Start instantly. Look up tools only when the first download is requested. If something has to be fetched, show it as in design/helpers, with name, size and progress, and continue with the requested song automatically. Music can play meanwhile.
2. When the link field contains a valid link, look up title, channel, length and video ID in the background and show them. Use one `--dump-json` call. Fill the title and artist fields with suggestions that can be edited. If the lookup is slow, Enter must still work without waiting for it.
3. Slice: start and end accept 90, 1:30, 1:02:03.5 and empty. Show the resulting length live ("keeps 1:12 of 4:03"). Check on the field, in words: end before start, start beyond the song. For end beyond the song, use the song's end.
4. Links: accept youtube.com, youtu.be, music.youtube.com and shorts. Use a `t=` value in the link as the suggested start. For a playlist link, download the one video and say so. For a link containing only a playlist, say playlists are not supported.
5. Quality: prefer an existing AAC stream and copy it, for example `-f "ba[ext=m4a]/ba"`, converting only when there is none. Verify with ffprobe that codec and bitrate are unchanged for an AAC source, also when slicing. Measure how exact a slice without conversion is, and write the number in the README.
6. Write title and artist tags, and the source URL as a comment. Embed the thumbnail as cover art if it needs no extra tool.
7. File names: "Artist - Title.m4a", or "Title.m4a" without an artist; slices add " (1.30-2.42)". If the name exists, append " 2", and never overwrite. Use the video ID stored in the comment tag to notice "already in your library", and offer to play it.
8. Jobs: at most two at a time, the others wait. Show a compact line per job above the player while any is active. `Esc` in the dialog closes it without stopping anything. Provide a way to cancel a job, which ends the process and its children and removes its temporary files. Quitting during a download asks once.
9. Take the file path only from yt-dlp's own `after_move` output. Remove the folder comparison.
10. When a song finishes, show "Added Resonance. Enter plays it." and select it only if the user has not moved since.
11. Errors: map the common yt-dlp failures to a sentence and a next step: private, removed, blocked in your country, age-restricted, "confirm you're not a bot", no network, disk full, outdated yt-dlp. Anything else shows yt-dlp's own reason, with the full log saved to a file whose path is shown. Retry network errors twice.
12. Cookies: do not read browser cookies by default. Try without them first. If YouTube asks for a sign-in, explain that ytcut can use the cookies of an installed browser, and do it only after the user agrees. Remember the answer. Include Firefox.
13. `ytcut add URL --start --end --name` uses the same code: progress on a terminal, plain lines when piped, errors on stderr, non-zero exit code on failure.

Tests: a fake yt-dlp script covering success, slow progress, each error in item 11, output with non-ASCII titles, two downloads finishing together, and cancelling. One opt-in test against a real link, `#[ignore]` by default.

Done when all checks pass, and you have run a real download and a real slice if the network allows it. If it does not, say so plainly and give me the two commands to run.
````

**You check:** paste a real link, keep 0:30 to 1:00, press Enter, and listen to the start and end of the result.

---

## Prompt 6 (optional): Cut by ear

This one is an addition to what you asked for. Today you need to know the times before downloading. With this you listen, mark, and save. Skip it if slicing at download time is enough.

````text
Read AGENTS.md first. Add cutting for songs already in the library, using the waveform from task 4. It is the feature the program is named after, so it should feel better than typing times.

`c` on a song opens the cut view in the drawer, as in design/cut, and design/small_cut for small windows.

1. Playback starts in this view at the current position, or at the beginning. `i` and `o` set start and end at the moment they are pressed. The marker set last is active; left and right move it, and `Tab` switches marker.
2. Moving a marker plays a short preview: from the start marker onwards, or the last 1.5 seconds before the end marker. Moving again restarts the preview; previews never overlap.
3. `space` plays the selection from start to end and stops.
4. `z` zooms the waveform to the area around the active marker, so that 0.1 s steps are visible. `z` again zooms out.
5. `Enter` saves a new file named "… (0.27-2.42)". The original is never changed. Tags and cover art are kept.
6. Cut without conversion where the format allows it. If conversion is needed, say so before saving.
7. Start cannot pass end. The shortest cut is one second. Esc leaves without saving and returns to whatever was playing before.
8. After saving: "Saved Low Tide Radio (0.27-2.42). Enter plays it."

Also provide `ytcut cut <file> --start --end [--name]`.

Use ffmpeg, found the same way as for downloads. If it is missing, offer to fetch it.

Tests: `update()` tests for markers, limits and previews; snapshots at 60x16 and 100x30; an integration test that cuts a generated file made of one-second tones and checks, by decoding the result, that the right tones remain.

Done when all checks pass, and you report the measured difference between requested and actual cut positions for m4a, mp3, flac and ogg.
````

**You check:** cut the chorus out of a song you know well, using only your ears.

---

## Prompt 7: Tools, updates and background play

````text
Read AGENTS.md first. This task covers what happens around the interface: the helper programs, updates, and keeping music playing after leaving.

A. Updates belong to the package manager

ytcut replaces its own binary at startup. With cargo this makes cargo's records wrong. With Nix it cannot work, because the store is read-only. The replacement is also installed without checking a checksum. Since ytcut will be distributed through cargo and Nix:

1. Remove self-replacement: src/update.rs apart from the version check, the self-replace dependency, `autoupdate` in settings, and the `ytcut update [VERSION]` behaviour.
2. Check for a new version at most once a day, in the background, with a 3-second timeout and no message on failure. If there is one, show a single quiet notice with the command for this installation:
   - path under ~/.cargo/bin: cargo install ytcut
   - path under /nix/store: no check and no notice at all
   - otherwise: the releases page
3. `check_updates = false` in config.toml turns it off. Document that this check contacts GitHub.
4. An old config.toml containing `autoupdate` must still load.

B. Helper programs

5. For yt-dlp, ffmpeg and deno, use the copy on PATH first, then the one ytcut downloaded. Currently yt-dlp is always downloaded, even when the system has it. On NixOS the downloaded binary does not start without nix-ld, so PATH must win.
6. Check that a program really starts (`--version`) before relying on it. If the downloaded one cannot run on this system, say how to install it there. Detect NixOS and name the packages.
7. Never run `yt-dlp -U` on a copy ytcut did not download. Update ytcut's own copy at most once a day, before a download, and after a failure that looks like an outdated version, then retry that download once. If the copy on PATH is the outdated one, say so.
8. Replace the compile_error! for other platforms with a runtime answer: offer downloads where official builds exist, otherwise explain which packages to install. ytcut must compile and play music on x86-64 and aarch64 Linux, Windows, and macOS.
9. Keep verifying checksums. Download to a temporary file, verify, then rename. An interrupted download must leave nothing that looks finished.
10. `ytcut doctor` prints versions, paths and where each tool came from, the audio device, the folders in use, and what is wrong with how to fix it. It must not print cookies or tokens.

C. Background play

Today the background player is a separate process that the interface does not know about. Opening ytcut again plays a second song on top of it.

11. `b` leaves the interface and the music continues without a gap longer than half a second: same song, position, queue, shuffle, repeat and volume.
12. Opening `ytcut` while music plays in the background takes it over in the same way, so there is one player from the user's point of view.
13. `ytcut stop` stops it. `ytcut status` prints the current song and times; with `--json` it prints JSON for status bars.
14. `ytcut next`, `ytcut pause` and `ytcut play` control it from the shell, so that they can be bound to keys in a window manager.
15. Use a small local socket on Unix and a named pipe on Windows, readable only by the current user, with one JSON message per line. Use it also as the proof that a player is alive, instead of the process ID file. Clean up a stale socket after a crash.
16. If this needs more than about 500 lines, stop and show me the plan first.

Tests: which tool is chosen, with fake programs on a temporary PATH; a stale socket; handover in both directions; an old config file.

Done when all checks pass, plus the same checks on Windows and macOS in CI. Run `ytcut doctor` with the tools missing, present, and present but broken, and include the three outputs.
````

**You check:** start a song, press `b`, run `ytcut` again. The same song should still be playing, once.

---

## Prompt 8: crates.io and Nix flake

````text
Read AGENTS.md first. Goal: `cargo install ytcut` and `nix run github:khoryz666/ytcut` work on a clean machine, and a release is one command plus one push.

A. Crate

1. Cargo.toml: description, license, repository, homepage, readme, keywords (at most 5), categories (valid crates.io slugs), and rust-version. Find the real minimum: the code uses File::try_lock, which needs Rust 1.89. Check it in CI with exactly that version.
2. `include` only what is needed to build: src, Cargo.toml, Cargo.lock, README.md, LICENSE, CHANGELOG.md. Check with `cargo package --list`.
3. Trim dependencies: remove what earlier tasks made unused, look for duplicates with `cargo tree -d`, and turn off default features that are not needed. Report the dependency count, the binary size and the clean build time before and after.
4. Add cargo-binstall metadata that points to the release files.
5. The README install section must list build requirements before the command: on Debian and Ubuntu `libasound2-dev pkg-config`, with Fedora and Arch equivalents. Test the Debian instructions in a clean container, from nothing to a running program.

B. Flake

6. Package: filtered source, version from Cargo.toml, a wrapper that adds yt-dlp, ffmpeg and deno to PATH with `--suffix` so that the user's own newer versions win, and shell completions and a man page generated with clap_complete and clap_mangen. Check whether nixpkgs' yt-dlp already brings ffmpeg and deno, and do not add them twice.
7. Provide packages, apps, an overlay, a devShell, checks and a formatter, for x86_64-linux, aarch64-linux and aarch64-darwin. Show in the README how to add it to a NixOS or Home Manager configuration.
8. `nix flake check` and `nix build` run in CI.

C. Releases

9. release.yml on a `v*` tag, in this order, each step depending on the one before:
   a. check that tag, Cargo.toml and Cargo.lock agree and that CHANGELOG.md has an entry
   b. full checks
   c. build for x86-64 and aarch64 Linux, x86-64 Windows and aarch64 macOS
   d. create the GitHub release with the files, a SHA256SUMS file and GitHub build attestations
   e. publish to crates.io
   Publishing is last because a crates.io version can never be replaced.
10. Publish with crates.io trusted publishing: `permissions: id-token: write`, the `rust-lang/crates-io-auth-action@v1` step, and its token passed as CARGO_REGISTRY_TOKEN, inside a GitHub environment named `release`. No stored token. crates.io requires the first version to be published by hand, so make step e skip cleanly when that version already exists.
11. Pin third-party actions to commit hashes and let Dependabot update them.
12. Dependabot: keep the pull requests and remove automatic merging. A merged update would otherwise reach users without anyone looking at it. Group monthly updates into one pull request.
13. CHANGELOG.md in "Keep a Changelog" form, filled in from the git history in words users understand.
14. RELEASING.md, at most one page: the exact steps for every release, and the one-time setup.

Done when `cargo publish --dry-run --locked` has no warnings, `nix flake check` passes, and a container install from `cargo package` output works. Do not publish. Give me the one-time steps as a numbered list: crates.io login, first publish, trusted publisher settings, GitHub environment.
````

**You check:** do the one-time steps, then on another machine or in a container run `cargo install ytcut`.

---

## Prompt 9: Live demo on GitHub Pages

````text
Read AGENTS.md first. Put the real ytcut interface on the website as a working demo: the same `app` and `ui` code, compiled to WebAssembly, with simulated files, downloads and audio around it. When the program changes, the demo changes with it. The current website in docs/ has a playable preview written in JavaScript (docs/demo.js). It shows the intended behaviour, look and page layout, and is a good reference, but it is a second version of the interface and will drift. Replace it.

A. Demo crate in demo/

1. Its own package and Cargo.lock, excluded from the main one and not published. It depends on ytcut by path with `default-features = false`, and on ratzilla 0.3.
2. The same loop as the native program: key to Msg, update(), run the effects, render(). Only the effect runner is new:
   - Library: 12 invented songs with invented artists, including a very long title and one without an artist. No real artists or real song names.
   - Audio: real sound through Web Audio. Generate three or four short pieces in code, each recognisably different, and share them among the songs. Waveforms are computed from that audio. Volume, seek and pause really work.
   - Downloads: any link is accepted, progress runs for a few seconds, and an invented song is added. Start and end really shorten it. The notice says: "Demo: no real download. This is a sample song."
   - Delete and rename work until the page is reloaded.
3. Any effect the demo cannot perform produces an honest notice. No key may do nothing.

Known facts (I built a small version of this and ran it in Chromium)
- ytcut's panel, theme and progress bar code compiled for wasm and displayed correctly with ratatui 0.30 and ratzilla 0.3.1. The file was 436 KB, or 138 KB compressed.
- ratatui needs its `std` feature, otherwise linking fails.
- With DomBackend, keys arrive only after the terminal element has focus (#grid, tabindex 0). Give it focus on click and through a visible "Try it" button.
- With DomBackend, the default line height left dark stripes between rows, and the grid was wider than its container. Set line-height and cell height explicitly, and derive columns and rows from the container with measured cell sizes.
- Compare DomBackend, CanvasBackend and WebGl2Backend for aligned columns, for sharpness on high-density screens and for text selection. Choose one and explain why.

Browser behaviour
4. While focused, stop the browser from using the demo's keys: `/`, space, arrows, Tab. Leave browser shortcuts with Ctrl or Cmd alone. `Esc` with nothing open gives the focus back to the page, and the page says so, so that keyboard users are never trapped.
5. No sound before the visitor presses something.
6. `q` shows a shell prompt with "Press Enter to start again".
7. On phones, show a row of buttons under the demo: play random, pause, next, search, add. Use a smaller grid rather than tiny text.
8. Before WebAssembly loads, or without it, show a static picture of the interface generated from the snapshot tests, not drawn by hand.
9. Pause drawing when the tab is hidden or the demo is scrolled out of view.

B. Website in site/

10. Single page, in this order: name and one sentence; the demo, large, as the first thing on the screen; install commands with copy buttons for cargo, Nix and direct download; how slicing works in three short steps; the key list, generated from the program's key table; links. Nothing else.
11. Use the colours and the logo from AGENTS.md, and keep the look of the current page: ACCENT as the page colour, BG for text and for the player. Use one good monospace typeface, served from our own files, for everything. Left-aligned. No feature cards with icons, gradients, glow, fake window buttons, badges or testimonials. Remove the "Your music stays yours" section.
12. English only, one page.
13. Version number and install commands are filled in at build time from Cargo.toml.
14. A title, description and social preview image, made from a real rendering. At least 95 in Lighthouse for accessibility and best practices. Under 600 KB compressed in total, fonts included. No third-party requests and no tracking.

C. Publishing

15. .github/workflows/pages.yml builds the demo with trunk and deploys with actions/upload-pages-artifact and actions/deploy-pages. Pages from a branch can only serve the root or /docs, so the build needs the Actions source. The site lives under /ytcut/, so all paths must work there: use trunk's --public-url.
16. Deploy from release tags, so that the demo matches the version people can install, and allow a manual run. On pull requests build only, and keep the result as a file.
17. Remove the website files from docs/ only after the new site has been deployed. Keep the docs/ folder itself for documentation.
18. Tests with Playwright, using the production build under /ytcut/: focus, `x`, the title appears, `/` filters, a simulated slice appears in the list, Esc returns focus. Fail on any console error. Also compare the text of one demo frame with the native snapshot of the same state.

Done when the Playwright tests pass and you have looked at screenshots at 390, 768, 1280 and 1920 pixels wide and fixed what looked wrong. Include them. Tell me which Pages setting I have to change, and when.
````

**You check:** open the page on your phone and on your laptop, and play a song without reading any instructions.

---

## Prompt 10: Flow and architecture diagrams

````text
Read AGENTS.md first. Draw two diagrams of ytcut as it exists in the code now, so that someone new understands the program in five minutes:

  docs/diagrams/architecture.drawio.svg
  docs/diagrams/flow.drawio.svg

Do not change program code in this task. If the code and AGENTS.md disagree, draw the code and report the difference.

A. Read before drawing

1. List every module, thread, channel, child process, file on disk and network address that the program uses, each with the file and line where you found it. Put this list in your report. A box or arrow that is not on the list does not go in a diagram.
2. Follow three actions through the code from key press to result: `x` (play random), adding a song with a start and end, and `b` followed by opening ytcut again.

B. architecture.drawio.svg: what the parts are and who talks to whom

3. Left to right, as labelled areas:
   - Interfaces: the terminal (keys in, cells out), the command line (`ytcut add`, `play`, `stop`, `status` and so on), and the browser demo
   - Shared core, which does no I/O: app (state, Msg, Effect, update), queue, ui (render)
   - Native runner: terminal loop, audio engine, download jobs, tool finder, library scanner, waveform worker, config and state, local socket
   - Outside: yt-dlp, ffmpeg, deno, the sound device, the music folder, config, cache and state files, YouTube, GitHub
4. The browser demo has its own runner (simulated library and downloads, Web Audio) and uses the same shared core. Make it visible that the core is one thing with two runners. This is the most important idea in the diagram.
5. Label every arrow with what travels along it: "Key", "Msg", "Effect", "audio samples", "progress lines", "JSON line". Use solid arrows for calls and messages inside the process, and dashed arrows for anything that crosses a process or the network.
6. Show which parts run on their own thread.

C. flow.drawio.svg: what happens when someone uses it

7. One flowchart with three lanes: you, ytcut, outside programs. Top to bottom:
   - Start: load settings and state; is a background player running? If so, take over from it; scan the library; open paused at the last song
   - Play: Enter or `x`, build the order, decode, play, song ends, choose the next one by queue, shuffle and repeat; the file cannot be played, skip it with a message
   - Add: paste a link, look it up, set start and end, are the times valid?, are the tools present? If not, fetch them; download, tag, move into the library; every failure leads to a message and back to the form or the list
   - Cut, if task 6 was done: mark start and end, listen, save as a new file
   - Leave: `q` saves state and stops; `b` hands over to the background player
8. Diamonds are questions, and each way out of them is labelled "yes" or "no". Every path ends somewhere; nothing stops in mid-air.

D. File format

9. A .drawio.svg file is a normal SVG whose root <svg> element also carries the complete draw.io diagram in its `content` attribute. It shows as a picture on GitHub and opens for editing in draw.io and in the VS Code extension. Both halves must be there and must match.
10. Write the diagram as draw.io XML (mxfile, uncompressed), then export it with the real draw.io program. Do not write the SVG by hand or convert from Mermaid.

    drawio --export --format svg --embed-diagram --border 24 --output docs/diagrams/flow.drawio.svg flow.drawio

    Check `drawio --help` first, as options differ between versions. With Nix use the `drawio-headless` package. Elsewhere, draw.io Desktop under `xvfb-run -a`, with `--no-sandbox` in containers. If you cannot run draw.io, stop and tell me instead of producing something that only looks like the format.
11. Use plain text labels (`html=0` in the styles). With HTML labels, draw.io puts the text in foreignObject, and some viewers then show "Text is not SVG - cannot display" instead.
12. One page per file. Delete the intermediate .drawio files: the .drawio.svg is the only source.

E. Look

13. Use the colours from AGENTS.md: background BG, boxes SHEET, text TEXT, secondary text MUTED. ACCENT marks the shared core in the architecture and the normal path in the flow. TAIL marks failures. Set the background inside the diagram, so that it reads the same in GitHub's light and dark themes.
14. One sans-serif font, such as Helvetica, at two sizes; nothing under 12 px. Align to a 10 px grid. Same-width boxes within an area. Right-angled connectors that do not cross boxes or labels, and as few crossings as possible. No icons, shadows, gradients or emoji.
15. At most about 25 boxes per diagram. If there are more, merge the less important ones; do not shrink the text.
16. Names match the code exactly: `update()`, `Effect`, `queue.rs`. Everything else is in plain words.

F. Use and upkeep

17. Add docs/ARCHITECTURE.md, one page at most: both diagrams with useful alt text, three short paragraphs on how a key press becomes sound, and a table of modules with one line each. Link it from the README under "Development". Do not put the diagrams on the website.
18. Add a script, scripts/check-diagrams.sh, and run it in CI. It fails if a file is not valid XML, has no `content` attribute, has a `content` that does not parse as an mxfile with at least one connected edge, or contains foreignObject. It also fails if a Rust file named in a diagram no longer exists.

Check your work

- Render both files to PNG at normal size and look at them. Fix clipped text, overlaps, arrows through boxes and unlabelled arrows. Repeat until there are none.
- Open the exported file again with draw.io and export it once more. The result must show the same diagram. This proves that it can still be edited.
- Trace the three actions from step 2 through the finished diagrams with your finger. If you need knowledge that is not drawn, add it.

Done when the checks pass and the report contains both pictures, the list from step 1, and anything in the code that surprised you.
````

**You check:** open both files on GitHub, then in [app.diagrams.net](https://app.diagrams.net). Move a box, save, and confirm that the picture changes too.

---

## Prompt 11: Final inspection

Use a fresh session, and if you can, a different model from the one that wrote the code.

````text
Read AGENTS.md first. You did not write this program, and your job is to find what is still wrong with it. Do not change anything until the list is complete.

1. Install it the way a user would: `cargo install --path . --locked` in a clean Debian container, and `nix run .`. Follow the README literally. Note every point where it was unclear or wrong.
2. Press every key from the key table in every view, including keys that should do nothing there. Note anything surprising.
3. Try to break it:
   - library: empty, 1 song, 5,000 songs, folder without read permission, folder deleted while running, file deleted while playing, corrupt file, 300-character name, emoji and non-Latin names
   - terminal: 40x10, 60x16, 300x80, resized constantly during playback, TERM=linux, NO_COLOR=1, inside tmux and over ssh
   - downloads: no network, network lost halfway, disk full, same link twice, quit during a download, 5 links at once
   - process: kill -9 and restart, two copies at once, audio device removed, 8 hours of playback (simulate it with the fake clock and watch memory)
4. Read every sentence the user can see: interface, --help, README, website, errors. Mark every one that is vague, boastful, repeated or untrue. Check each claim against the program.
5. Look at every screen at 60x16, 80x24, 100x30 and 200x50, and compare it with AGENTS.md.
6. Compare docs/diagrams/ and docs/ARCHITECTURE.md with the code. Note every box, arrow or name that is no longer true.
7. Read the code for leftovers: unused functions, options nobody can reach, comments that repeat the code, swallowed errors, two ways of doing one thing.

Write the findings to INSPECTION.md, ordered by how much a user would mind: where, how to reproduce, what happens, what should happen. Include only what you reproduced. List separately what you could not test, and why.

Then stop and show me the list. After I reply, fix the items I choose, worst first, each with a test that fails before the fix. Finally repeat steps 1 and 2, and delete INSPECTION.md.

Do not add features. If you find nothing serious in an area, say so rather than inventing something.
````

**You check:** read the list before saying yes. When it contains only trivial things, release 1.0.0.

---

## Prompt 12: nixpkgs

Do this after 1.0.0 is on crates.io and some people other than you use it. Two nixpkgs rules matter here:

- It warns that projects submitted by their own author often do not have enough users yet, and suggests waiting until another user submits it.

````text
Read AGENTS.md first. Prepare a nixpkgs package for ytcut that I will review and submit myself. Do not open a pull request, push, or write a pull request description, comments or a commit message body: nixpkgs does not allow AI-written text there.

1. Read the current versions of pkgs/README.md, pkgs/by-name/README.md, maintainers/README.md and the automation policy in CONTRIBUTING.md in NixOS/nixpkgs. If they differ from these instructions, they win; tell me where.
2. Check that no package or open pull request named ytcut exists.
3. In a fresh checkout of nixpkgs master, write pkgs/by-name/yt/ytcut/package.nix:
   - rustPlatform.buildRustPackage with finalAttrs, fetchFromGitHub with the release tag, and cargoHash
   - only the inputs that are needed: pkg-config, alsa-lib on Linux, makeBinaryWrapper, installShellFiles
   - the same PATH wrapper as our flake, with --suffix
   - a version check at install time, and passthru.updateScript = nix-update-script { }
   - meta: description without an article or full stop, homepage, changelog, license, maintainers, mainProgram, platforms
4. Build it, run the tests and the program, run nixfmt, and run nixpkgs-review if it is available. Show the real output.
5. Explain every line of package.nix to me in plain words, so that I can answer reviewers' questions myself.

After it is merged, the r-ryantm bot normally proposes updates when a new release appears. Check that updateScript works by running it against an older version.
````

**You check:** you can explain every line of the file without notes.
