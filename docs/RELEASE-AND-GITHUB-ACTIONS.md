# Release Build Flow

This project supports two ways to produce a release build.

## 1. Fast path: use a locally built binary

If you want GitHub Actions to finish quickly, build the release binary locally and commit that binary to the repository before pushing.

```bash
cargo build --release
```

The workflow checks for the binary at:

```text
target/release/open-connect-simple-ui
```

If that file is present, GitHub Actions will skip the Rust build step and package the existing binary directly into the release archive.

## 2. Standard path: let GitHub build it

If no prebuilt binary is present, the workflow will install the required Linux dependencies, set up Rust, and build the app in GitHub Actions.

This is slower, but it works when you do not want to commit a built binary.

## 3. Release artifact contents

The packaged release tarball contains:

- the app binary
- the installer script
- the icon file
- the desktop entry file

## 4. Triggering a build or a release

The current workflow behaves like this:

- A normal push to a feature branch does not trigger a build.
- A push to the main branch does trigger the build workflow.
- Opening a pull request does not trigger a build by itself.
- Merging a pull request into main does trigger a build, because that update lands on main.

If you only want a build artifact in GitHub Actions, merging to main is enough.

If you want a GitHub Release with downloadable assets, you also need to push a version tag such as:

```bash
git tag v0.1.0
git push origin v0.1.0
```

That tag push will trigger the release job and upload the packaged archive to GitHub Releases.
