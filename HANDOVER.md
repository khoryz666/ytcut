# Handover: ytcut 0.5.0 on the `next` branch

## What works now

All twelve tasks are done on `next`, one commit each or a few, with notes in PROGRESS.md. The version is 0.5.0 and its changelog entry is written. From a clean clone, every check in AGENTS.md passes: fmt, clippy (also for Windows), 138 tests, the WebAssembly build of the core, the I/O grep, `scripts/check-diagrams.sh`, `cargo publish --dry-run`, `nix flake check`, and in `demo/` and `site/` the demo's checks, the website build and its Playwright tests.

- **The player:** new interface, random play, queue, shuffle and repeat, cutting by ear, downloads with a start and an end, helper programs fetched and checked, background play with handover, `ytcut doctor`.
- **Releases:** `scripts/release.sh` prepares a release; GitHub Actions builds, attests, releases and publishes to crates.io.
- **Nix:** the flake builds and brings yt-dlp, ffmpeg and deno.
- **Website:** `site/` with the real interface running as a demo, published from release tags.
- **Docs:** docs/ARCHITECTURE.md with two plain black-and-white diagrams, checked in CI.
- **Inspection:** INSPECTION.md lists what was fixed and five small things left.
- **nixpkgs:** `nix/nixpkgs/package.nix`, prepared and not submitted.

## What I could not test

- The GitHub workflows themselves (CI, Release, Website, Dependabot): they only run on GitHub.
- macOS, Windows and Arm Linux builds and runs, and Nix on macOS and Arm.
- Real sound and real downloads from YouTube: there is no speaker or YouTube access here. Playback ran against a silent sound server, downloads against a fake yt-dlp.
- A clean Debian container: its package servers are not reachable here. The install was done from a clean clone instead, and a clean Ubuntu container was used in task 8.
- Over ssh, a folder without read permission, and `nixpkgs-review`.

## What only you can do, in this order

1. **Get the branch.** I can't push, so the work comes as a git bundle. In your clone of ytcut:
   ```sh
   git fetch /path/to/ytcut-next.bundle next:next
   git log --oneline main..next | wc -l     # 37 commits, all by hongye
   git push -u origin next
   ```
2. **Merge it.** Open a pull request from `next` to `main` on GitHub and wait for CI, or merge by hand: `git checkout main && git merge --ff-only next && git push origin main`.
3. **Pages.** Settings → Pages → Build and deployment → Source: **GitHub Actions**. Do this before the first release, or the Website workflow cannot deploy.
4. **The `release` environment and crates.io account:** RELEASING.md, "One-time setup", steps 1, 4 and 5.
5. **Release.** On `main`: `scripts/release.sh 0.5.0`, then `git push origin main v0.5.0`. Watch the Release and Website workflows on the Actions tab.
6. **First crates.io publish, by hand** (trusted publishing only works for a crate that exists): from the tagged commit, `cargo login`, `cargo publish --locked`, then delete the token on crates.io. Release will skip its own publish of this version.
7. **Trusted publishing:** RELEASING.md, "One-time setup", step 3. From 0.5.1 on, releases publish by themselves.
8. **Check the release:** the files and checksums on the release page, `cargo install ytcut --locked` on another machine, `nix run github:khoryz666/ytcut`, and the website at https://khoryz666.github.io/ytcut/.
9. **Remove the old website** once the new one is live: `git rm -r docs/index.html docs/demo.js docs/style.css docs/fonts docs/zh docs/favicon.svg docs/logo.svg docs/wordmark.svg docs/preview.png`, keeping `docs/ARCHITECTURE.md` and `docs/diagrams/`, and commit.
10. **Do the "You check" lines** in PROGRESS.md that need eyes and ears: listen with headphones, use it on your phone and laptop, open the diagrams in draw.io, read INSPECTION.md.
11. **nixpkgs, later.** Wait until ytcut has users of its own; nixpkgs prefers that someone else submits it. Then:
    1. Search https://github.com/NixOS/nixpkgs/pulls?q=ytcut for an open pull request.
    2. In a fork of nixpkgs, add yourself to `maintainers/maintainer-list.nix` (name, `github = "khoryz666"`, and your numeric `githubId` from `https://api.github.com/users/khoryz666`) in its own commit, `maintainers: add khoryz666`.
    3. Copy `nix/nixpkgs/package.nix` to `pkgs/by-name/yt/ytcut/package.nix`, put your handle in `maintainers`, and run `nix-shell -p nix-update --run "nix-update ytcut --version 0.5.0"` to fill in `hash`.
    4. Build and test: `nix-build -A ytcut`, `./result/bin/ytcut --version`, `nixfmt pkgs/by-name/yt/ytcut/package.nix`, `nix-shell -p nixpkgs-review --run "nixpkgs-review wip"`.
    7. After it is merged, check the update script once: set `version` to an older tag in a local checkout and run `nix-update ytcut`.
