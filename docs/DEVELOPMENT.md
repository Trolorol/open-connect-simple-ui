# Development Guide

This guide is for contributors who want to build and modify the project from source.

## 1. Install build dependencies

On Ubuntu/Debian:

```bash
sudo apt update
sudo apt install -y \
  build-essential pkg-config curl \
  libgtk-4-dev libadwaita-1-dev \
  libglib2.0-dev libdbus-1-dev
```

## 2. Install Rust

If Rust is not already installed:

```bash
curl https://sh.rustup.rs -sSf | sh
source "$HOME/.cargo/env"
rustup toolchain install stable
rustup default stable
```

## 3. Build the app

From the project root:

```bash
cargo check
cargo build
cargo build --release
```

The binaries will be available at:

- `target/debug/open-connect-simple-ui`
- `target/release/open-connect-simple-ui`

## 4. Run locally

```bash
cargo run
```

Or directly:

```bash
./target/debug/open-connect-simple-ui
```

## 5. Install from a local build

```bash
./scripts/install-release.sh ./target/release/open-connect-simple-ui
```

For a system-wide install:

```bash
PREFIX=/usr/local ./scripts/install-release.sh ./target/release/open-connect-simple-ui
```

## 6. Useful project commands

```bash
make build
make install
make uninstall
make clean
```

## 7. Suggested verification steps

Before opening a PR, verify:

```bash
cargo check
cargo test --no-run
cargo build --release
```
