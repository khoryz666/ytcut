# ytcut

[Website](https://khoryz666.github.io/ytcut/)

Download songs from YouTube as audio, keep the part you like, and play them from your terminal.

`ytcut` is a terminal music player. It runs in your terminal (no browser, no GUI), saves audio to your Music folder, and fetches the helper programs it needs when you first add a song.

## Install

### Download

Download the file for your system from the [latest release](https://github.com/khoryz666/ytcut/releases/latest):

- **Linux (x86-64):** `ytcut-x86_64-unknown-linux-gnu.tar.gz`
- **Linux (Arm):** `ytcut-aarch64-unknown-linux-gnu.tar.gz`
- **macOS (Apple silicon):** `ytcut-aarch64-apple-darwin.tar.gz`
- **Windows (x86-64):** `ytcut-x86_64-pc-windows-msvc.exe`, run it directly

Unpack the `.tar.gz` and run `ytcut`. `SHA256SUMS` lists each file's checksum, and every file carries a GitHub build attestation: `gh attestation verify FILE --repo khoryz666/ytcut` shows that it was built by this repository's release workflow.

### With Cargo

Building needs a C compiler and the ALSA headers on Linux. Install them first:

| System | Command |
|---|---|
| Debian, Ubuntu | `sudo apt install build-essential pkg-config libasound2-dev` |
| Fedora | `sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel` |
| Arch | `sudo pacman -S --needed base-devel alsa-lib` |
| macOS | `xcode-select --install` |
| Windows | the Visual Studio C++ build tools, which the Rust installer offers |

Then, with [Rust](https://rustup.rs) 1.89 or newer:

```sh
cargo install ytcut --locked
```

[cargo-binstall](https://github.com/cargo-bins/cargo-binstall) downloads the release build instead: `cargo binstall ytcut`.

### With Nix

```sh
nix run github:khoryz666/ytcut            # try it
nix profile install github:khoryz666/ytcut
```

In a NixOS or Home Manager configuration that is a flake, add the input and the package:

```nix
# flake.nix
inputs.ytcut.url = "github:khoryz666/ytcut";

# configuration.nix (NixOS), with inputs passed through specialArgs
environment.systemPackages = [ inputs.ytcut.packages.${pkgs.stdenv.hostPlatform.system}.default ];

# home.nix (Home Manager), with inputs passed through extraSpecialArgs
home.packages = [ inputs.ytcut.packages.${pkgs.stdenv.hostPlatform.system}.default ];
```

Or add `inputs.ytcut.overlays.default` to `nixpkgs.overlays` and use `pkgs.ytcut`. The Nix package brings yt-dlp, ffmpeg and deno from nixpkgs, so ytcut downloads nothing; copies you installed yourself come first. It also installs shell completions and a man page. Elsewhere, `ytcut completions bash` (or zsh, fish, elvish, powershell) prints the completions.

### First run

Outside Nix, the first song you add needs internet: ytcut downloads yt-dlp (about 40 MB), and ffmpeg (65 MB) and deno (45 MB) only if they are not installed, checks them against the checksums their projects publish, and keeps them in `~/.local/share/ytcut` (Linux), `~/Library/Application Support/ytcut` (macOS) or `%LOCALAPPDATA%\ytcut` (Windows). There is no official ffmpeg download for macOS, so there ytcut asks you to `brew install ffmpeg`. The downloads are glibc programs, so Alpine (musl) cannot run them; install yt-dlp, ffmpeg and deno with your package manager there. `ytcut doctor` shows which copies ytcut uses.

Linux plays through PulseAudio or PipeWire, which nearly every desktop has. On Windows, sound uses the system output (WASAPI); the interface looks best in Windows Terminal.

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

The music folder is set in `~/.config/ytcut/config.toml` (Linux), `~/Library/Application Support/ytcut/config.toml` (macOS) or `%APPDATA%\ytcut\config.toml` (Windows), with `,` in the interface, or per command with `--out DIR`. Sound follows your system output through PulseAudio/PipeWire (Linux), Core Audio (macOS) or WASAPI (Windows), so a connected Bluetooth earphone or the default speakers just work; the settings screen also covers the sign-in browser and volume.

## Updates

ytcut does not replace itself; update it the way you installed it (`cargo install ytcut`, `nix profile upgrade`, or a new download from the releases page). Once a day, when the interface opens, ytcut asks GitHub for the latest release and, if there is a newer one, shows one line saying so and how to update. Nothing else is sent. Set `check_updates = false` in config.toml to turn this off. Installed through Nix, ytcut never checks, since Nix updates it.

yt-dlp is different, because YouTube breaks old versions. When ytcut uses its own copy (downloaded on first use), it updates that copy at most once a day before a download, and again whenever yt-dlp says it is out of date for a video. A yt-dlp installed on your system is used as it is and never changed; if it is too old for a video, ytcut says so.

## If YouTube asks you to sign in

ytcut never reads browser cookies unless you ask it to. When YouTube asks for a sign-in, or a video is age-restricted, ytcut says so. Then choose a browser under YouTube sign-in in settings (`,`): Firefox, Chrome, Chromium, Brave, Edge, Vivaldi, Opera or Safari. ytcut then uses that browser's YouTube sign-in for downloads (`--cookies-from-browser`), and remembers the choice.

## Uninstall

Run `ytcut stop`, delete the `ytcut` program (`cargo uninstall ytcut`, `nix profile remove ytcut`) and, if you want, its helpers, settings and saved place:

- **Linux:** `~/.local/share/ytcut/`, `~/.config/ytcut/`, `~/.local/state/ytcut/` and `~/.cache/ytcut/`
- **macOS:** `~/Library/Application Support/ytcut/` and `~/Library/Caches/ytcut/`
- **Windows:** `%LOCALAPPDATA%\ytcut\` and `%APPDATA%\ytcut\`

Nothing else is written, apart from your songs.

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

### Website

The website in `site/` runs the real interface in the browser: `demo/` compiles the same `app` and `ui` code to WebAssembly with simulated files, downloads and sound. Build and test it with [trunk](https://trunkrs.dev) and Node:

```sh
rustup target add wasm32-unknown-unknown
cd site && trunk serve                            # http://127.0.0.1:8080
trunk build --release --public-url /ytcut/ && npm ci && npx playwright test
```

The [Website workflow](.github/workflows/pages.yml) publishes it to GitHub Pages from release tags.

## Release

Releases are made by a person: write the changelog entry, run `scripts/release.sh X.Y.Z`, and push the tag it makes. The [release workflow](.github/workflows/release.yml) checks, builds, creates the GitHub release and publishes to crates.io. [RELEASING.md](RELEASING.md) has the exact steps and the one-time setup.

Once a month Dependabot opens one pull request with the crate and GitHub Actions updates, and a workflow opens one for `flake.lock`. [CI](.github/workflows/ci.yml) checks them; nothing is merged or released without a person.
