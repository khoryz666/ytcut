# How ytcut is built

![Architecture of ytcut. Three interfaces on the left: the terminal, the command line and the browser page. In the middle, the shared core with no I/O: app.rs holds the state, Msg, Effect and update(), queue.rs the play order, keys.rs, field.rs and text.rs the keys and text, and ui/ draws. Two runners use that one core. The native runner's main thread (term.rs, cli.rs) sends it Msg and carries out the Effect it returns with worker threads: audio.rs, library.rs, peaks.rs, downloads.rs with cut.rs, tools.rs, update.rs and control.rs, and store.rs on the main thread. Those reach the sound device, the music folder, the settings and cache files, yt-dlp, ffmpeg, GitHub, YouTube and a background ytcut over a local socket. The browser runner (web.rs with sim.rs and synth.rs) feeds the same core from page events and plays through Web Audio.](diagrams/architecture.drawio.svg)

**One core, two runners.** Everything ytcut decides is in `app.rs`: a `Msg` comes in, `update()` changes the state and returns a list of `Effect`, and `ui/` draws the state into cells. None of that touches a file, a thread or the clock, so the same code compiles for the terminal program and, as WebAssembly, for the demo on the website. Each runner only carries out effects and turns what happens into messages.

**From a key to sound.** The terminal thread reads a key and sends `Msg::Key` over the main channel. The main loop in `term.rs` calls `update()`. For `x`, the app asks `queue.rs` for a random song and returns `Effect::Play`. The loop hands that to `audio.rs`, whose thread opens the file with rodio and sends the samples to the sound device. It reports `Started` and the position back as messages, the loop calls `update()` again, and `render()` draws the new frame. When the song ends, `Ended` makes the app ask the queue for the next one.

**Outside programs.** Downloads run yt-dlp as a child process, one thread per job, and read its progress lines; `tools.rs` finds yt-dlp, ffmpeg and deno or fetches them from GitHub first. Pressing `b` saves a handover file and starts `ytcut play --handover` as a background player, which answers one JSON line per request on a local socket. Running `ytcut` again asks it for the song, place and queue over that socket, starts playing, and then tells it to stop.

![Flow of ytcut in three lanes: you, ytcut and outside programs. Start: run ytcut, take over from a running background player or open paused at the last song. Play: Enter or x builds the order; a file that cannot be played is skipped with a message; the sound device plays; queue, shuffle and repeat pick the next song until the last. Add: paste a link, yt-dlp looks it up, set start and end; invalid times go back to the form; missing helpers are fetched from GitHub; yt-dlp downloads and ffmpeg converts; the song is tagged and moved into the music folder, and any failure shows a message. Cut: mark start and end, listen, and ffmpeg saves the part as a new song. Leave: q saves the state and stops; b hands the song to a background player that keeps playing.](diagrams/flow.drawio.svg)

| Module | What it does |
|---|---|
| `src/app.rs`, `src/app/cut.rs` | State, `Msg`, `Effect`, `update()`; cutting a song by ear |
| `src/queue.rs` | Play order, shuffle, repeat and history |
| `src/keys.rs` | The key table, used both to handle keys and to list them |
| `src/field.rs`, `src/text.rs` | Text fields; widths in terminal cells, names and times |
| `src/ui/` | `render()` and `draw()`: the list, the drawer, the waveform, the colours |
| `src/native/term.rs` | The interface loop in the terminal |
| `src/native/cli.rs` | Command line: `add`, `cut`, `play`, `status` and the rest; the background player's loop |
| `src/native/audio.rs` | Playback engine on its own thread |
| `src/native/library.rs` | Reads and watches the music folder; tags, renames, deletes |
| `src/native/peaks.rs` | Waveforms, computed on their own thread and cached |
| `src/native/downloads.rs`, `src/native/cut.rs` | yt-dlp lookups and downloads; saving a part with ffmpeg |
| `src/native/tools.rs` | Finds, fetches and checks yt-dlp, ffmpeg and deno |
| `src/native/store.rs` | Settings, saved state and cache folders |
| `src/native/control.rs`, `src/native/background.rs` | The background player's socket, and starting it |
| `src/native/update.rs`, `src/native/doctor.rs` | Daily release check; `ytcut doctor` |
| `demo/` | The browser runner: `web.rs` (page, Web Audio), `sim.rs` (pretend files and downloads), `synth.rs` (music) |
| `site/` | The website around the demo |

The diagrams are `.drawio.svg` files: open them in [draw.io](https://app.diagrams.net) to edit, and `scripts/check-diagrams.sh` checks them in CI.
