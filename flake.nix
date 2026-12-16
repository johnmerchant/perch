{
  description = "perch: a native Qt/KDE client for the Frigate NVR";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      qtDeps = pkgs: with pkgs.kdePackages; [ qtbase qtdeclarative qtmultimedia kirigami ];
      # cxx-qt asks qmake where Qt's libraries live and expects every module
      # there; Nix splits modules across store paths, so merge them.
      qtEnv = pkgs: pkgs.kdePackages.env "perch-qt" (with pkgs.kdePackages; [ qtdeclarative qtmultimedia qtsvg ]);
    in {
      packages = forAll (pkgs: rec {
        perch = pkgs.rustPlatform.buildRustPackage {
          pname = "perch";
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
          src = pkgs.lib.cleanSource ./.;
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.kdePackages.wrapQtAppsHook (qtEnv pkgs) pkgs.pkg-config ];
          # aws-lc (rustls' crypto) is found through pkg-config.
          buildInputs = qtDeps pkgs ++ [ pkgs.aws-lc pkgs.dbus ];
          # After qtbase's setup hook, which points QMAKE at qtbase alone.
          preBuild = ''
            export QMAKE=${qtEnv pkgs}/bin/qmake
          '';
          postInstall = ''
            install -Dm644 data/org.perch.Perch.desktop $out/share/applications/org.perch.Perch.desktop
          '';
          meta = {
            description = "Native Qt/KDE client for the Frigate NVR";
            license = pkgs.lib.licenses.gpl3Plus;
            mainProgram = "perch";
          };
        };
        default = perch;
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          # Debug C++ builds trip glibc's _FORTIFY_SOURCE warning on every file.
          hardeningDisable = [ "fortify" ];
          packages = (with pkgs; [ cargo rustc clippy rustfmt rust-analyzer pkg-config dbus ]) ++ qtDeps pkgs;
          shellHook = ''
            export QMAKE=${qtEnv pkgs}/bin/qmake
            export QML_IMPORT_PATH=${pkgs.lib.concatMapStringsSep ":" (p: "${p}/lib/qt-6/qml") (qtDeps pkgs)}
            export QT_PLUGIN_PATH=${pkgs.lib.concatMapStringsSep ":" (p: "${p}/lib/qt-6/plugins") (qtDeps pkgs)}
          '';
        };
      });
    };
}
