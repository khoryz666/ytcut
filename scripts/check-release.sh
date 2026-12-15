#!/usr/bin/env bash
# Check that a release tag, Cargo.toml, Cargo.lock and CHANGELOG.md agree.
# The release workflow runs it first; scripts/release.sh runs it before tagging.
#
#   scripts/check-release.sh v0.5.0
set -euo pipefail

tag="${1:?usage: scripts/check-release.sh vX.Y.Z}"
cd "$(dirname "$0")/.."

fail() { echo "::error::$*" >&2; exit 1; }

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
[[ "$tag" == "v$version" ]] ||
    fail "Tag $tag does not match the version in Cargo.toml ($version)."

locked="$(awk '/^name = "ytcut"$/ { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock)"
[[ "$locked" == "$version" ]] ||
    fail "Cargo.lock has ytcut $locked, Cargo.toml has $version. Run cargo check and commit Cargo.lock."

grep -Eq "^## \[$version\] - [0-9]{4}-[0-9]{2}-[0-9]{2}$" CHANGELOG.md ||
    fail "CHANGELOG.md has no dated entry '## [$version] - YYYY-MM-DD'."

echo "$tag, Cargo.toml, Cargo.lock and CHANGELOG.md agree."
