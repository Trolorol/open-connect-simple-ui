//! Desktop notifications for the five events called out in the spec:
//! VPN Connected, VPN Disconnected, Connection Failed, Authentication
//! Timeout, DNS Restored.

use std::rc::Rc;

use gtk::glib;
use notify_rust::Notification;
use tracing::warn;

use crate::vpn::manager::VpnManager;
use crate::vpn::state::{NotificationKind, VpnEvent};

fn show(kind: NotificationKind) {
    let (summary, body): (&str, &str) = match kind {
        NotificationKind::Connected => ("VPN Connected", "The tunnel is up."),
        NotificationKind::Disconnected => ("VPN Disconnected", "The tunnel has been closed."),
        NotificationKind::ConnectionFailed => (
            "Connection Failed",
            "gpclient reported an error — check the log.",
        ),
        NotificationKind::AuthenticationTimeout => (
            "Authentication Timeout",
            "Browser authentication did not complete in time.",
        ),
        NotificationKind::DnsRestored => {
            ("DNS Restored", "System DNS settings have been restored.")
        }
    };

    if let Err(e) = Notification::new()
        .appname("Open Connect Simple UI")
        .summary(summary)
        .body(body)
        .show()
    {
        warn!("failed to show desktop notification: {e}");
    }
}

/// Spawns a task that listens for `Notify` events and shows them, kept
/// decoupled from the window/tray — call once at startup.
pub fn spawn_listener(manager: Rc<VpnManager>) {
    let mut rx = manager.subscribe();
    glib::MainContext::default().spawn_local(async move {
        loop {
            match rx.recv().await {
                Ok(VpnEvent::Notify(kind)) => show(kind),
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}
