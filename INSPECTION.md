# Inspection of 0.5.0

Done by driving the release build in tmux against a test folder (invented songs with non-Latin and emoji names, a 240-character name, a broken file, and a 5,000-song folder), with PulseAudio's null output as the sound device. Ordered by how much a user would mind. Everything here was reproduced.

## Fixed

1. **`e` did not play next after going back.** Repro: play, `n`, `p`, select a song, `e`. The message said "… plays next.", but the song left with `p` played first. Now songs added with `e` come before songs left with `p`. Test: `queue::tests::an_added_song_plays_next_also_after_going_back`.
2. **The Next list showed songs twice after `p`.** Repro: play from the top, `n`, `n`, `p`, `p`, Tab. The two songs left behind were listed again in the rest of the order, though they do not play twice. Test: `queue::tests::going_back_does_not_list_a_song_twice`.
3. **A deleted music folder stayed on screen.** Repro: open a folder, delete it in another terminal. The list kept showing songs that were gone. Now the list empties within two seconds and shows the empty screen. Test: `native::library::tests::a_folder_removed_while_watched_empties_the_list`.
4. **A search kept with Enter was invisible.** Repro: `/`, type, Enter. The list showed one song and the header still said "7 songs". The header now says "1 of 7 songs" until Esc. Test: `ui::tests::a_kept_search_shows_how_many_songs_it_shows`.
5. **README commands that fail.** "Quick commands" listed `ytcut play --repeat` (no such option) and `ytcut list [DIR]` (no such argument). Fixed, and a test now parses every line of that block: `native::cli::tests::readme_quick_commands_parse`.
6. **Two sizes for ffmpeg.** The cut drawer and README said about 80 MB; the download is 65 MB, as the README's first-run section says. Wording only, no test.
7. **Website steps mixed two things.** "Keep the part you want" said to press `i` and `o` after pasting a link; those keys only work when cutting a song you have. The steps now describe `c`, and one sentence says how to keep part of a YouTube video. Wording only.
8. **"ytcut: ytcut is already open in another terminal."** The name was said twice. Now "ytcut: already open in another terminal".
9. **AGENTS.md and .gitignore.** AGENTS.md's file list missed `keys.rs`, `field.rs`, `text.rs` and `app/cut.rs` and still described `docs/demo.js`; `.gitignore` still listed a `src/web/` build. Both updated.

## Not fixed (small)

- `--out` is listed under `ytcut stop`, `pause`, `next`, `status` and `completions`, where it changes nothing, because it is a global option.
- `ytcut doctor` installed with Nix names the program `.ytcut-wrapped`, the file behind Nix's wrapper.
- Choosing a folder that does not exist in settings is accepted and shows "No songs in … yet". A download creates it, so this may be what you want, but a typo is not pointed out.
- If the state file cannot be written when quitting, nothing says so; ytcut then opens without the last song.
- A cut's name rounds the start and end on their own (`0.03-0.07`) while the drawer shows the rounded length (`keeps 0:03`).

## Nothing serious found

Every key in the main view, search, the Next list, add, cut, rename, delete, settings and the key page; 40x10, 60x16, 300x80 and constant resizing while playing; TERM=linux and NO_COLOR=1; a broken file (skipped with a message); a file deleted while playing (moves to the next song); 5,000 songs (listed at once, 17 MB of memory after 600 `n` presses); kill -9 of the interface and of the background player, then starting again; two copies at once; the sound server stopped while playing (pauses, says so, space resumes after it is back); `b`, `ytcut status`, `pause`, `play`, `next`, then `ytcut` taking over. The diagrams and docs/ARCHITECTURE.md were drawn from this code in task 10 and still match.

## Could not test here

- `cargo install --path . --locked` in a clean Debian container: Debian's package mirrors are not reachable from this machine. It was run from a clean clone with a fresh install root instead, and `nix build` and `nix run . -- doctor` were run from a clean clone.
- Downloads from YouTube (no network, network lost halfway, disk full, five links at once): YouTube is not reachable here. With YouTube unreachable the add drawer says "No connection to YouTube. Check the network, then try again." The download paths are covered by the fake-downloader tests.
- A folder without read permission: the tests run as root, who can read everything.
- Over ssh, inside tmux on a real terminal, and real sound: the screen was checked through tmux only, and nobody listened.
- Eight hours of playback: memory was watched over 600 song changes instead.
