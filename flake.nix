{
  description = "perch: a native Qt/KDE client for the Frigate NVR";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      # Linked: Qt itself. Loaded at run time: the rest (QML modules, the
      # Breeze controls style, image formats for Frigate's .webp thumbnails).
      qtDeps = pkgs: with pkgs.kdePackages; [
        qtbase
        qtdeclarative
        qtmultimedia
        qtimageformats
        qtsvg
        kirigami
        kirigami-addons
        qqc2-desktop-style
        knotifications
        # KDE's Share menu; optional at run time (App.shareAvailable).
        purpose
        # The live pop-up's place on Wayland; optional too (LivePopupLayer.qml).
        layer-shell-qt
        breeze-icons
      ];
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
          # OpenSSL (TLS) and dbus (the secret store) are found through
          # pkg-config and linked dynamically.
          buildInputs = qtDeps pkgs ++ [ pkgs.openssl pkgs.dbus ];
          # After qtbase's setup hook, which points QMAKE at qtbase alone.
          preBuild = ''
            export QMAKE=${qtEnv pkgs}/bin/qmake
          '';
          # The same install script as every other package (see
          # docs/packaging.md); cargo has already put the binary in place.
          postInstall = ''
            cp $out/bin/perch $TMPDIR/perch
            sh packaging/install.sh "" $out $TMPDIR/perch
          '';
          meta = {
            description = "Native Qt/KDE client for the Frigate NVR";
            license = pkgs.lib.licenses.gpl3Plus;
            mainProgram = "perch";
          };
        };
        default = perch;
      });

      devShells = forAll (pkgs:
        let
          shell = deps: more:
            let
              qml = pkgs.lib.concatMapStringsSep ":" (p: "${p}/lib/qt-6/qml") deps;
              plugins = pkgs.lib.concatMapStringsSep ":" (p: "${p}/lib/qt-6/plugins") deps;
            in
            pkgs.mkShell {
              # Debug C++ builds trip glibc's _FORTIFY_SOURCE warning on every file.
              hardeningDisable = [ "fortify" ];
              packages = (with pkgs; [ cargo rustc clippy rustfmt rust-analyzer pkg-config dbus openssl jq ffmpeg ]) ++ deps ++ more;
              # Ours first, then the session's own (Plasma's platform theme).
              shellHook = ''
                export QMAKE=${qtEnv pkgs}/bin/qmake
                export QML_IMPORT_PATH=${qml}''${QML_IMPORT_PATH:+:$QML_IMPORT_PATH}
                export QT_PLUGIN_PATH=${plugins}''${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}
                # perch.notifyrc, the desktop file and the icon, from the tree.
                export XDG_DATA_DIRS=$PWD/data:''${XDG_DATA_DIRS:-/usr/local/share:/usr/share}
              '';
            };
        in {
          default = shell (qtDeps pkgs) [ ];
          # With Plasma itself, for tools/plasma-check.sh.
          plasma = shell (qtDeps pkgs ++ (with pkgs.kdePackages; [
            plasma-desktop plasma-workspace libplasma plasma5support kwindowsystem kcmutils kconfig
          ])) [ pkgs.kdePackages.plasma-sdk ];
        });
    };
}
