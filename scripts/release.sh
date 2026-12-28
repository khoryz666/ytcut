#!/usr/bin/env bash
# Prepare a release: set the version (unless it is already set), date its
# changelog entry, run every check, commit and tag. It never pushes; it
# prints the push command for you to run. See "Release" in the README.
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
# The version may already be set (prepared on a branch); otherwise it must grow.
[[ "$newest" == "$version" ]] ||
    die "$version is lower than the current version $current"

grep -q "^## \[$version\]" CHANGELOG.md ||
    die "CHANGELOG.md has no entry for $version; write one first, as "## [$version] - unreleased""

if [[ "$version" != "$current" ]]; then
    sed -i.bak "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml && rm -f Cargo.toml.bak
fi
cargo check --quiet
# The website builds the demo with --locked, so its lockfile must follow too.
(cd demo && cargo update --quiet -p ytcut)
today="$(date -u +%Y-%m-%d)"
sed -i.bak "s/^## \[$version\] - unreleased$/## [$version] - $today/" CHANGELOG.md && rm -f CHANGELOG.md.bak
scripts/check-release.sh "$tag"

cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo publish --dry-run --locked --allow-dirty

git add Cargo.toml Cargo.lock demo/Cargo.lock CHANGELOG.md
git commit --quiet -m "Release $version"
git tag -a "$tag" -m "ytcut $version"

echo
echo "Committed and tagged $tag. Nothing has been pushed. To publish the release, run:"
echo
echo "    git push origin main $tag"
