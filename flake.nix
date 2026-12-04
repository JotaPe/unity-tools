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
            !(baseName == "target" || baseName == ".git" || baseName == "result" || baseName == "dist" || baseName == ".cache");
        };

        # Build the full workspace once so GPUI and shared crates are compiled only once.
        unity-tools = rustPlatform.buildRustPackage {
          pname = "unity-tools";
          version = "0.1.0";
          inherit src nativeBuildInputs;
          cargoLock.lockFile = ./Cargo.lock;
          buildInputs = runtimeLibs;
          cargoBuildFlags = [ "--workspace" ];
          cargoTestFlags = [
            "--workspace"
            "--tests"
          ];

          postInstall = ''
            for bin in unity-package-explorer unity-project-cleaner; do
              wrapProgram "$out/bin/$bin" \
                --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath runtimeLibs}"
            done

            mkdir -p "$out/share/applications" \
                     "$out/share/icons/hicolor/scalable/apps" \
                     "$out/share/mime/packages"

            cp packaging/linux/icons/unity-package-explorer.svg \
              "$out/share/icons/hicolor/scalable/apps/unity-package-explorer.svg"
            cp packaging/linux/icons/unity-project-cleaner.svg \
              "$out/share/icons/hicolor/scalable/apps/unity-project-cleaner.svg"

            cat > "$out/share/applications/unity-package-explorer.desktop" <<EOF
            [Desktop Entry]
            Type=Application
            Name=Unity Package Explorer
            Comment=Browse, pack, extract, and regenerate GUIDs in Unity .unitypackage archives
            Exec=$out/bin/unity-package-explorer %f
            Icon=unity-package-explorer
            Terminal=false
            Categories=Development;Utility;
            MimeType=application/x-unitypackage;
            EOF

            cat > "$out/share/applications/unity-project-cleaner.desktop" <<EOF
            [Desktop Entry]
            Type=Application
            Name=Unity Project Cleaner
            Comment=Scan Unity workspaces and safely reclaim caches, builds, and unused packages
            Exec=$out/bin/unity-project-cleaner %f
            Icon=unity-project-cleaner
            Terminal=false
            Categories=Development;Utility;
            EOF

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

          meta = with lib; {
            description = "Unity Package Explorer and Project Cleaner";
            mainProgram = "unity-package-explorer";
            platforms = platforms.linux;
            license = licenses.mit;
          };
        };

        mkAppSlice =
          {
            pname,
            description,
            extraLinks ? "",
          }:
          pkgs.runCommand "${pname}-0.1.0"
            {
              meta = with lib; {
                inherit description;
                mainProgram = pname;
                platforms = platforms.linux;
                license = licenses.mit;
              };
            }
            ''
              mkdir -p "$out/bin" \
                       "$out/share/applications" \
                       "$out/share/icons/hicolor/scalable/apps"
              ln -s "${unity-tools}/bin/${pname}" "$out/bin/${pname}"
              ln -s "${unity-tools}/share/applications/${pname}.desktop" "$out/share/applications/${pname}.desktop"
              ln -s "${unity-tools}/share/icons/hicolor/scalable/apps/${pname}.svg" "$out/share/icons/hicolor/scalable/apps/${pname}.svg"
              ${extraLinks}
            '';

        unity-package-explorer = mkAppSlice {
          pname = "unity-package-explorer";
          description = "Browse, pack, extract, and regenerate GUIDs in Unity .unitypackage archives";
          extraLinks = ''
            mkdir -p "$out/share/mime/packages"
            ln -s "${unity-tools}/share/mime/packages/unity-package-explorer.xml" \
              "$out/share/mime/packages/unity-package-explorer.xml"
          '';
        };

        unity-project-cleaner = mkAppSlice {
          pname = "unity-project-cleaner";
          description = "Scan Unity workspaces and safely reclaim caches, builds, and unused packages";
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
