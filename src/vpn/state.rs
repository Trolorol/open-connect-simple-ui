//! Connection state machine shared between the VPN manager and the UI.
//!
//! The UI never mutates this directly — it only reacts to `VpnEvent`s
//! broadcast by the `VpnManager`. This keeps the "UI must never directly
//! execute VPN commands" rule from the spec easy to enforce: there is
//! simply nothing on this type to call that would do so.

use std::time::Instant;

/// Mirrors the flow in the spec:
/// Disconnected -> Connecting -> WaitingForBrowserAuth -> Authenticating
/// -> Connected -> Disconnecting -> Disconnected, with `Failed` reachable
/// from any of the transitional states.
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    WaitingForBrowserAuth,
    Authenticating,
    Connected(ConnectedInfo),
    Disconnecting,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConnectedInfo {
    pub since: Instant,
    pub ip: Option<String>,
}

impl ConnectionState {
    pub fn label(&self) -> &'static str {
        match self {
            ConnectionState::Disconnected => "Disconnected",
            ConnectionState::Connecting => "Connecting",
            ConnectionState::WaitingForBrowserAuth => "Waiting for Browser Authentication",
            ConnectionState::Authenticating => "Authenticating",
            ConnectionState::Connected(_) => "Connected",
            ConnectionState::Disconnecting => "Disconnecting",
            ConnectionState::Failed(_) => "Failed",
        }
    }

    /// Tray icon color per the spec: red/yellow/green.
    pub fn tray_color(&self) -> TrayColor {
        match self {
            ConnectionState::Connected(_) => TrayColor::Green,
            ConnectionState::Disconnected | ConnectionState::Failed(_) => TrayColor::Red,
            _ => TrayColor::Yellow,
        }
    }

    pub fn can_connect(&self) -> bool {
        matches!(
            self,
            ConnectionState::Disconnected | ConnectionState::Failed(_)
        )
    }

    pub fn can_disconnect(&self) -> bool {
        !self.can_connect() && !matches!(self, ConnectionState::Disconnecting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayColor {
    Red,
    Yellow,
    Green,
}

/// Events the VPN manager broadcasts. The window, tray, and notification
/// modules each subscribe to their own copy of this stream instead of
/// polling state or reaching into the manager's internals.
#[derive(Debug, Clone)]
pub enum VpnEvent {
    StateChanged(ConnectionState),
    LogLine(String),
    Notify(NotificationKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Connected,
    Disconnected,
    ConnectionFailed,
    AuthenticationTimeout,
    DnsRestored,
}
