#!/usr/bin/env bash
# Build standalone Linux AppImage bundles for Unity Package Explorer and Unity Project Cleaner.
#
# Usage:
#   ./scripts/build-appimage.sh [--build] [--version <ver>] [--release-dir <dir>] [--out-dir <dir>] [--app <all|unity-package-explorer|unity-project-cleaner>]
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RELEASE_DIR="${ROOT_DIR}/target/release"
OUT_DIR="${ROOT_DIR}/dist"
CACHE_DIR="${ROOT_DIR}/.cache/appimage"
VERSION=""
DO_BUILD=0
TARGET_APP="all"
ARCH="${ARCH:-$(uname -m)}"

usage() {
  cat <<EOF
Usage: $0 [options]

Options:
  --build                 Run 'cargo build --release --workspace' before packaging
  --version <ver>         Override version string (defaults to Cargo.toml package version)
  --release-dir <dir>     Directory containing release binaries (default: target/release)
  --out-dir <dir>         Output directory for .AppImage files (default: dist)
  --app <name>            Which app to package: all, unity-package-explorer, unity-project-cleaner
  -h, --help              Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --build)
      DO_BUILD=1
      shift
      ;;
    --version)
      VERSION="$2"
      shift 2
      ;;
    --release-dir)
      RELEASE_DIR="$2"
      shift 2
      ;;
    --out-dir)
      OUT_DIR="$2"
      shift 2
      ;;
    --app)
      TARGET_APP="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [[ -z "$VERSION" ]]; then
  VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "${ROOT_DIR}/crates/package-explorer/Cargo.toml" | head -n 1)"
  VERSION="${VERSION:-0.1.0}"
fi

if [[ "$DO_BUILD" -eq 1 ]]; then
  echo "==> Building release binaries..."
  (cd "$ROOT_DIR" && cargo build --release --workspace)
fi

mkdir -p "$OUT_DIR" "$CACHE_DIR"

TEMP_DIRS=()
cleanup() {
  if [[ ${#TEMP_DIRS[@]} -gt 0 ]]; then
    rm -rf "${TEMP_DIRS[@]}"
  fi
}
trap cleanup EXIT

# Locate or download appimagetool
APPIMAGETOOL=""
if command -v appimagetool >/dev/null 2>&1; then
  APPIMAGETOOL="$(command -v appimagetool)"
else
  TOOL_PATH="${CACHE_DIR}/appimagetool-${ARCH}.AppImage"
  if [[ ! -x "$TOOL_PATH" ]]; then
    echo "==> Downloading appimagetool for ${ARCH}..."
    curl -fsSL \
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage" \
      -o "$TOOL_PATH"
    chmod +x "$TOOL_PATH"
  fi
  APPIMAGETOOL="$TOOL_PATH"
fi

run_appimagetool() {
  local appdir="$1"
  local outfile="$2"
  # Use --appimage-extract-and-run when appimagetool itself is an AppImage so FUSE is not required in CI/containers.
  if [[ "$APPIMAGETOOL" == *.AppImage ]]; then
    ARCH="$ARCH" VERSION="$VERSION" "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream "$appdir" "$outfile"
  else
    ARCH="$ARCH" VERSION="$VERSION" "$APPIMAGETOOL" --no-appstream "$appdir" "$outfile"
  fi
}

build_one() {
  local bin_name="$1"
  local display_name="$2"
  local file_prefix="$3"
  local comment="$4"
  local mime_line="$5"

  local bin_path="${RELEASE_DIR}/${bin_name}"
  if [[ ! -f "$bin_path" ]]; then
    echo "Error: release binary not found at ${bin_path}. Pass --build or run 'cargo build --release --workspace' first." >&2
    exit 1
  fi

  local workdir
  workdir="$(mktemp -d)"
  TEMP_DIRS+=("$workdir")

  local appdir="${workdir}/${file_prefix}.AppDir"
  mkdir -p "${appdir}/usr/bin" \
           "${appdir}/usr/share/applications" \
           "${appdir}/usr/share/icons/hicolor/scalable/apps"

  install -m 0755 "$bin_path" "${appdir}/usr/bin/${bin_name}"

  local icon_src="${ROOT_DIR}/packaging/linux/icons/${bin_name}.svg"
  cp "$icon_src" "${appdir}/${bin_name}.svg"
  cp "$icon_src" "${appdir}/usr/share/icons/hicolor/scalable/apps/${bin_name}.svg"
  ln -sf "${bin_name}.svg" "${appdir}/.DirIcon"

  cat > "${appdir}/${bin_name}.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=${display_name}
Comment=${comment}
Exec=${bin_name} %f
Icon=${bin_name}
Terminal=false
Categories=Development;Utility;
${mime_line}
EOF
  cp "${appdir}/${bin_name}.desktop" "${appdir}/usr/share/applications/${bin_name}.desktop"

  cat > "${appdir}/AppRun" <<EOF
#!/usr/bin/env bash
set -euo pipefail
HERE="\$(dirname "\$(readlink -f "\$0")")"
exec "\${HERE}/usr/bin/${bin_name}" "\$@"
EOF
  chmod +x "${appdir}/AppRun"

  local out_file="${OUT_DIR}/${file_prefix}-${VERSION}-${ARCH}.AppImage"
  echo "==> Packaging ${out_file}..."
  run_appimagetool "$appdir" "$out_file"
  chmod +x "$out_file"
  ls -lh "$out_file"
}

case "$TARGET_APP" in
  all)
    build_one \
      "unity-package-explorer" \
      "Unity Package Explorer" \
      "UnityPackageExplorer" \
      "Browse, pack, extract, and regenerate GUIDs in Unity .unitypackage archives" \
      "MimeType=application/x-unitypackage;"
    build_one \
      "unity-project-cleaner" \
      "Unity Project Cleaner" \
      "UnityProjectCleaner" \
      "Scan Unity workspaces and safely reclaim caches, builds, and unused packages" \
      ""
    ;;
  unity-package-explorer)
    build_one \
      "unity-package-explorer" \
      "Unity Package Explorer" \
      "UnityPackageExplorer" \
      "Browse, pack, extract, and regenerate GUIDs in Unity .unitypackage archives" \
      "MimeType=application/x-unitypackage;"
    ;;
  unity-project-cleaner)
    build_one \
      "unity-project-cleaner" \
      "Unity Project Cleaner" \
      "UnityProjectCleaner" \
      "Scan Unity workspaces and safely reclaim caches, builds, and unused packages" \
      ""
    ;;
  *)
    echo "Unknown --app value: ${TARGET_APP}" >&2
    exit 1
    ;;
esac

echo "==> Done! AppImage artifacts written to ${OUT_DIR}"
