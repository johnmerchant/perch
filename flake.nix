{
  description = "perch: a native Qt/KDE client for the Frigate NVR";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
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
        purpose
        layer-shell-qt
        breeze-icons
      ];
      qtEnv = pkgs: pkgs.kdePackages.env "perch-qt" (with pkgs.kdePackages; [ qtdeclarative qtmultimedia qtsvg ]);
    in {
      packages = forAll (pkgs: rec {
        perch = pkgs.rustPlatform.buildRustPackage {
          pname = "perch";
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
          src = pkgs.lib.cleanSource ./.;
          cargoLock = {
            lockFile = ./Cargo.lock;
            outputHashes = {
              "iana-time-zone-0.1.65" = "sha256-d4l99JSSg+At++BeAIDfO2xf+Wcd8eUS19Xop8xcSgk=";
            };
          };
          nativeBuildInputs = [ pkgs.kdePackages.wrapQtAppsHook (qtEnv pkgs) pkgs.pkg-config ];
          buildInputs = qtDeps pkgs ++ [ pkgs.openssl pkgs.dbus ];
          preBuild = ''
            export QMAKE=${qtEnv pkgs}/bin/qmake
          '';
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
              hardeningDisable = [ "fortify" ];
              packages = (with pkgs; [ cargo rustc clippy rustfmt rust-analyzer pkg-config dbus openssl jq ffmpeg ]) ++ deps ++ more;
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
          plasma = shell (qtDeps pkgs ++ (with pkgs.kdePackages; [
            plasma-desktop plasma-workspace libplasma plasma5support kwindowsystem kcmutils kconfig
          ])) [ pkgs.kdePackages.plasma-sdk ];
        });
    };
}
