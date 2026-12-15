# ytcut screens

Every screen exists three times, with the same name:

- `.png` shows how it must look
- `.txt` gives the exact columns, rows and wording
- `.ans` is the same in colour for a terminal: `cat design/library.ans` (the window must be at least as wide as the screen)

The `.ans` files carry the exact foreground and background colour of every cell, so a test can compare them with ratatui's `TestBackend`.

| Screen | Size | Shows | Built in task |
|---|---|---|---|
| `library` | 100x30 | the main screen, playing | 4 |
| `next` | 140x34 | wide window with the next songs, and a running download | 4, 5 |
| `search` | 100x30 | filtering while typing | 4 |
| `keys` | 100x30 | all keys | 4 |
| `settings` | 100x30 | settings drawer | 4 |
| `rename` | 100x30 | rename drawer | 4 |
| `delete` | 100x30 | delete confirmation | 4 |
| `failed` | 100x30 | an error message in place of the hints | 4 |
| `empty` | 100x30 | first run, no songs | 4 |
| `small` | 60x16 | the main screen in a small window | 4 |
| `small_next` | 60x16 | the next songs in a small window | 4 |
| `add` | 100x30 | adding a song, with the part to keep | 5 |
| `helpers` | 100x30 | first download, fetching helper programs | 5, 7 |
| `cut` | 100x30 | cutting on the waveform | 6 |
| `small_cut` | 60x16 | cutting in a small window | 6 |

Songs, artists, sizes and the link are invented. The waveform heights are examples; real ones come from the audio. The moving parts can be tried in `docs/index.html`, served with `python3 -m http.server -d docs`.
