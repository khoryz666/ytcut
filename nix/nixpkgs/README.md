# ytcut for nixpkgs

`package.nix` here is ready to copy to `pkgs/by-name/yt/ytcut/package.nix` in a checkout of nixpkgs. Nothing has been submitted. nixpkgs suggests waiting until someone other than the author submits a package, so do this once ytcut has users of its own. The steps are in HANDOVER.md.

It was checked against nixpkgs master of 2026-12-15 (`09dc63da`), with the source files of this branch standing in for the `v0.5.0` tag, which does not exist yet: the build, all tests and the version check passed, and nixfmt 1.5.0 changed nothing. `hash` is empty on purpose, because the tag will point at the release commit; `nix-update ytcut --version 0.5.0` fills it in, and `cargoHash` stays as it is as long as Cargo.lock does not change.

## What each line does

- `{ lib, stdenv, … }:` The things the recipe needs from nixpkgs. Everything listed is used below; nothing else is asked for.
- `rustPlatform.buildRustPackage (finalAttrs: { … })` Build a Rust program with Cargo. `finalAttrs` lets the recipe refer to its own final values, such as the version, so that an override of the version also changes the tag and the changelog link.
- `pname = "ytcut";` and `version = "0.5.0";` The package's name and version.
- `src = fetchFromGitHub { owner; repo; tag = "v${finalAttrs.version}"; hash; }` Download the source of the release tag from GitHub. `hash` is the checksum of those files, so the build fails if the tag is ever changed.
- `cargoHash` The checksum of all the Rust libraries listed in Cargo.lock, which Nix downloads ahead of the build, because the build itself has no network.
- `nativeBuildInputs` Tools used while building: `pkg-config` finds the ALSA sound library, `makeBinaryWrapper` makes the small wrapper program described below, `installShellFiles` puts completions and the man page in the right places.
- `buildInputs = lib.optionals stdenv.hostPlatform.isLinux [ alsa-lib ];` The sound library to link against, only on Linux. macOS has Core Audio built in.
- `nativeCheckInputs = [ ffmpeg-headless ];` The tests that cut songs run only when ffmpeg is there, so it is given to the tests. Without it they are skipped, not failed.
- `postInstall` After installing: when the build machine can run the program (not when cross-compiling), ask ytcut itself for bash, zsh and fish completions and for its man page, and install them.
- `wrapProgram $out/bin/ytcut --suffix PATH : …` Replace `bin/ytcut` with a small program that adds yt-dlp, ffmpeg and deno from nixpkgs to the end of PATH and then starts the real ytcut. ytcut then never downloads its own copies. `--suffix` (not `--prefix`) means copies the user installed themselves come first. nixpkgs' yt-dlp already uses this same ffmpeg-headless and deno, so they add nothing to the download.
- `nativeInstallCheckInputs = [ versionCheckHook ];` and `doInstallCheck = true;` After installing, run `ytcut --version` and check that it prints 0.5.0.
- `passthru.updateScript = nix-update-script { };` Tells the update bot (r-ryantm) how to update the package: find the newest release tag and recompute both hashes.
- `meta.description` One line for search results. nixpkgs' rules: capital letter, no article, no full stop, does not name the package.
- `meta.homepage`, `meta.changelog` Where to read about the program and about this version.
- `meta.license = lib.licenses.mit;` Matches `license = "MIT"` in Cargo.toml and the LICENSE file.
- `meta.maintainers = with lib.maintainers; [ ];` Your handle goes here once your maintainer entry exists (see HANDOVER.md).
- `meta.mainProgram = "ytcut";` What `nix run nixpkgs#ytcut` starts.
- `meta.platforms = lib.platforms.linux ++ lib.platforms.darwin;` Linux and macOS. Windows is not a Nix platform.

## Questions reviewers may ask

- *Why the wrapper?* Without it ytcut downloads yt-dlp, ffmpeg and deno into the user's home on first use, which a Nix package should not need.
- *Why ffmpeg-headless?* ytcut only cuts and converts audio; the headless build has no display libraries and is what nixpkgs' yt-dlp uses.
- *Do the tests use the network?* No. yt-dlp is replaced by small shell scripts in the tests, and the sound tests need no device.
