# AI + Developer Handoff Notes

This file is for future maintainers (human or AI) working on this repository.

## Core Architecture Rules

1. UI must never execute VPN commands directly.
2. All VPN lifecycle operations go through `VpnManager`.
3. UI reacts to `VpnEvent` stream; do not add polling loops in UI.
4. Keep DNS restore logic centralized in `src/vpn/dns.rs`.
5. Preserve state-machine-driven behavior from `src/vpn/state.rs`.

## Key Entry Points

- App bootstrap: `src/main.rs`
- Composition root: `src/app/mod.rs`
- VPN orchestration: `src/vpn/manager.rs`
- Process bridge: `src/vpn/process.rs`
- DNS safety: `src/vpn/dns.rs`

## Safety-Critical Behavior

- Always restore DNS on disconnect paths.
- Keep startup stale-session recovery enabled (`recover_stale_session`).
- Avoid changes that can leave system networking in modified state.

## Known Operational Constraint

GUI apps do not have a terminal for interactive sudo prompts.

If authentication is not handled via NOPASSWD or askpass strategy, `sudo gpclient` may block.

When changing process launch behavior in `src/vpn/process.rs`, test the no-TTY path explicitly.

## Coding Guidelines

- Keep modules small and responsibility-focused.
- Prefer explicit state transitions over implicit side effects.
- Emit `VpnEvent::LogLine` for observable process output.
- Keep tray/window/notification subscriptions independent.
- Use structured logging (`tracing`) for all failures and state edges.

## Suggested Change Workflow

1. `cargo fmt`
2. `cargo clippy --all-targets --all-features`
3. `cargo check`
4. `cargo test --no-run`
5. Manual smoke test: connect -> browser auth -> connected -> disconnect

## High-Value Next Tasks

- Add test coverage for state transition parser regexes in `src/vpn/manager.rs`.
- Add integration tests for DNS backup/restore edge cases.
- Add desktop packaging assets (`.desktop`, icon theme files).
- Add optional provider backend for `openconnect`.
