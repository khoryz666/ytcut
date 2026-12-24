{
  description = "ytcut: a terminal music player that adds songs from YouTube";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forAllSystems = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      version = (lib.importTOML ./Cargo.toml).package.version;
      # Only what the build and the tests read, so that editing the website
      # or the docs does not rebuild ytcut.
      src = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./src
          ./tests
          # A test checks that the README's quick commands still parse.
          ./README.md
          # The interface tests compare each screen with its design.
          ./tests/design
          # The app menu entry and its icon.
          ./assets/ytcut.desktop
          ./assets/logo/ytcut-icon.svg
        ];
      };
      ytcut = pkgs: pkgs.callPackage ./nix/package.nix { inherit src version; };
    in
    {
      overlays.default = final: _prev: { ytcut = ytcut final; };

      packages = forAllSystems (pkgs: {
        ytcut = ytcut pkgs;
        default = self.packages.${pkgs.stdenv.hostPlatform.system}.ytcut;
      });

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = lib.getExe self.packages.${pkgs.stdenv.hostPlatform.system}.ytcut;
          meta.description = "Run ytcut";
        };
      });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rustfmt
            pkgs.clippy
            pkgs.rust-analyzer
            pkgs.pkg-config
            pkgs.ffmpeg-headless
          ]
          ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.alsa-lib ];
        };
      });

      checks = forAllSystems (
        pkgs:
        let
          system = pkgs.stdenv.hostPlatform.system;
        in
        {
          # Builds ytcut and runs its tests.
          package = self.packages.${system}.ytcut;
          rust-format = pkgs.runCommand "ytcut-rust-format" {
            nativeBuildInputs = [
              pkgs.cargo
              pkgs.rustfmt
            ];
          } "cd ${src} && cargo fmt --check && touch $out";
          nix-format = pkgs.runCommand "ytcut-nix-format" {
            nativeBuildInputs = [ pkgs.nixfmt ];
          } "nixfmt --check ${./flake.nix} ${./nix/package.nix} && touch $out";
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
