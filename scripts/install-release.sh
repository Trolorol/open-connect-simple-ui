#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

PREFIX="${PREFIX:-$HOME/.local}"
BINDIR="${BINDIR:-$PREFIX/bin}"
APPSDIR="${APPSDIR:-$PREFIX/share/applications}"
ICONSDIR="${ICONSDIR:-$PREFIX/share/icons/hicolor/scalable/apps}"

SOURCE="${1:-}"

if [[ -z "$SOURCE" ]]; then
  for candidate in \
    "$SCRIPT_DIR/open-connect-simple-ui" \
    "$SCRIPT_DIR/open-connect-simple-ui-linux-x86_64" \
    "$SCRIPT_DIR/open-connect-simple-ui-linux-x86_64/open-connect-simple-ui" \
    "$REPO_ROOT/target/release/open-connect-simple-ui" \
    "$REPO_ROOT/target/debug/open-connect-simple-ui"; do
    if [[ -x "$candidate" ]]; then
      SOURCE="$candidate"
      break
    fi
  done

  if [[ -z "$SOURCE" ]]; then
    echo "Usage: $0 /path/to/open-connect-simple-ui-or-archive.tar.gz" >&2
    echo "Example: $0 ./open-connect-simple-ui-linux-x86_64.tar.gz" >&2
    exit 1
  fi
fi

if [[ "$SOURCE" == *.tar.gz || "$SOURCE" == *.tgz ]]; then
  tmpdir="$(mktemp -d)"
  trap 'rm -rf "$tmpdir"' EXIT
  tar -xzf "$SOURCE" -C "$tmpdir"
  BINARY_PATH=""
  for candidate in "$tmpdir/open-connect-simple-ui" "$tmpdir"/*/open-connect-simple-ui "$tmpdir"/app/open-connect-simple-ui; do
    if [[ -x "$candidate" ]]; then
      BINARY_PATH="$candidate"
      break
    fi
  done
  if [[ -z "$BINARY_PATH" ]]; then
    echo "No executable named open-connect-simple-ui was found in the archive." >&2
    exit 1
  fi
  ICON_PATH=""
  for candidate in \
    "$tmpdir/open-connect-simple-ui.svg" \
    "$tmpdir"/*/open-connect-simple-ui.svg \
    "$tmpdir"/app/open-connect-simple-ui.svg \
    "$SCRIPT_DIR/open-connect-simple-ui.svg" \
    "$REPO_ROOT/assets/open-connect-simple-ui.svg"; do
    if [[ -f "$candidate" ]]; then
      ICON_PATH="$candidate"
      break
    fi
  done
  if [[ -z "$ICON_PATH" ]]; then
    echo "No icon file found for installation." >&2
    exit 1
  fi
else
  BINARY_PATH="$SOURCE"
  if [[ ! -x "$BINARY_PATH" ]]; then
    echo "The supplied path is not executable: $BINARY_PATH" >&2
    exit 1
  fi
  ICON_PATH=""
  for candidate in \
    "$SCRIPT_DIR/open-connect-simple-ui.svg" \
    "$REPO_ROOT/assets/open-connect-simple-ui.svg"; do
    if [[ -f "$candidate" ]]; then
      ICON_PATH="$candidate"
      break
    fi
  done
  if [[ -z "$ICON_PATH" ]]; then
    echo "No icon file found for installation." >&2
    exit 1
  fi
fi

mkdir -p "$BINDIR" "$APPSDIR" "$ICONSDIR"
install -m 0755 "$BINARY_PATH" "$BINDIR/open-connect-simple-ui"
install -m 0644 "$ICON_PATH" "$ICONSDIR/open-connect-simple-ui.svg"

cat > "$APPSDIR/open-connect-simple-ui.desktop" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=Open Connect Simple UI
Comment=Simple VPN connection helper
Exec=$BINDIR/open-connect-simple-ui
Icon=open-connect-simple-ui
Terminal=false
Categories=Network;Utility;
StartupNotify=true
Keywords=vpn;openconnect;gpclient;
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPSDIR" 2>/dev/null || true
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true
fi

echo "Installed Open Connect Simple UI to $BINDIR"
echo "Desktop launcher installed to $APPSDIR"
echo "You can now start it from your Applications menu."
