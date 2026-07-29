# Open Connect Simple UI

Native Linux GTK4/Libadwaita desktop wrapper around `gpclient`.

This app does not implement VPN protocols. It manages the lifecycle and UX around existing CLI VPN tooling.

## Quick install for most users

You do not need Rust or Cargo to use the released build.

1. Download the release tarball from GitHub Releases.
2. Extract it.
3. Run the installer script.

```bash
tar -xzf open-connect-simple-ui-linux-x86_64.tar.gz
cd open-connect-simple-ui-linux-x86_64
bash ./install-release.sh
```

The installer places the binary in `~/.local/bin` by default and adds a desktop launcher so the app appears in your applications menu.

For a system-wide install:

```bash
PREFIX=/usr/local bash ./install-release.sh
```

If you prefer to install manually, see [docs/INSTALL.md](docs/INSTALL.md).

## For developers

If you want to build the app from source, follow the steps in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## Features

- GTK4 + Libadwaita main window
- Tray integration (`ksni`) with state colors and actions
- State-machine-driven UI
- Browser-based SSO/MFA flow support (`gpclient --browser default`)
- Desktop notifications for connect, disconnect, failure, and DNS restore
- DNS backup/restore safety logic with startup stale-session recovery
- Provider abstraction (`VpnProvider`) for future `openconnect`/other backends

## Documentation

- Install guide: [docs/INSTALL.md](docs/INSTALL.md)
- Development guide: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)
- Release and GitHub Actions guide: [docs/RELEASE-AND-GITHUB-ACTIONS.md](docs/RELEASE-AND-GITHUB-ACTIONS.md)

## First use

1. Launch the app from your applications menu or by running `open-connect-simple-ui`.
2. Confirm the portal in the config is correct.
3. Click `Connect`.
4. Complete browser-based SSO/MFA.
5. Return to the app and monitor the connection state.

## Important: sudo and GUI apps

`gpclient` commands require root. A GUI process has no TTY, so interactive sudo password prompts can hang.

Use one of these strategies:

- A scoped `NOPASSWD` sudoers rule for the exact `gpclient` commands
- `sudo -A` with a configured askpass helper

Without one of these, connect/disconnect may stall.
