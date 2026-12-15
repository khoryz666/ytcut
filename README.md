# ytcut

[Website](https://khoryz666.github.io/ytcut/)

Download songs from YouTube as audio, keep the part you like, and play them from your terminal.

`ytcut` is a terminal music player. It runs in your terminal (no browser, no GUI), saves audio to your Music folder, and keeps itself and its tools up to date.

## Install

Download the file for your system from the [latest release](https://github.com/khoryz666/ytcut/releases/latest):

- **Linux (x86-64):** `ytcut-x86_64-unknown-linux-gnu.tar.gz` — unpack it, then run `ytcut`
- **Windows (x86-64):** `ytcut-x86_64-pc-windows-msvc.exe` — run it directly

Or with a package manager:

```sh
# cargo
cargo install --git https://github.com/khoryz666/ytcut

# Nix
nix profile install github:khoryz666/ytcut
```

The first run needs internet. It downloads yt-dlp (about 200 MB on Linux) — and ffmpeg and Deno only if you don't already have them — checks them against the checksums their projects publish, and keeps them in `~/.local/share/ytcut` (Linux) or `%LOCALAPPDATA%\ytcut` (Windows). These are glibc binaries, so Alpine (musl) can't run them; on NixOS set `programs.nix-ld.enable = true;`.

Linux needs ALSA (`libasound2`) and PulseAudio/PipeWire installed — both are present on nearly every desktop. On Windows, sound uses the system output (WASAPI) automatically; the interface looks best in Windows Terminal.

## Use it

Run `ytcut` to open the player. It lists the songs in your Music folder; press `,` to choose another folder.

| Key | Does |
|---|---|
| `Enter` | play from the selected song |
| `space` | pause |
| `n` `p` | next, previous |
| `←` `→` | back, forward 5 s |
| `-` `+` | volume |
| `s` / `r` | shuffle / repeat: all, one, off |
| `x` | play random |
| `/` | search |
| `a` | add from YouTube (pasting a link does the same) |
| `e` | play next |
| `c` | cut part of the selected song |
| `R` / `d` | rename / delete |
| `X` | stop a download |
| `Tab` | show what is next |
| `b` | quit, keep playing |
| `q` | quit |
| `?` | all keys |

### Adding a song

Press `a`, paste a link and press Enter. ytcut looks the link up while you type, fills in the title and artist (both can be changed), and downloads in the background while you keep listening. Links from youtube.com, youtu.be, music.youtube.com and Shorts work; a `t=` in the link becomes the suggested start. For a video in a playlist, only that video is downloaded.

To keep only part of a song, type a start and an end: `90`, `1:30` and `1:02:03.5` all work, and the drawer shows how long the part is. Songs are saved as `Artist - Title.m4a`, a part as `Artist - Title (1.30-2.42).m4a`. An existing file is never overwritten. The source link is kept in the song's comment tag, so pasting it again offers to play the song you already have.

The first download fetches two or three helper programs (yt-dlp, ffmpeg and deno) unless they are already installed. The drawer shows their progress, and the song downloads as soon as they are ready.

**Quality.** YouTube usually offers the audio as AAC, and ytcut keeps that stream as it is, without converting it, also when keeping a part. A part is cut without converting too, so its start and end land within one AAC frame of the times typed: in tests, 10 to 23 ms early in ytcut's own player, and exact in players that read the MP4 edit list, such as ffmpeg-based ones. Only a video that has no AAC stream, which offers Opus alone, is converted to AAC at the highest quality setting.

### Cutting a song you already have

Select a song and press `c`. It starts playing, and its waveform fills the drawer. Press `i` where the part you want starts and `o` where it ends, while you listen. `←` `→` nudge the marker in use by a second (`Tab` switches marker) and play what is around it: from a start, or the last second and a half up to an end. `z` zooms in to tenths of a second, `space` plays the whole part, and `Enter` saves it as a new song, `Artist - Title (1.30-2.42).m4a`, next to the original, which stays as it is. `Esc` goes back to what was playing.

Cutting needs ffmpeg; if it is missing, ytcut offers to fetch it (about 80 MB). m4a, mp3 and ogg are cut without converting, flac and wav are written again losslessly; for any other format ytcut asks before converting. The same works without the interface: `ytcut cut "Artist - Title.m4a" --start 1:30 --end 2:42`.

### Quick commands (no interface)

```
ytcut add  <URL> [--name N] [--start 1:30] [--end 2:00]   # download audio
ytcut play [FILES...] [--shuffle] [--repeat] [--background]   # play files or the library; --background detaches
ytcut pause | ytcut next | ytcut stop                         # control the background player
ytcut status [--json]                                         # what the background player is playing
ytcut list [DIR]                                              # list the library
ytcut info <URL>                                              # title + duration
ytcut cut  <NAME> --start 1:30 [--end 2:42] [--name N]        # save part of a song as a new song
ytcut rm <NAME>                                               # delete
ytcut doctor                                                  # check helpers, sound and folders
```

Only one player runs at a time. Press `b` in the interface and the music carries on in the background; run `ytcut` again and the interface takes over the same song, at the same place, with the same queue. `ytcut play` with nothing else resumes a paused background player. The interface and the commands talk to the background player through a socket that only your user can open (`$XDG_RUNTIME_DIR/ytcut.sock` on Linux, a named pipe on Windows).

`ytcut doctor` lists which yt-dlp, ffmpeg and deno ytcut will use, with their versions and where they are, the sound device, the folders it uses, and whether a background player is running. When something is wrong it says what to do, and exits with status 1.

The library folder is set in `~/.config/ytcut/config.toml` (Linux) / `%APPDATA%\ytcut\config.toml` (Windows), or with `/settings` in the interface, or per-command with `--out DIR`. Sound follows your system output through PulseAudio/PipeWire (Linux) or WASAPI (Windows), so a connected Bluetooth earphone or the default speakers just work; the settings screen also covers the sign-in browser and volume.

## Updates

ytcut does not replace itself; update it the way you installed it (`cargo install ytcut`, `nix profile upgrade`, or a new download from the releases page). Once a day, when the interface opens, ytcut asks GitHub for the latest release and, if there is a newer one, shows one line saying so and how to update. Nothing else is sent. Set `check_updates = false` in config.toml to turn this off. Installed through Nix, ytcut never checks, since Nix updates it.

yt-dlp is different, because YouTube breaks old versions. When ytcut uses its own copy (downloaded on first use), it updates that copy at most once a day before a download, and again whenever yt-dlp says it is out of date for a video. A yt-dlp installed on your system is used as it is and never changed; if it is too old for a video, ytcut says so.

Rust dependencies update themselves monthly: [Dependabot](.github/dependabot.yml) opens pull requests for the crates and GitHub Actions, CI verifies them, and passing updates are merged automatically. The pinned Nix toolchain is refreshed the same way by [`flake-update.yml`](.github/workflows/flake-update.yml). ffmpeg and Deno are not part of that: ytcut uses the copies already on your system, and downloads its own only when there are none. yt-dlp keeps itself current because YouTube breaks old versions.

## If YouTube asks you to sign in

ytcut never reads browser cookies unless you ask it to. When YouTube asks for a sign-in, or a video is age-restricted, ytcut says so. Then choose a browser under YouTube sign-in in settings (`,`): Firefox, Chrome, Chromium, Brave, Edge, Vivaldi, Opera or Safari. ytcut then uses that browser's YouTube sign-in for downloads (`--cookies-from-browser`), and remembers the choice.

## Uninstall

Delete the `ytcut` binary and, if you want, the tools and settings:

- **Linux:** `~/.local/share/ytcut/` and `~/.config/ytcut/`
- **Windows:** `%LOCALAPPDATA%\ytcut\` and `%APPDATA%\ytcut\`

Nothing else is written.

## Develop

You need [Rust](https://rustup.rs) (stable) and the ALSA dev headers (`libasound2-dev` on Debian/Ubuntu). `nix develop` provides the full toolchain and those headers.

```sh
cargo run -- ~/Music    # run the interface against a folder
cargo run -- add 'https://www.youtube.com/watch?v=...'
```

Before a commit:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

| Path | What it holds |
|---|---|
| `src/main.rs` | CLI subcommands, single-instance lock |
| `src/ui/` | the ratatui interface — `mod.rs` state & keys, `render.rs` drawing, plus `theme.rs`, `palette.rs`, `widgets.rs`, `text.rs` helpers |
| `src/player.rs` | rodio playback: queue, seek, shuffle, repeat, shared key handling |
| `src/downloads.rs` | yt-dlp: lookup, audio download, progress |
| `src/library.rs` | list / delete / safe names |
| `src/tools.rs` | download + verify yt-dlp, ffmpeg, deno; update ytcut's own yt-dlp |
| `src/update.rs` | daily check for a newer release |
| `src/config.rs` | settings in `config.toml` |

## Release

Releases are made by a person, from an up-to-date main branch:

```sh
scripts/release.sh 0.5.0
```

The script refuses to run with uncommitted changes, off main, behind origin, or with a version that is not newer than the current one. It sets the version in `Cargo.toml` (the flake reads it from there), runs every check and `cargo publish --dry-run`, then commits and tags. It does not push: it prints the `git push` command, and pushing the tag starts [`release.yml`](.github/workflows/release.yml), which builds the binaries and attaches them to the release.

Dependabot opens monthly pull requests for the Rust crates and GitHub Actions, and [CI](.github/workflows/ci.yml) checks them with the lock file. Nothing is released without someone running the script.
