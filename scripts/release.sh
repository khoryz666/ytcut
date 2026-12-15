#!/usr/bin/env bash
# Prepare a release: bump the version, run every check, commit and tag.
# It never pushes; it prints the push command for you to run.
#
#   scripts/release.sh 0.5.0
set -euo pipefail

die() { echo "release: $*" >&2; exit 1; }

version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: scripts/release.sh X.Y.Z"
tag="v$version"

cd "$(git rev-parse --show-toplevel)"

[[ -z "$(git status --porcelain)" ]] || die "you have uncommitted changes; commit or stash them first"
branch="$(git rev-parse --abbrev-ref HEAD)"
[[ "$branch" == main ]] || die "you are on '$branch'; releases are made from main"

git fetch --quiet origin main --tags || die "could not reach origin"
behind="$(git rev-list --count HEAD..origin/main)"
[[ "$behind" == 0 ]] || die "main is $behind commit(s) behind origin/main; pull first"

git rev-parse -q --verify "refs/tags/$tag" >/dev/null && die "tag $tag already exists"

current="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
newest="$(printf '%s\n%s\n' "$current" "$version" | sort -V | tail -n1)"
[[ "$version" != "$current" && "$newest" == "$version" ]] ||
    die "$version is not greater than the current version $current"

if [[ -f CHANGELOG.md ]]; then
    grep -q "^## \[$version\]" CHANGELOG.md || die "CHANGELOG.md has no entry for $version"
fi

sed -i.bak "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml && rm -f Cargo.toml.bak
cargo check --quiet

cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo publish --dry-run --locked --allow-dirty

git add Cargo.toml Cargo.lock
git commit --quiet -m "chore: release $version"
git tag -a "$tag" -m "ytcut $version"

echo
echo "Committed and tagged $tag. Nothing has been pushed. To publish the release, run:"
echo
echo "    git push origin main $tag"
