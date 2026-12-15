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
