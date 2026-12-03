# Unity Project Cleaner

Scan folders for Unity projects and review regenerable caches, build outputs, and unused embedded packages before reclaiming disk space.

<!-- Screenshot placeholder: main window showing scanned Unity projects and inspector -->

Unity Project Cleaner is a standalone desktop utility built with Rust, GPUI, and `gpui-component`. It discovers Unity projects across your configured folders, measures what can be cleaned with `SAFE` and `REVIEW` safety tiers, and shows a full Review Clean summary before moving selected items to the Recycle Bin or deleting them permanently.

## Features

### Project discovery and scanning
- **Multiple scan roots**: Add or remove root folders from the sidebar, `File -> Add Scan Folder…`, Preferences, or the first-run setup dialog.
- **Project boundary detection**: Recognizes Unity projects by the presence of both `Assets/` and `ProjectSettings/` folders and stops descending at each project root so nested sample projects are not scanned separately.
- **Background parallel scanning**: Walks directories and calculates target sizes in parallel on a dedicated scan worker thread, independent of the cleaning worker.
- **Configurable scan options**:
  - **Max depth**: Default `12` (toolbar cycles `1`, `2`, `4`, `8`, `Unlimited` [32]; Preferences cycles `2`, `4`, `8`, `Unlimited` [32]).
  - **Include hidden folders** and **Follow symlinks** during scans (both off by default).
  - **Stale threshold**: Default `6` months (cycles `3`, `6`, `12` months), measured from `ProjectSettings/ProjectVersion.txt` (falling back to the project folder's modification time).
  - **Exclude rules**: Skip matching paths using substring, glob (`*`, `?`), path prefix, or regex rules, plus a one-click common preset (`node_modules`, `/backup`, `*/Archive/*`).
- **Project status indicators**: Flags projects containing `Temp/UnityLockfile` as `Open in Unity`, and flags inactive projects as `stale`.

### Cleanup targets and safety tiers
- **Caches (`SAFE`)**: Top-level `Library/`, `Temp/`, `Logs/`, and `obj/` directories.
- **IDE files (`SAFE`)**: Top-level `.vs/` directory and `*.csproj` / `*.sln` files.
- **Build outputs (`REVIEW`)**: Top-level `Build/` and `Builds/` directories.
- **Unused embedded packages (`REVIEW`)**: Subdirectories under `Packages/` that are either tracked by VRChat VPM (`Packages/vpm-manifest.json`) or not referenced in `Packages/manifest.json` dependencies (matched by `package.json` name, folder name, or `file:` path). Packages matching `vpm-resolver` are skipped.

### Filtering, selection, and inspection
- **Filter tabs and live search**: Switch between `All`, `Safe`, `Review`, and `Packages`, filter projects and targets by text, and sort projects by total size (descending or ascending).
- **Quick-select presets**: Sidebar presets with live size totals for **Caches only (safe)** (`Library`, `Temp`, `Logs`, `obj`), **Unused packages**, and **Build outputs**.
- **Three-state project checkboxes**: Each project row displays unchecked, indeterminate (dash, when partially selected), or checked states. Clicking an indeterminate checkbox selects all visible targets in that project.
- **Inspector pane**: Toggleable right-hand panel showing target path, type, safety tier, size on disk, a button to reveal the project folder in your file manager, removal destination (`Recycle Bin` or `Permanent Delete`), and selected totals.

### Guided cleaning and cancellation
- **Review Clean screen**: Clicking **Clean Selected** opens **Review Clean**, listing every item to delete (grouped by project and path), total reclaimable size, item count, removal destination, and how many selected projects are open in Unity. Nothing is deleted until you confirm with the button or `Enter`.
- **Cancellable cleans**: While cleaning runs, the Clean button changes to **Cancel · Cleaning n/m** (with a brief guard against accidental double-clicks), and `Esc` also cancels.
- **Result summary and rescan**: Finishes with a **Clean Complete** or **Clean Cancelled** dialog listing freed space, removed paths, and any errors, then automatically rescans.

### Themes and setup
- **First-run setup**: Shown automatically when no scan folders are configured (and available under `Help -> First Run Setup…`) to add scan folders and choose the default removal method.
- **Themes**: Switch between `Unity Dark Classic` and `App UI Dark` in Preferences or via `View -> Toggle Theme`.

## Safety

- **Project sources are protected**: Every selected target is re-validated against the cleanup rules immediately before removal. The project root, `Assets/`, `ProjectSettings/`, and anything inside them are never deleted.
- **Links and junctions are never followed during cleanup**: Symlinks and Windows reparse points/junctions are rejected as cleanup targets. During permanent recursive deletion, any symlink or junction encountered inside a target folder is unlinked directly without descending into its destination.
- **Explicit confirmation**: Clicking **Clean Selected** always opens **Review Clean** first; deletion starts only after you confirm.
- **Recycle Bin by default**: Items are moved to the system Recycle Bin / Trash unless you opt into **Permanent Delete** (which shows an extra warning in Review Clean and clears read-only attributes on regular files when needed on Windows).
- **Cancellation semantics**: Cancelling stops before any unstarted target begins. During permanent deletion, cancellation is checked before every child entry; if stopped midway through a folder, that target is reported as `cancelled, partially deleted`, while remaining targets stay untouched.
- **Projects open in Unity**: Projects with `Temp/UnityLockfile` are flagged for awareness and are still cleaned if selected (Unity regenerates caches on next open, though locked files may report errors).
- **Scope limits**: Project Cleaner never edits `Packages/manifest.json` or `Packages/vpm-manifest.json`, does not create backups, and does not provide a dry-run mode.

## Keyboard Shortcuts

On macOS, use `Cmd` where `Ctrl` is listed.

| Shortcut | Scope | Action |
| --- | --- | --- |
| `Ctrl+R` | Main window | Rescan configured folders |
| `Ctrl+,` | Main window | Open Preferences |
| `Ctrl+F` | Main window | Focus filter box |
| `Enter` | Review Clean dialog | Confirm and start cleaning |
| `Esc` | Global | Close open menu or dialog, or cancel a running clean |
| `Esc` | Filter box | Clear filter text |

## Installation (Windows)

From the workspace root:

```powershell
cargo build --release --workspace
.\scripts\install-windows.ps1
```

`scripts/install-windows.ps1` installs both workspace apps for the current user:
- Copies `unity-project-cleaner.exe` (and `unity-package-explorer.exe`) to `%LOCALAPPDATA%\Programs\UnityTools` (override with `-ReleaseDir` and `-InstallDir`).
- Creates a **Unity Project Cleaner** Start Menu shortcut under `%APPDATA%\Microsoft\Windows\Start Menu\Programs`.

## Building from Source

- **Toolchain**: Rust edition `2024` (the workspace builds with Rust `1.95` or newer).
- **UI stack**: GPUI `0.2.2` and `gpui-component` `0.5.1` (pinned in the workspace `Cargo.toml`).
- **Linux**: `crates/project-cleaner/Cargo.toml` already enables the `x11` and `wayland` features for `gpui` on Linux targets. Make sure the system X11/Wayland development libraries required by GPUI are installed.

Run from the workspace root:

```bash
cargo run -p unity-project-cleaner
```

## Preferences

Preferences are stored as pretty-printed JSON and written atomically via a temporary file:

- **Windows**: `%APPDATA%\UnityExplorer\project-cleaner.json`
- **Linux / macOS**: `$XDG_CONFIG_HOME/UnityExplorer/project-cleaner.json`, falling back to `$HOME/.config/UnityExplorer/project-cleaner.json`

The file stores configured scan root folders, theme (`UnityDarkClassic` or `AppUiDark`), scan options (max depth, hidden folders, symlink following, stale threshold, exclude rules), and removal method (`RecycleBin` or `PermanentDelete`).

## Testing and QA

Run the unit and integration tests from the workspace root:

```bash
cargo test -p unity-project-cleaner
```

### QA screenshot capture

The `project-cleaner-capture` example opens a `1440x900` window populated with synthetic demo projects and captures a PNG screenshot (requires `--features qa`; native window capture is Windows-only):

```powershell
cargo run -p unity-project-cleaner --features qa --example project-cleaner-capture -- <MODE> <OUTPUT.png>
```

You can also pass `--demo -` for the default demo view:

```powershell
cargo run -p unity-project-cleaner --features qa --example project-cleaner-capture -- --demo - output.png
```

Available modes:
`demo`, `prefs-general`, `prefs-scanning`, `prefs-safety`, `prefs-shortcuts`, `prefs-about`, `review-clean`, `first-run`, `clean-result`, `clean-cancelled`.

## License

This crate does not have a license file yet.
