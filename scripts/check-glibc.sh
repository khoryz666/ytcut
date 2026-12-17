#!/usr/bin/env bash
# Check that a Linux build runs on a glibc as old as the one given: no
# symbol it needs may come from a newer glibc. Weak symbols are left out,
# because the program runs without them.
#
#   scripts/check-glibc.sh target/release/ytcut 2.35
set -euo pipefail

bin="${1:?usage: scripts/check-glibc.sh BINARY MAX_GLIBC}"
max="${2:?usage: scripts/check-glibc.sh BINARY MAX_GLIBC}"

newer="$(objdump -T "$bin" |
    awk '$2 != "w" && match($0, /GLIBC_[0-9.]+/) { print substr($0, RSTART + 6, RLENGTH - 6), $NF }' |
    while read -r version symbol; do
        [[ "$(printf '%s\n%s\n' "$version" "$max" | sort -V | tail -n1)" == "$max" ]] ||
            echo "  $symbol needs glibc $version"
    done)"

if [[ -n "$newer" ]]; then
    echo "::error::$bin needs a glibc newer than $max:" >&2
    echo "$newer" >&2
    exit 1
fi
echo "$bin runs on glibc $max and newer."
