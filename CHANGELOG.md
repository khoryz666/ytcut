# Changelog

All notable changes to ytcut are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and ytcut uses
[semantic versioning](https://semver.org/).

## [0.6.2] - 2026-12-31

### Fixed

- `ytcut play --start <TIME> --background` now forwards `--start` to the background player instead of starting at the beginning.
- Lookup URLs are trimmed before invoking `yt-dlp`, and `--` is passed before URLs as an explicit end-of-options marker.

## [0.6.1] - 2026-12-29

### Fixed

- ytcut uses your terminal's own colours, so it is readable on any theme, light or dark, and follows it when it changes. Before, it painted its own brown over every terminal.

## [0.6.0] - 2026-12-28

### Added

- Installed with Nix on Linux, ytcut has an entry in the app menu.

### Fixed

- Adding a song works again. Every download was thrown away at the end with "The download did not finish", because ytcut misread the line in which yt-dlp says where it saved the song.

## [0.5.2] - 2026-12-17

### Fixed

- The Linux downloads run on Ubuntu 22.04, Debian 12 and newer again. 0.5.1's needed glibc 2.43 and did not start on Ubuntu 24.04.
- Settings show their own messages, such as a volume that is not a number, instead of hiding them behind the settings sheet.
- A music folder typed in settings that did not exist yet is pointed out, so a typo does not go unnoticed.
- Quitting says so when the song and place could not be saved for next time.
- A cut's name and the length shown while cutting round the same way.
- `ytcut doctor` names the program, not the file behind Nix's wrapper.

### Changed

- `--out` is offered only by the commands that use the music folder: `add`, `cut`, `play`, `list`, `rm`, `doctor` and the interface.
- Update hints say `cargo install ytcut --locked`, as the README does.
- The release workflow can be run by hand to build every download without releasing.

## [0.5.1] - 2026-12-16

### Fixed

- Quitting while a song downloads now stops the download; before, yt-dlp kept running after ytcut closed. Pressing `q` in settings also asks first.
- A helper download that stalls gives up after 30 seconds instead of waiting forever.
- Changing only the capital letters of a song's name keeps that name on macOS and Windows, instead of adding " 2".
- A failed helper download no longer leaves up to 300 MB of files behind.
- A cut stopped by a crash no longer leaves a hidden file in the music folder.

### Changed

- A shorter README and simpler diagrams.
- Updated anyhow, serde_json and unicode-width.

## [0.5.0] - 2026-12-16

### Added

- A new interface drawn from one state: library, queue and a drawer for adding and cutting songs, the same at every terminal size, with a help page and settings on `,`.
- Cut a song you already have by ear: press `c`, mark the start with `i` and the end with `o` while it plays, and save the part as a new song. `ytcut cut` does the same from the shell.
- The cover picture of a video is saved in the song.
- Pasting a link you already added offers to play that song instead of downloading it again.
- The drawer shows the helper programs downloading on first use, and a download can be stopped.
- `ytcut doctor` lists the helper programs and their versions, the sound device, the folders ytcut uses and the background player, and says what to do when something is wrong.
- `ytcut pause`, `ytcut next` and `ytcut status [--json]` control the background player; `ytcut play` with nothing else resumes it.
- `ytcut completions <shell>` prints shell completions.
- The website has a working demo of the real interface, with invented songs, generated music and simulated downloads, and is published from each release.
- Helper programs are downloaded for Arm Linux and Windows on Arm too, and macOS is supported; where a helper has no official download, ytcut names the package to install.
- docs/ARCHITECTURE.md explains how ytcut is built, with a diagram of its parts and one of what happens when you use it.

### Changed

- Only one player runs at a time. Pressing `b` hands the song, its place and the queue to a background player without a gap, and running `ytcut` again takes them back.
- ytcut no longer replaces itself. Once a day it says when a newer version is out and how to update it the way you installed it; `check_updates = false` turns this off, and Nix installs never check.
- ytcut updates only its own copy of yt-dlp, at most once a day and when yt-dlp is out of date for a video. A yt-dlp installed on your system is never changed.
- A song is never overwritten: a second download with the same name gets a number.
- The sound device closes after three seconds of silence, so other programs and Bluetooth headphones can use it.
- The library opens quickly with thousands of songs.

### Fixed

- `ytcut play` stops after the last song instead of waiting.
- Each download uses its own temporary folder, so two downloads no longer mix their files.
- Opus files, which cannot be played yet, are no longer listed.
- Choosing a command in the palette runs the one that is highlighted, typed folder names are kept, old errors disappear, and `Esc` no longer quits.
- Releases are built from the version in `Cargo.toml` again, and yanked crates are no longer used.

## [0.4.4] - 2026-12-05

### Changed

- Updated the dependencies and the Nix toolchain.

## [0.4.3] - 2026-11-08

### Added

- The ytcut mark in the header and on the help page.

## [0.4.2] - 2026-11-08

### Added

- Windows releases as a single `.exe`.

### Fixed

- Download errors show in the status bar.
- No warning about the sound device when ytcut closes.

## [0.4.1] - 2026-11-08

### Fixed

- A build warning on Windows.

## [0.4.0] - 2026-11-08

### Added

- A terminal music player in place of the web page: library, queue, shuffle and repeat, playing through PulseAudio or PipeWire, so Bluetooth headphones work.
- Play in the background with `/background`, and stop with `/stop` or `ytcut stop`.
- Rename songs, search the library and add songs from a dialog.

### Changed

- ytcut uses the ffmpeg and deno already on your system and downloads its own only when there are none.

## [0.3.0] - 2026-11-07

### Added

- yt-dlp, ffmpeg and deno are fetched when first needed and checked against their published checksums.

## [0.2.1] - 2026-11-07

### Added

- A desktop shortcut on Linux.

## [0.2.0] - 2026-11-07

### Added

- Self-contained Linux and Windows releases.

## [0.1.0] - 2026-11-07

First release: download the audio of a YouTube video, keep the part you want, and play your songs.

[0.6.1]: https://github.com/khoryz666/ytcut/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/khoryz666/ytcut/compare/v0.5.2...v0.6.0
[0.5.2]: https://github.com/khoryz666/ytcut/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/khoryz666/ytcut/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/khoryz666/ytcut/compare/v0.4.4...v0.5.0
[0.4.4]: https://github.com/khoryz666/ytcut/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/khoryz666/ytcut/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/khoryz666/ytcut/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/khoryz666/ytcut/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/khoryz666/ytcut/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/khoryz666/ytcut/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/khoryz666/ytcut/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/khoryz666/ytcut/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/khoryz666/ytcut/releases/tag/v0.1.0
