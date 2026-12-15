# ytcut: standing rules for agents

Read this before every task in this repository. `PROMPTS.md` holds the individual tasks; this file holds what is true across all of them. If a task and this file disagree, follow the task and mention the conflict.

## What ytcut is

A terminal music player for a folder of audio files, with a YouTube downloader that can keep only part of a song.

The person it is for opens a terminal, starts music in one or two key presses, and goes back to work. Sometimes they paste a YouTube link, keep the part they want, and play it. Everything happens from the keyboard, inside the terminal.

Use that to settle decisions. In order of importance:

1. Starting music is instant and obvious, including "just play something random".
2. Nothing ever looks broken: no dead keys, clipped text, silent failures or stuck messages.
3. It looks like one person designed it.
4. Downloading and cutting work the first time.

**Out of scope:** playlists as files, lyrics, streaming without downloading, accounts, scrobbling, plugins, equaliser, image protocols, spectrum visualisers. Do not add them, and do not leave stubs for them.

## Architecture

One published crate, `ytcut`, containing a library and a binary, plus an unpublished browser demo.

```
src/lib.rs          crate root; `native` modules are behind a cargo feature
src/app.rs          App state, Msg, Effect, update(); no I/O (app/cut.rs: cutting by ear)
src/queue.rs        play order, shuffle, repeat, history; pure
src/keys.rs         the key table; pure
src/field.rs        text fields; pure
src/text.rs         widths in terminal cells, names, times; pure
src/ui/             render(&App, &mut Frame) and draw(); pure
src/native/         audio, downloads, tools, library scan, config, CLI, terminal loop
src/main.rs         thin binary; requires the `native` feature
demo/               browser demo; excluded from the workspace, has its own Cargo.lock
site/               the website around the demo, built with trunk; docs/ holds the old site until the first deploy
docs/diagrams/      architecture.drawio.svg and flow.drawio.svg, explained in docs/ARCHITECTURE.md
```

Rules that keep it working:

- `app`, `queue`, `keys`, `field`, `text` and `ui` must compile for `wasm32-unknown-unknown` with `--no-default-features`. No threads, files, processes, environment variables or sockets there.
- `std::time::Instant::now()` and `SystemTime::now()` panic on that target. Time and random seeds enter through messages or parameters, never by asking the system.
- The UI never blocks. Network, disk scans, decoding and child processes run on worker threads and report back through a channel as `Msg`.
- State changes happen in `update()`. Rendering reads state and changes nothing.
- The browser demo uses the same `app` and `ui` code as the real program.
- A change that adds, removes or renames a module, thread, outside program or user-visible step also updates the diagrams, in the same commit. Edit them with draw.io, never by hand in the SVG, and run `scripts/check-diagrams.sh`.

## Interface design

This is the reference. Do not restyle it from task to task. `design/` holds all fifteen screens as image, text and coloured text; start with `design/README.md`. The columns, rows and wording there are exact at the sizes shown; adapt them to other sizes with the rules below.

**The idea.** Tape was edited by cutting it at an angle with a blade. One common convention marked the head with green leader and the tail with red. ytcut borrows that: a slanted cut, green where the kept part starts, red where it ends. The slash appears only where something is cut, and in the logo. It is never decoration.

**Layout.** The list is the screen. The playing song sits under it, hints at the bottom. Three-column margin left and right. Nothing has a border: alignment, empty rows and background shade do the separating.

```

   ytcut                                                                                142 songs

   Paper Lanterns                                       Odd Harbour                          4:03
   Station After Rain                                   Mira Lindqvist                       3:43
 ▍ Low Tide Radio                                       Marrow & Pine                        3:32
   Every Window Lit                                     Sable Court                          4:18
   Rain on a Tin Roof                                                                       58:10
   Kopi and Static                                      Night Bus 101                        2:57
   Glasshouse                                           Ilse Maren                           5:26
   Last Ferry Out                                       Southbound Radio                     4:09
   The Long Way to the Ferry Terminal, Live at the Ol…  Odd Harbour                          7:44
   Second Sleep                                         Havel Duo                            3:08
   Copper Wire                                          Sable Court                          3:51
   Slow Elevator                                        Night Bus 101                        2:40
   North of Here                                        Ilse Maren                           4:34
   Marble                                               Tanuki Press                         3:19
   Saltwater                                            Marrow & Pine                        4:47
   Letters Home                                         Havel Duo                            6:02
   Half Past Orange                                     Tanuki Press                         3:36


   Low Tide Radio   Marrow & Pine                                           then Every Window Lit
                                   ▆▃  ▆▂ ▃▄▁ ▁               ▂▄▅ ▃█▁ ▁▇▄ ▂▃▃ ▄█▆
              ▂▃▁ ▄▅▄ ▂▃▃ ▄▅▁ ▃▄█▄▇██▄███▆███▅█▃▂▁▂▃▄ ▃▄▃▁▂▄▂ ███▅███▃███▄███▃███ ▄▂▁ ▃▃▄
   ▆▅▄▅▆▅▄▆▇▅▇███▇███████████████████████████████████▇███████████████████████████████████▇▄▄▄▃▄▄▅
   1:24                                                                                      3:32

   space pause    x play random    / search    a add    ? all keys
```

**The drawer.** Add, cut, search, rename, settings and confirmations open in one place: a full-width area in `SHEET` that rises from the bottom and covers the player. The list stays visible above it. There are no floating boxes anywhere. Only the key page replaces the whole screen.

```

   ytcut                                                                                142 songs

   Paper Lanterns                                       Odd Harbour                          4:03
   Station After Rain                                   Mira Lindqvist                       3:43
 ▍ Low Tide Radio                                       Marrow & Pine                        3:32
   Every Window Lit                                     Sable Court                          4:18
   Rain on a Tin Roof                                                                       58:10
   Kopi and Static                                      Night Bus 101                        2:57
   Glasshouse                                           Ilse Maren                           5:26
   Last Ferry Out                                       Southbound Radio                     4:09
   The Long Way to the Ferry Terminal, Live at the Ol…  Odd Harbour                          7:44
   Second Sleep                                         Havel Duo                            3:08


   Cut  Low Tide Radio   Marrow & Pine                                         keeps 2:15 of 3:32

                 ╱                 ▅   ▅   ▁                   ▂▂  █   ▇     ╱ █▄
                ╱               ▂ ▁██ ▃█▆ ██▄ ▄               ▆██ ██▄ ▅████ ╱ ███
               ╱   ▆▃  ▃▂ ▄▆  ▃▄█▄███▅███▇███▅█▃▁  ▂▃ ▃▅▂ ▁▄▁ ███▅███▃████ ╱ ████ ▃   ▂▂▃
   ▂   ▁▁ ▂▄  ╱ █████▅███▅██▇▅███████████████████▆███▄███▇███▆███████████ ╱ █████▅███▆███▄
   ██▆███▇██ ╱ █████████████████████████████████████████████████████████ ╱ ███████████████▇▇▆▅▆▇█
            0:27.0                                                      2:42.4



   i start here    o end here    ← → nudge    z zoom

   space listen    Enter save as new song    Esc close
```

```

   ytcut                                                                                142 songs

   Paper Lanterns                                       Odd Harbour                          4:03
   Station After Rain                                   Mira Lindqvist                       3:43
 ▍ Low Tide Radio                                       Marrow & Pine                        3:32
   Every Window Lit                                     Sable Court                          4:18
   Rain on a Tin Roof                                                                       58:10
   Kopi and Static                                      Night Bus 101                        2:57
   Glasshouse                                           Ilse Maren                           5:26
   Last Ferry Out                                       Southbound Radio                     4:09
   The Long Way to the Ferry Terminal, Live at the Ol…  Odd Harbour                          7:44
   Second Sleep                                         Havel Duo                            3:08


   Add from YouTube                                                              Found, 3:43 long

   Link     https://youtu.be/q8Zr2mVx0aE
   Title    Blue Ticket
   Artist   Odd Harbour

   Keep     0:32 to 2:41                                                             2:09 of 3:43

   ─────────────╱█████████████████████████████████████████████████████╱──────────────────────────
   0:00                                                                                      3:43



   Enter download    Tab next field    Esc close
```

**The waveform is the one thing that stands out.** It is the real shape of the song, it is the progress bar, and it is where cuts are made. Three rows tall from 24 rows up, one row below that, five rows in the cut drawer. A cut is a diagonal of `╱` through all rows, with one empty cell on each side; columns it crosses take the height of their nearest uncrossed neighbour, so that no loose blocks remain beside it.

**Colour.** Fixed jobs, no others, no gradients.

| Token | RGB | Job |
|---|---|---|
| `BG` | 35, 26, 23 | background |
| `SHEET` | 47, 36, 31 | drawer background |
| `SELECT` | 64, 49, 42 | selected row, active field |
| `TEXT` | 239, 230, 218 | titles, keys, the part being kept |
| `MUTED` | 171, 154, 139 | artist, times, hints |
| `WAVE` | 125, 104, 91 | waveform not yet played |
| `DIM` | 87, 69, 59 | audio that will be cut away, unfinished progress; never text |
| `ACCENT` | 143, 184, 222 | what is playing: title, bar in the margin, played waveform, text cursor |
| `HEAD` | 147, 196, 125 | start of the kept part |
| `TAIL` | 240, 138, 117 | end of the kept part, errors, deleting |

Text colours must keep a contrast ratio of at least 4.5:1 on `BG`, `SHEET` and `SELECT`; add a unit test for it. Colour is never the only signal: the playing row is also bold with a `▍` in the margin, and both ends of a cut show their time. If `NO_COLOR` is set, use reverse for the selected row. If the terminal lacks truecolor, map to the nearest 256-colour values.

**Logo.** A play triangle with one 45° slice through it. Files are in `assets/logo/`. Use them as they are: no redrawing, outline, shadow, rotation or other colours. In the terminal it appears once, on the empty-library screen, drawn with half blocks as in `design/empty.txt`. The header is the plain word `ytcut` in bold.

**Text.**

- Measure width in terminal cells with `unicode-width`, never `chars().count()`. Titles come from YouTube, so wide characters and emoji do occur and must not break the columns.
- Show a song as title and artist: from its tags if present, otherwise from the file name without extension, trailing `[videoId]`, or `(Official Video)`-style suffixes. Never rename the file to achieve this.
- One row per song. Cut long text with `…`. Times are right-aligned.
- No emoji. Do not use a symbol where a word fits.

**Sizes.** Must look right at 60×16, 80×24, 100×30 and 200×50. Below 72 columns drop the artist column from the list. From 110 columns up, `Tab` shows the next songs on the right as in `design/next.txt`. Below 16 rows drop the hints, then the header. Below 40×10 show one line asking for a larger window.

**Keys.**

| Key | Action |
|---|---|
| `↑` `↓` `j` `k`, `PgUp` `PgDn`, `g` `G` | move |
| `Enter` | play this song, then continue through the list |
| `space` | pause or resume |
| `n` `p` | next, previous |
| `←` `→` | seek 5 s; with `Shift`, 30 s |
| `-` `+` (and `=`) | volume |
| `x` | play random: shuffle the whole library and start now |
| `s` | shuffle on or off |
| `r` | repeat: off, all, one |
| `/` | search as you type |
| `a` | add from YouTube |
| `c` | cut the selected song |
| `e` | play the selected song next |
| `Tab` | show or hide the queue |
| `R` | rename |
| `d` | delete, with confirmation; in the queue, remove |
| `,` | settings |
| `b` | leave the interface, keep the music playing |
| `?` | all keys |
| `Esc` | close the overlay or clear the search; never quits |
| `q` `Ctrl+C` | quit |

In any text field every printable key types its character. Shortcuts never fire while a field has focus.

## Writing style

Applies to interface text, README, website, commit messages and changelog.

- Say what happened and what to do next: "Video is private. Try another link.", not "Error: download failed".
- Sentence case, short sentences, plain verbs.
- Do not use: seamless, effortless, powerful, blazing, beautiful, modern, sleek, elegant, robust, supercharge, unleash, "just works", "your music, your way", exclamation marks, or slogans in groups of three.
- Claim only what a test or a command you ran demonstrates.
- Comments explain why, when the reason is not obvious. Delete comments that repeat the code.

## Code style

- No `#[allow(dead_code)]`. Unused code is deleted.
- No `unwrap()` or `expect()` outside tests unless a comment states why it cannot fail.
- Errors the user can act on reach the interface as a sentence. Never discard one with `let _ =` unless a comment says why that is safe.
- Prefer deleting code to adding options. Ask before adding a dependency that brings in more than a handful of transitive crates.

## Checking your work

Every task ends with all of these passing:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo check --lib --no-default-features --target wasm32-unknown-unknown   # from task 2 onward
```

Then use the program, because passing tests do not show that a screen looks right. Drive the real binary in tmux and read what it draws:

```sh
export T="tmux -L ytcut-check"
$T new-session -d -s y -x 100 -y 30 "env XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) COLORTERM=truecolor target/debug/ytcut --out /path/to/test-songs"
$T send-keys -t y x
$T capture-pane -p -t y
$T kill-server
```

- Always use temporary config and data directories. Never touch the developer's real settings or music.
- Without a sound card, point ALSA at its null device with an `.asoundrc` in a temporary `HOME` containing `pcm.!default { type null }`. The null device does not run in real time, so never judge timing with it; test timing with the fake clock.
- Create test songs with `ffmpeg -f lavfi -i sine=...`. Include a title with wide characters, a title over 100 characters, a file with no tags, and a corrupt file.
- Use a fake `yt-dlp` shell script for success, progress, failure and slow-network cases. Do not contact YouTube in automated tests.

## Reporting

End each task with: what changed for the user, the commands you ran with their real results, screen captures of any interface you changed, and anything unfinished or unverified. Do not write "everything works". If something could not be tested, say which thing and why.

Make small commits with conventional prefixes (`fix:`, `feat:`, `refactor:`). Do not push, tag, publish or open pull requests unless the task says so.
