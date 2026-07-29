# Install Guide

This guide is for people who want to install the app without building it from source.

## 1. Download the release archive

Download the packaged archive from GitHub Releases or from the latest GitHub Actions build artifact.

The archive contains:

- `install-release.sh` — the installer helper
- `open-connect-simple-ui` — the app binary
- `open-connect-simple-ui.desktop` — launcher for your applications menu
- the icon asset used by the desktop entry

## 2. Extract and install

```bash
tar -xzf open-connect-simple-ui-linux-x86_64.tar.gz
cd open-connect-simple-ui-linux-x86_64
bash ./install-release.sh
```

You can also run it directly if the file is executable:

```bash
./install-release.sh
```

### What the installer does

By default it installs:

- the binary to `~/.local/bin/open-connect-simple-ui`
- the desktop entry to `~/.local/share/applications/`
- the icon to the appropriate icon theme location

### System-wide install

To install for all users instead:

```bash
PREFIX=/usr/local bash ./install-release.sh
```

## 3. Start the app

After installation, start it from the applications menu or from a terminal:

```bash
open-connect-simple-ui
```

## 4. If you prefer to install manually

If you do not want to use the installer script, you can install the files manually:

```bash
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
install -m 0755 ./open-connect-simple-ui "$HOME/.local/bin/open-connect-simple-ui"
install -m 0644 ./open-connect-simple-ui.desktop "$HOME/.local/share/applications/open-connect-simple-ui.desktop"
```

Then refresh app search if needed:

```bash
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
```

## 5. Runtime requirements

The app expects these runtime pieces to be available:

- a Linux desktop session
- `gpclient` installed and working in the terminal
- a working sudo strategy for GUI-driven `gpclient` commands

## 6. Sudo strategy (required)

The app runs `sudo gpclient ...` from a GUI context. Without a non-interactive sudo strategy, connect/disconnect may hang.

Recommended options:

- a scoped `NOPASSWD` sudoers rule for the exact `gpclient` commands
- `sudo -A` with an askpass helper

Do not grant broad unrestricted sudo access.

