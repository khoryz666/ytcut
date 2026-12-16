# ytcut

[Website](https://khoryz666.github.io/ytcut/)

A terminal music player for YouTube audio. Paste a link, keep the part you like, and play it, all without leaving the terminal. Songs are saved to your Music folder.

## Install

**Download** the file for your system from the [latest release](https://github.com/khoryz666/ytcut/releases/latest), unpack it and run `ytcut`:

| System | File |
|---|---|
| Linux x86-64 | `ytcut-x86_64-unknown-linux-gnu.tar.gz` |
| Linux Arm | `ytcut-aarch64-unknown-linux-gnu.tar.gz` |
| macOS (Apple silicon) | `ytcut-aarch64-apple-darwin.tar.gz` |
| Windows | `ytcut-x86_64-pc-windows-msvc.exe` |

Check a file with `gh attestation verify FILE --repo khoryz666/ytcut`, or against the checksums in `SHA256SUMS`.

**Cargo** (Rust 1.89+): `cargo install ytcut --locked`, or `cargo binstall ytcut` for the prebuilt file. Building needs a C compiler, plus ALSA headers on Linux.

| System | Command |
|---|---|
| Debian, Ubuntu | `sudo apt install build-essential pkg-config libasound2-dev` |
| Fedora | `sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel` |
| Arch | `sudo pacman -S --needed base-devel alsa-lib` |
| macOS | `xcode-select --install` |
| Windows | Visual Studio C++ build tools (the Rust installer offers them) |

**Nix:**

```sh
nix run github:khoryz666/ytcut               # try it
nix profile install github:khoryz666/ytcut   # install it
```

In a flake-based NixOS or Home Manager config:

```nix
inputs.ytcut.url = "github:khoryz666/ytcut";
# NixOS: environment.systemPackages, Home Manager: home.packages
[ inputs.ytcut.packages.${pkgs.stdenv.hostPlatform.system}.default ]
```

Or use the overlay `inputs.ytcut.overlays.default` and `pkgs.ytcut`. The Nix package includes yt-dlp, ffmpeg, deno, shell completions and a man page.

### First run

ytcut needs three helpers, **yt-dlp** (40 MB), **ffmpeg** (65 MB) and **deno** (45 MB). Copies already installed are used first. Missing ones are downloaded and checksum-checked when you add your first song.

- **macOS:** no official ffmpeg build exists, so run `brew install ffmpeg`.
- **Alpine (musl):** the downloads do not run, so install the helpers with `apk`.
- **Linux sound** goes through PulseAudio or PipeWire.
- **Windows:** the interface looks best in Windows Terminal.

`ytcut doctor` shows which helpers, sound device and folders are in use, and what to fix.

## Use it

Run `ytcut`. It lists the songs in your Music folder (`,` opens settings, including the folder).

| Key | Does |
|---|---|
| `Enter` | play from the selected song |
| `space` | pause |
| `n` `p` | next, previous |
| `←` `→` | back, forward 5 s |
| `-` `+` | volume |
| `s` / `r` | shuffle / repeat (all, one, off) |
| `x` | play random |
| `/` | search |
| `a` | add from YouTube (or just paste a link) |
| `e` | play next |
| `c` | cut part of the selected song |
| `R` / `d` | rename / delete |
| `X` | stop a download |
| `Tab` | show what is next |
| `b` | quit, keep playing |
| `q` | quit |
| `?` | all keys |

### Add a song

Press `a` and paste a link (youtube.com, youtu.be, music.youtube.com or Shorts). The title and artist fill in by themselves, and you can edit them. To keep only part of the song, type a start and an end, such as `90`, `1:30` or `1:02:03.5`. The download runs in the background while you listen.

- Saved as `Artist - Title.m4a`, or `Artist - Title (1.30-2.42).m4a` for a part. Existing files are never overwritten.
- A `t=` in the link becomes the suggested start. In a playlist, only the linked video is downloaded.
- Pasting a link you already have offers to play your copy.
- **Quality:** the audio is kept as YouTube's AAC stream, never re-encoded, even when cut. A cut lands within one AAC frame (~20 ms) of the time you typed. Videos with only Opus audio are converted to AAC at the highest quality.

### Cut a song you have

Select it and press `c`. It plays, with its waveform shown.

| Key | Does |
|---|---|
| `i` / `o` | set start / end here |
| `←` `→` | nudge the marker by 1 s and hear around it |
| `Tab` | switch marker |
| `z` | zoom to tenths of a second |
| `space` | play the part |
| `Enter` | save it as a new song (the original stays) |
| `Esc` | back |

m4a, mp3 and ogg are cut without re-encoding, flac and wav losslessly, and other formats only after asking. Cutting needs ffmpeg, which ytcut offers to fetch.

### Quick commands

```
ytcut add  <URL> [--name N] [--start 1:30] [--end 2:00]          # download audio
ytcut play [FILES...] [--shuffle] [--start 1:30] [--background]   # play files or the library
ytcut pause | ytcut next | ytcut stop                             # control the background player
ytcut status [--json]                                             # what is playing
ytcut list                                                        # list the library
ytcut info <URL>                                                  # title + duration
ytcut cut  <NAME> --start 1:30 [--end 2:42] [--name N]            # save part of a song
ytcut rm <NAME>                                                   # delete
ytcut doctor                                                      # check helpers, sound and folders
```

**Background play:** press `b`, or run `play --background`, and the music keeps going. Running `ytcut` again picks up the same song, position and queue. Only one player runs at a time, and only your user can control it.

**Shell completions:** `ytcut completions bash` (or zsh, fish, elvish, powershell).

### Settings

`,` in the interface, or edit `config.toml`:

- **Linux:** `~/.config/ytcut/config.toml`
- **macOS:** `~/Library/Application Support/ytcut/config.toml`
- **Windows:** `%APPDATA%\ytcut\config.toml`

`--out DIR` sets the music folder for a single command. Sound follows your system output, so Bluetooth earphones work.

### If YouTube asks you to sign in

For sign-in or age-restricted videos, pick a browser under **YouTube sign-in** in settings. ytcut then uses that browser's YouTube cookies. It never reads cookies unless you choose this.

## Updates

- **ytcut** never replaces itself. Update it the way you installed it. Once a day it checks GitHub and shows a line when a new version is out. Set `check_updates = false` to turn this off. Nix installs never check.
- **yt-dlp:** ytcut's own copy updates itself at most daily, and whenever YouTube breaks it. A yt-dlp you installed yourself is never touched, and ytcut tells you when it is too old.

## Uninstall

Run `ytcut stop`, remove the program, then optionally delete its data (your songs stay):

- **Linux:** `~/.local/share/ytcut/`, `~/.config/ytcut/`, `~/.local/state/ytcut/`, `~/.cache/ytcut/`
- **macOS:** `~/Library/Application Support/ytcut/`, `~/Library/Caches/ytcut/`
- **Windows:** `%LOCALAPPDATA%\ytcut\`, `%APPDATA%\ytcut\`

## Develop

Needs Rust (stable) and the ALSA headers on Linux, or just `nix develop`.

```sh
cargo run -- ~/Music                                    # the interface on a folder
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
scripts/check-diagrams.sh                               # after editing docs/diagrams
```

![Architecture of ytcut](docs/diagrams/architecture.drawio.svg)

![Flow of ytcut](docs/diagrams/flow.drawio.svg)

Edit the diagrams in [draw.io](https://app.diagrams.net).

**Website:** `site/` runs the real interface in the browser. `demo/` compiles the same `app` and `ui` code to WebAssembly, with simulated files and sound.

```sh
rustup target add wasm32-unknown-unknown
cd site && trunk serve      # http://127.0.0.1:8080
trunk build --release --public-url /ytcut/ && npm ci && npx playwright test
```

**Release:** write the changelog entry, run `scripts/release.sh X.Y.Z` and push the tag. The [release workflow](.github/workflows/release.yml) tests, builds, creates the GitHub release and publishes to crates.io. The [website workflow](.github/workflows/pages.yml) deploys the site from the same tag.
