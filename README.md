# Unity Tools

Standalone desktop utilities for working with Unity packages and projects outside the Unity Editor, built in Rust with GPUI `0.2.2` and `gpui-component` `0.5.1`.

## Workspace Crates

- **[Unity Package Explorer](crates/package-explorer/README.md)** (`unity-package-explorer`) — Browse, preview, extract, and pack `.unitypackage` archives without Unity, including headless `--extract-here` and `--extract-here-smart` CLI modes.
- **[Unity Project Cleaner](crates/project-cleaner/README.md)** (`unity-project-cleaner`) — Scan folders for Unity projects, review regenerable caches, IDE files, build outputs, and unused embedded packages, and reclaim disk space to the Recycle Bin or permanently.
- **[`unity-ui`](crates/unity-ui)** (`unity-ui`) — Shared UI crate providing theme palettes (`UnityDarkClassic`, `AppUiDark`, `Light`), safety tones, and the custom cross-platform window titlebar.

## Building and Running

- **Toolchain**: Rust edition `2024` (minimum Rust `1.95` declared by `unity-package-explorer`).
- **Linux**: Both app crates already enable the `x11` and `wayland` features on `gpui` for Linux targets.

Run either app directly from the workspace root:

```bash
cargo run -p unity-package-explorer
cargo run -p unity-project-cleaner
```

Run the workspace test suite:

```bash
cargo test --workspace
```

## Installing on Windows

Build both release binaries and run the per-user installer from the workspace root:

```powershell
cargo build --release --workspace
.\scripts\install-windows.ps1
```

The installer copies both executables to `%LOCALAPPDATA%\Programs\UnityTools`, creates Start Menu shortcuts, associates `.unitypackage` files with Unity Package Explorer, and registers the Windows Explorer context menu entries **Extract Here** and **Extract Here (Smart Folder)**.

## Packaging

### Windows Installer (`.msi`)

Uses WiX Toolset v5 (installed automatically via `dotnet tool install --global wix` if not already present):

```powershell
.\scripts\build-msi.ps1 -Build
```

Produces `dist\unity-tools-<version>-x86_64.msi` (per-user installer with Start Menu shortcuts, `.unitypackage` file association, and Explorer context menu entries).

### Linux AppImage (`.AppImage`)

Uses `appimagetool` (downloaded automatically to `.cache/appimage/` if not in `PATH`):

```bash
./scripts/build-appimage.sh --build
```

Produces `dist/UnityPackageExplorer-<version>-x86_64.AppImage` and `dist/UnityProjectCleaner-<version>-x86_64.AppImage`.

### Nix Flake (Linux)

```bash
nix build .#default                 # both apps
nix run .#unity-package-explorer    # run Package Explorer
nix run .#unity-project-cleaner     # run Project Cleaner
nix develop                         # Rust + GPUI dev shell
```

## QA Screenshots

Each app includes a Windows-only QA screenshot example behind `--features qa`. For example, to capture Project Cleaner with synthetic demo projects:

```powershell
cargo run -p unity-project-cleaner --features qa --example project-cleaner-capture -- --demo - output.png
```

See the individual app READMEs for all capture states and modes.

## License

`crates/package-explorer` is licensed under the MIT License ([LICENSE](crates/package-explorer/LICENSE)). `crates/project-cleaner` and `crates/unity-ui` do not have a license file yet.
