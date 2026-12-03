# Unity Package Explorer

Browse, preview, extract, and pack Unity `.unitypackage` archives without opening Unity.

<!-- Screenshot placeholder: main window browsing a .unitypackage archive -->

Unity Package Explorer is a standalone desktop utility built with Rust, GPUI, and `gpui-component`. It lets you inspect `.unitypackage` contents, preview text, images, and `.meta` files in memory, extract selected assets or entire packages with configurable layouts, and pack local folders into new `.unitypackage` archives. Browsing never modifies the source archive.

## Features

### Browsing and inspection
- **Three-pane layout**: Resizable folder tree sidebar (showing `selected/total` file counts per folder), file browser with **List** and **Grid** views, and a collapsible **Inspector** pane.
- **Navigation, filtering, and sorting**: Breadcrumb navigation, case-insensitive path search across the package, `All` / `Selected` / `Skipped` filter tabs, and sorting by Name, Type, Size, or Path.
- **Selection and context menus**: Click, `Shift`-click, `Ctrl`/`Cmd`-click, row checkboxes, `Select All` / `None` / `Invert`, and right-click menus to open folders, preview files, extract items, or copy package paths.
- **Drag-and-drop and history**: Drop any `.unitypackage` onto the window to open it, or reopen past archives from **Recent Packages** (tracks up to 100 entries and flags moved or deleted files as `Missing`).
- **In-memory previews**: Decodes previews directly from the package cache without writing assets to disk:
  - UTF-8 and UTF-16 text files up to 2 MiB (preview display capped at 32 KiB).
  - PNG, JPEG, BMP, and TGA images up to 128 MiB with `Fit`, `100%`, and zoom controls.
  - Embedded `preview.png` thumbnails for binary assets when present.
  - Separate **Metadata** tab showing the asset's `asset.meta` text, plus copy-to-clipboard support.
- **Archive metadata**: Inspector shows the asset pathname, GUID (with **Copy GUID**), stored archive path, file size, and member badges (`asset`, `asset.meta`, `preview.png`). On Windows, file rows and grid cards display registered system icons for each extension.

### Extraction
- **Flexible scope**: Extract a single file or folder, the current selection (`Extract Selected`), the entire package (`Extract All…`), or extract directly beside the archive (`Extract Here`).
- **Folder layouts**: `Keep Assets/`, `Strip Assets/`, or `Flatten`.
- **Conflict handling**: `Skip`, `Rename` (appends ` (1)`, ` (2)`, and so on), or `Overwrite`.
- **Archive options**:
  - **Smart folder** (enabled by default): Extracts into a subfolder named after the package file stem without double-nesting if the destination folder already has that name.
  - **Write `.meta` files** (enabled by default).
  - **Include folders ending in `~`** such as `Samples~` (enabled by default).
  - **Also extract `preview.png` thumbnails** as `.preview.png` files (disabled by default).
  - **Reveal folder when done** (`explorer.exe /select,` on Windows; `xdg-open` on Linux).
- **Progress and cancellation**: Live extraction dialog showing file and byte progress, transfer speed, the last 20 file activities (`extracting`, `extracted`, `skipped`, `error`), an inline **Reveal folder when done** toggle, and **Cancel** support.
- **Path validation**: Rejects empty or absolute paths, `..` traversal, Windows reserved device names, trailing dots or spaces, archive symlinks/special files, duplicate paths, and symlinks or Windows junctions along the extraction destination.

### Packing folders
- **Pack Folder**: Create a `.unitypackage` from any folder via **Pack Folder…** without modifying files in the source folder.
- **GUID and option handling**: Reads GUIDs from companion `.meta` files when present (or generates random UUID v4 GUIDs otherwise), with toggles to include `.meta` files and folders ending in `~` (`Samples~`).
- **Safe atomic output**: Streams into a temporary file during a two-stage progress dialog (**Scanning**, then **Packing**). Cancelling deletes the temporary file and leaves no output behind (any existing file at the output path stays untouched).
- **Completion dialog**: Finishes with a **Package Created** dialog displaying file count, folder count, total size, and **Show in Explorer** / **Open Package** actions.

### First-run setup, themes, and CLI
- **First-run setup**: Shown automatically before a preferences file exists (and available under `Help -> First Run Setup…`) to configure default extraction folder, conflict policy, Smart Folder, `.meta`, and `~` folder defaults.
- **Themes**: Choose between `Unity Dark Classic` and `App UI Dark` in Preferences, or switch between dark and light mode via `View -> Toggle Theme`.
- **Command-line usage**:
  - `unity-package-explorer <path>` — open the GUI with `<path>` loaded.
  - `unity-package-explorer --extract-here <path>` — extract all assets in `<path>` headlessly into its parent folder with Smart Folder disabled, using your other saved extraction preferences.
  - `unity-package-explorer --extract-here-smart <path>` — same as `--extract-here`, with Smart Folder enabled.

## Keyboard Shortcuts

On macOS, use `Cmd` where `Ctrl` is listed for global and browser shortcuts.

| Shortcut | Scope | Action |
| --- | --- | --- |
| `Ctrl+O` | Global | Open Package… |
| `Ctrl+Shift+P` | Global | Pack Folder… |
| `Ctrl+Shift+H` | Global | Extract Here (selected items, or entire package if none selected) |
| `Ctrl+,` | Global | Open Preferences |
| `Ctrl+F` | Global | Focus search box |
| `Ctrl+E` | Global | Extract selected items |
| `Alt+P` | Global | Toggle Inspector pane |
| `Esc` | Global | Close menu/dialog, cancel active pack/extraction, or dismiss finished dialog |
| `Ctrl+A` | Browser | Select all visible items |
| `Backspace` | Browser | Go to parent folder |
| `Enter` | Browser | Open selected folder or show Inspector for selected file |
| `Up` / `Down` / `Left` / `Right` | Browser | Move selection (`Up`/`Down` move by row in Grid View) |
| `Shift+Arrows` | Browser | Extend selection |
| `Ctrl+Arrows` | Browser | Move focus and toggle selection |

## The `.unitypackage` Format

A `.unitypackage` archive is a gzip-compressed tar archive (`.tar.gz`) where each asset or folder is grouped under its 32-character hexadecimal GUID:

```text
<guid>/pathname      UTF-8 project path (e.g. Assets/Scripts/Player.cs)
<guid>/asset         Raw asset bytes (omitted for folder entries)
<guid>/asset.meta    Unity .meta YAML file (optional)
<guid>/preview.png   PNG thumbnail generated by Unity (optional)
```

When you open a package, Unity Package Explorer decompresses the stream once into an anonymous temporary cache file (up to a 32 GiB limit) and indexes byte offsets for each member. Individual files are read on demand for previews or extraction, and the temporary cache file is removed when the package closes.

## Installation (Windows)

From the workspace root:

```powershell
cargo build --release --workspace
.\scripts\install-windows.ps1
```

`scripts/install-windows.ps1` installs for the current user (no administrator rights required):
- Copies `unity-package-explorer.exe` (and `unity-project-cleaner.exe`) to `%LOCALAPPDATA%\Programs\UnityTools` (override with `-ReleaseDir` and `-InstallDir`).
- Creates Start Menu shortcuts under `%APPDATA%\Microsoft\Windows\Start Menu\Programs`.
- Associates `.unitypackage` files with Unity Package Explorer (`HKCU:\Software\Classes`).
- Registers Windows Explorer context menu entries on `.unitypackage` files: **Extract Here** (`--extract-here`) and **Extract Here (Smart Folder)** (`--extract-here-smart`).

## Building from Source

- **Toolchain**: Rust `1.95` or newer (Rust edition `2024`, declared in `crates/package-explorer/Cargo.toml`).
- **UI stack**: GPUI `0.2.2` and `gpui-component` `0.5.1` (pinned in the workspace `Cargo.toml`).
- **Linux**: `crates/package-explorer/Cargo.toml` already enables the `x11` and `wayland` features for `gpui` on Linux targets. Make sure the system X11/Wayland development libraries required by GPUI are installed.

Run from the workspace root:

```bash
cargo run -p unity-package-explorer
cargo run -p unity-package-explorer -- path/to/archive.unitypackage
```

## Preferences

Preferences are stored as pretty-printed JSON and written atomically via a temporary file:

- **Windows**: `%APPDATA%\UnityExplorer\package-explorer.json`
- **Linux / macOS**: `$HOME/.config/UnityExplorer/package-explorer.json`

The file stores the selected dark theme (`UnityDarkClassic` or `AppUiDark`), default extraction folder, extraction options, preview visibility toggle, and recent package history.

## Testing and QA

Run the unit and integration tests from the workspace root:

```bash
cargo test -p unity-package-explorer
```

### Headless inspection example

Open a package without starting the GUI and print asset, folder, and preview counts:

```bash
cargo run -p unity-package-explorer --example inspect -- path/to/archive.unitypackage
```

### QA screenshot capture

The `package-explorer-capture` example renders a chosen UI state and captures a PNG screenshot (requires `--features qa`; native window capture is Windows-only):

```powershell
cargo run -p unity-package-explorer --features qa --example package-explorer-capture -- <STATE> <PACKAGE_OR_DASH> <OUTPUT.png>
```

Pass `-` for `<PACKAGE_OR_DASH>` on states that do not require a `.unitypackage` file (such as `empty`, `extracting`, `packing`, or `pack-done`). Prefixing a state with `small-` uses a `720x480` window instead of `1200x780`.

Available states:
`overview`, `list`, `grid`, `search`, `selection`, `metadata`, `image`, `empty`, `error`, `light`, `dark`, `keyboard`, `context`, `context-folder`, `context-multi`, `extract`, `extracting`, `packing`, `pack-done`, `prefs-general`, `prefs-extraction`, `prefs-shortcuts`, `prefs-about`, `pack-folder`, `recent`, `first-run`.

## License

Licensed under the MIT License. See [LICENSE](LICENSE).
