<p align="center"><img src="assets/logo/ytcut-icon.svg" width="88" alt=""></p>

<h1 align="center">ytcut</h1>

<p align="center">Paste a YouTube link. Keep the part you like. Play it.</p>

<p align="center">
  <a href="https://khoryz666.github.io/ytcut/">Try it in your browser</a> ·
  <a href="https://github.com/khoryz666/ytcut/releases/latest">Download</a> ·
  <a href="https://crates.io/crates/ytcut">crates.io</a>
</p>

ytcut is a music player for the terminal. It downloads audio from YouTube, cuts it to the part you want, and saves it to your Music folder.

## What it does

| | |
|---|---|
| **Play** | Plays your Music folder, with shuffle and repeat. |
| **Add** | Paste a link and set a start and end if you like. The download runs while you listen. |
| **Cut** | Keep part of a song you have, saved as a new song. The original stays. |
| **Keep playing** | Press `b` to close ytcut and keep the music going. Run ytcut again to come back. |

Songs are saved as `Artist - Title.m4a`. ytcut never overwrites a file, and keeps YouTube's AAC audio as it is, even when cut.

## Keys

| Key | Does |
|---|---|
| `Enter` | play |
| `space` | pause |
| `n` `p` | next, previous |
| `←` `→` | back, forward 5 s |
| `-` `+` | volume |
| `s` `r` | shuffle, repeat |
| `/` | search |
| `a` | add from YouTube (or just paste a link) |
| `c` | cut the selected song |
| `R` `d` | rename, delete |
| `,` | settings |
| `b` | quit, keep playing |
| `q` | quit |
| `?` | all keys |

When cutting: `i` and `o` set the start and end, `space` plays the part, `Enter` saves it.

## Commands

```sh
ytcut add <URL> [--start 1:30] [--end 2:00]   # download
ytcut play [--shuffle] [--background]          # play
ytcut pause | next | stop | status             # control the background player
ytcut cut <NAME> --start 1:30 --end 2:42       # save part of a song
ytcut doctor                                   # check that everything works
```

## What goes online

- **YouTube**, when you add a song.
- **GitHub**, once, to fetch yt-dlp, ffmpeg and deno if you don't have them. Each one is checked against its published checksum.
- **GitHub**, once a day, to check for a new ytcut. Turn this off with `check_updates = false` in `config.toml` (`ytcut doctor` shows where it is).
- **Your browser's YouTube cookies** are used only if you choose a browser under **YouTube sign-in** in settings.

## Install

| System | |
|---|---|
| Linux, macOS, Windows | Download from [Releases](https://github.com/khoryz666/ytcut/releases/latest), unpack, run `ytcut`. Linux needs Ubuntu 22.04, Debian 12 or newer; macOS needs Apple silicon. |
| Cargo | `cargo install ytcut --locked` (needs Rust 1.89 and a C compiler; on Debian and Ubuntu, `sudo apt install build-essential pkg-config libasound2-dev`). Also for Intel Macs. |
| Nix | `nix profile install github:khoryz666/ytcut` |

On macOS, also run `brew install ffmpeg`. ytcut updates through whatever you installed it with; it never replaces itself.

## Build

```sh
nix develop      # or: Rust stable plus the ALSA headers
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

| Path | What it holds |
|---|---|
| `src/` | The player. `app`, `queue` and `ui` hold no I/O and also build for the browser. |
| `src/native/` | Sound, files, yt-dlp, the terminal and the command line. |
| `demo/`, `site/` | The website, which runs the real interface on fake songs. |
| `docs/diagrams/` | The diagrams below. Edit them in [draw.io](https://app.diagrams.net), then run `scripts/check-diagrams.sh`. |

![Flow: run ytcut, then from the library play, add a link, cut a song, quit, or keep playing in the background.](docs/diagrams/flow.drawio.svg)

![Architecture: the interface loop sends messages to the shared core, which asks workers on their own threads to play, read the folder, download and save.](docs/diagrams/architecture.drawio.svg)

## Release

1. Add a section to `CHANGELOG.md` headed `## [X.Y.Z] - unreleased`; the script dates it.
2. To try the builds first, run **Release** by hand from the Actions tab. It builds every download and keeps them on the run, without releasing.
3. Run `scripts/release.sh X.Y.Z`, then push the tag it prints.
4. The release workflow builds, publishes to GitHub and crates.io, and deploys the website.
