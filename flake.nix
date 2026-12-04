{
  description = "Unity Package Explorer and Project Cleaner (Rust + GPUI)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      rust-overlay,
    }:
    flake-utils.lib.eachSystem [ "x86_64-linux" "aarch64-linux" ] (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ (import rust-overlay) ];
        };
        lib = pkgs.lib;

        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          extensions = [
            "clippy"
            "rustfmt"
          ];
        };

        rustPlatform = pkgs.makeRustPlatform {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        runtimeLibs = with pkgs; [
          wayland
          libxkbcommon
          vulkan-loader
          libx11
          libxcursor
          libxi
          libxrandr
          libxcb
          fontconfig
          freetype
          gtk3
          glib
          openssl
        ];

        nativeBuildInputs = with pkgs; [
          pkg-config
          cmake
          makeWrapper
        ];

        src = lib.cleanSourceWith {
          src = ./.;
          filter =
            path: type:
            let
              baseName = baseNameOf (toString path);
            in
            !(baseName == "target" || baseName == ".git" || baseName == "result");
        };

        mkApp =
          {
            pname,
            description,
            desktopName,
            binName ? pname,
            extraPostInstall ? "",
          }:
          rustPlatform.buildRustPackage {
            inherit pname src nativeBuildInputs;
            version = "0.1.0";
            cargoLock.lockFile = ./Cargo.lock;
            buildInputs = runtimeLibs;
            cargoBuildFlags = [
              "-p"
              pname
            ];
            cargoTestFlags = [
              "-p"
              pname
              "--tests"
            ];

            postInstall = ''
              wrapProgram "$out/bin/${binName}" \
                --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath runtimeLibs}"

              mkdir -p "$out/share/applications"
              cat > "$out/share/applications/${binName}.desktop" <<EOF
              [Desktop Entry]
              Type=Application
              Name=${desktopName}
              Comment=${description}
              Exec=$out/bin/${binName} %f
              Terminal=false
              Categories=Development;Utility;
              EOF
              ${extraPostInstall}
            '';

            meta = with lib; {
              inherit description;
              mainProgram = binName;
              platforms = platforms.linux;
              license = licenses.mit;
            };
          };

        unity-package-explorer = mkApp {
          pname = "unity-package-explorer";
          desktopName = "Unity Package Explorer";
          description = "Browse, pack, extract, and regenerate GUIDs in Unity .unitypackage archives";
          extraPostInstall = ''
            sed -i '$a MimeType=application/x-unitypackage;' "$out/share/applications/unity-package-explorer.desktop"
            mkdir -p "$out/share/mime/packages"
            cat > "$out/share/mime/packages/unity-package-explorer.xml" <<'EOF'
            <?xml version="1.0" encoding="UTF-8"?>
            <mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
              <mime-type type="application/x-unitypackage">
                <comment>Unity Package</comment>
                <glob pattern="*.unitypackage"/>
              </mime-type>
            </mime-info>
            EOF
          '';
        };

        unity-project-cleaner = mkApp {
          pname = "unity-project-cleaner";
          desktopName = "Unity Project Cleaner";
          description = "Scan Unity workspaces and safely reclaim caches, builds, and unused packages";
        };

        unity-tools = pkgs.symlinkJoin {
          name = "unity-tools-0.1.0";
          paths = [
            unity-package-explorer
            unity-project-cleaner
          ];
          meta = with lib; {
            description = "Unity Package Explorer and Project Cleaner";
            platforms = platforms.linux;
            license = licenses.mit;
          };
        };
      in
      {
        packages = {
          inherit unity-package-explorer unity-project-cleaner unity-tools;
          default = unity-tools;
        };

        apps = {
          unity-package-explorer = (flake-utils.lib.mkApp { drv = unity-package-explorer; }) // {
            meta = unity-package-explorer.meta;
          };
          unity-project-cleaner = (flake-utils.lib.mkApp { drv = unity-project-cleaner; }) // {
            meta = unity-project-cleaner.meta;
          };
          default = (flake-utils.lib.mkApp { drv = unity-package-explorer; }) // {
            meta = unity-package-explorer.meta;
          };
        };

        devShells.default = pkgs.mkShell {
          packages = [ rustToolchain ] ++ nativeBuildInputs ++ runtimeLibs;
          LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs;
        };
      }
    );
}
