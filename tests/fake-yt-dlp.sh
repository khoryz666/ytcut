#!/bin/sh
# A stand-in for yt-dlp in tests. What it does comes from the video id at
# the end of the link. FAKE_DIR holds the test's files.
for a; do
    # An update only leaves a mark, so tests can count them.
    [ "$a" = "-U" ] && { echo updated >> "$FAKE_DIR/updates"; exit 0; }
    last=$a
done
dir=.
prev=
for a; do
    [ "$prev" = "-P" ] && dir=$a
    prev=$a
done
id=${last##*/}
here=$(dirname "$0")
song() {
    cp "$here/fixtures/tone.m4a" "$dir/song.m4a"
    cp "$here/fixtures/cover.jpg" "$dir/song.jpg"
    echo "after_move:SAVED $dir/song.m4a"
}
fail() {
    echo "WARNING: something first" >&2
    echo "ERROR: [youtube] $id: $1" >&2
    exit 1
}
case $id in
okay*)
    echo "before_dl:TITLE Résumé — 東京"
    for p in "  0.0%" " 50.0%" "100.0%"; do echo "download:PROGRESS $p"; done
    song
    ;;
slow*)
    echo "before_dl:TITLE Slow Song"
    for p in 10 30 50 70 90; do
        echo "download:PROGRESS $p.0%"
        sleep 0.1
    done
    song
    ;;
hang*)
    echo "before_dl:TITLE Long Song"
    echo "download:PROGRESS 1.0%"
    # A child of its own, as ffmpeg would be.
    sleep 30 &
    echo $! > "$FAKE_DIR/child"
    : > "$dir/song.m4a.part"
    wait
    ;;
flaky*)
    n=$(cat "$FAKE_DIR/tries" 2>/dev/null || echo 0)
    n=$((n + 1))
    echo $n > "$FAKE_DIR/tries"
    [ $n -lt 3 ] && fail "Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>"
    echo "before_dl:TITLE Third Time"
    song
    ;;
private*) fail "Private video. Sign in if you've been granted access to this video" ;;
removed*) fail "Video unavailable. This video has been removed by the uploader" ;;
blocked*) fail "The uploader has not made this video available in your country" ;;
agegate*) fail "Sign in to confirm your age. This video may be inappropriate for some users." ;;
notabot*) fail "Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies for the authentication." ;;
offline*) fail "Unable to download webpage: <urlopen error [Errno 101] Network is unreachable>" ;;
diskful*) fail "unable to write data: [Errno 28] No space left on device" ;;
oldver*) fail "Requested format is not available. Use --list-formats for a list of available formats" ;;
stale*)
    # Out of date until updated once.
    [ -f "$FAKE_DIR/updates" ] || fail "Requested format is not available. Use --list-formats for a list of available formats"
    echo "before_dl:TITLE Fresh Again"
    song
    ;;
strange*) fail "Something unexpected happened" ;;
*) fail "unknown test id" ;;
esac
