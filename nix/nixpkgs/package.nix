{
  lib,
  stdenv,
  rustPlatform,
  fetchFromGitHub,
  pkg-config,
  alsa-lib,
  makeBinaryWrapper,
  installShellFiles,
  versionCheckHook,
  nix-update-script,
  yt-dlp,
  ffmpeg-headless,
  deno,
}:

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "ytcut";
  version = "0.5.0";

  src = fetchFromGitHub {
    owner = "khoryz666";
    repo = "ytcut";
    tag = "v${finalAttrs.version}";
    hash = "";
  };

  cargoHash = "sha256-TXniM8k237Bf046P374NE3ywL2r2iJ3GfwOx2JfnEbY=";

  nativeBuildInputs = [
    pkg-config
    makeBinaryWrapper
    installShellFiles
  ];

  buildInputs = lib.optionals stdenv.hostPlatform.isLinux [ alsa-lib ];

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

  nativeInstallCheckInputs = [ versionCheckHook ];
  doInstallCheck = true;

  passthru.updateScript = nix-update-script { };

  meta = {
    description = "Terminal music player that downloads songs from YouTube and keeps the part you want";
    homepage = "https://github.com/khoryz666/ytcut";
    changelog = "https://github.com/khoryz666/ytcut/blob/v${finalAttrs.version}/CHANGELOG.md";
    license = lib.licenses.mit;
    maintainers = with lib.maintainers; [ ];
    mainProgram = "ytcut";
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
  };
})
