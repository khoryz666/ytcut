# ytcut, built from this repository. The flake calls this file; it is kept
# separate so that the same recipe can be read without the flake.
{
  lib,
  stdenv,
  rustPlatform,
  pkg-config,
  alsa-lib,
  makeWrapper,
  installShellFiles,
  yt-dlp,
  ffmpeg-headless,
  deno,
  src,
  version,
}:

rustPlatform.buildRustPackage {
  pname = "ytcut";
  inherit version src;

  cargoLock.lockFile = "${src}/Cargo.lock";

  nativeBuildInputs = [
    pkg-config
    makeWrapper
    installShellFiles
  ];
  buildInputs = lib.optionals stdenv.hostPlatform.isLinux [ alsa-lib ];

  # The tests use /bin/sh scripts in place of yt-dlp and need no network.
  # Cutting tests run only where ffmpeg is on PATH.
  nativeCheckInputs = [ ffmpeg-headless ];

  postInstall =
    lib.optionalString (stdenv.buildPlatform.canExecute stdenv.hostPlatform) ''
      installShellCompletion --cmd ytcut \
        --bash <($out/bin/ytcut completions bash) \
        --zsh <($out/bin/ytcut completions zsh) \
        --fish <($out/bin/ytcut completions fish)
      $out/bin/ytcut man > ytcut.1
      installManPage ytcut.1
    ''
    + lib.optionalString stdenv.hostPlatform.isLinux ''
      install -Dm444 assets/ytcut.desktop -t $out/share/applications
      install -Dm444 assets/logo/ytcut-icon.svg $out/share/icons/hicolor/scalable/apps/ytcut.svg
    ''
    # nixpkgs' yt-dlp already runs with ffmpeg-headless and deno, so these
    # are the same store paths and add nothing to the closure. ytcut needs
    # them on its own PATH too: it cuts songs with ffmpeg itself and would
    # otherwise download its own copies. --suffix lets newer copies that the
    # user installed come first.
    + ''
      wrapProgram $out/bin/ytcut \
        --suffix PATH : ${
          lib.makeBinPath [
            yt-dlp
            ffmpeg-headless
            deno
          ]
        }
    '';

  meta = {
    description = "Terminal music player that downloads songs from YouTube and keeps the part you want";
    homepage = "https://github.com/khoryz666/ytcut";
    changelog = "https://github.com/khoryz666/ytcut/blob/v${version}/CHANGELOG.md";
    license = lib.licenses.mit;
    mainProgram = "ytcut";
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
  };
}
