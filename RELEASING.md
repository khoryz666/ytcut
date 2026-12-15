# Releasing ytcut

## Every release

1. On `main`, up to date with GitHub, write the changes under a new heading in `CHANGELOG.md`: `## [X.Y.Z] - unreleased`, in words users understand, and commit it.
2. Run `scripts/release.sh X.Y.Z`. It sets the version in `Cargo.toml` and `Cargo.lock` (unless it is already X.Y.Z), puts today's date in the changelog heading, runs every check and `cargo publish --dry-run`, commits "Release X.Y.Z" and tags `vX.Y.Z`. It pushes nothing.
3. Push: `git push origin main vX.Y.Z`.
4. The Release workflow then, each step only if the one before passed:
   1. checks that the tag, `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md` agree;
   2. runs all CI checks;
   3. builds Linux (x86-64 and Arm), macOS (Apple silicon) and Windows (x86-64);
   4. creates the GitHub release with those files, `SHA256SUMS`, build attestations and the changelog entry as notes;
   5. publishes to crates.io, last, because a crates.io version can never be replaced. It waits for approval if the `release` environment asks for it.
5. Check the [release page](https://github.com/khoryz666/ytcut/releases) and [crates.io](https://crates.io/crates/ytcut).

If a step fails before crates.io, fix it on `main`, delete the tag (`git push origin :vX.Y.Z` and `git tag -d vX.Y.Z`) and the GitHub release if one was made, then start again at step 2. After crates.io, the version is gone for good: release X.Y.Z+1.

## One-time setup

1. **crates.io account.** Sign in at <https://crates.io> with GitHub, verify your email, and create an API token with the "publish-new" scope under Account Settings → API Tokens.
2. **First publish, by hand.** crates.io accepts trusted publishing only for a crate that exists. From the tagged release commit: `cargo login` (paste the token), then `cargo publish --locked`. Delete the token on crates.io afterwards. The workflow sees that this version is already there and skips its publish step.
3. **Trusted publisher.** On crates.io, open ytcut → Settings → Trusted Publishing → Add: repository owner `khoryz666`, repository `ytcut`, workflow `release.yml`, environment `release`.
4. **GitHub environment.** In the repository: Settings → Environments → New environment `release`. Under deployment branches and tags, allow only tags matching `v*`. Add yourself as a required reviewer if every publish should wait for your click.
5. **Actions may open pull requests** (for the monthly `flake.lock` update): Settings → Actions → General → Workflow permissions → allow GitHub Actions to create pull requests.
