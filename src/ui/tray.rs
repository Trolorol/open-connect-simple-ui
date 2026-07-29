//! System tray icon (StatusNotifierItem via D-Bus) — GTK4 dropped the old
//! `GtkStatusIcon`/AppIndicator-via-GTK APIs, so this goes through `ksni`
//! directly. Reflects connection state as icon color per the spec (red =
//! disconnected, yellow = transitional, green = connected) and exposes
//! Show Window / Connect / Disconnect / Quit.
//!
//! `ksni::TrayService` runs its own D-Bus event loop on a dedicated thread
//! (see `app::spawn_tray`), so menu clicks arrive on that thread — they're
//! forwarded to the GTK main thread via an unbounded channel rather than
//! touching any GTK widget directly here.

use ksni::menu::{MenuItem, StandardItem};
use ksni::{ToolTip, Tray};
use tokio::sync::mpsc::UnboundedSender;

use crate::vpn::state::{ConnectionState, TrayColor};

#[derive(Debug, Clone, Copy)]
pub enum TrayCommand {
    ShowWindow,
    Connect,
    Disconnect,
    Quit,
}

pub struct AppTray {
    pub state: ConnectionState,
    pub commands: UnboundedSender<TrayCommand>,
}

impl Tray for AppTray {
    fn id(&self) -> String {
        "open-connect-simple-ui".into()
    }

    fn title(&self) -> String {
        "Open Connect Simple UI".into()
    }

    fn icon_name(&self) -> String {
        // Relies on the icon theme providing these standard
        // freedesktop/GNOME names. Ship a custom icon set under
        // `assets/icons/` and swap this for a bundled `icon_theme_path` +
        // fixed name if you want a look that doesn't depend on the user's
        // theme (many themes don't distinguish "acquiring" from "up").
        match self.state.tray_color() {
            TrayColor::Red => "network-vpn-disconnected-symbolic".into(),
            TrayColor::Yellow => "network-vpn-acquiring-symbolic".into(),
            TrayColor::Green => "network-vpn-symbolic".into(),
        }
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Open Connect Simple UI".into(),
            description: self.state.label().into(),
            icon_name: self.icon_name(),
            icon_pixmap: Vec::new(),
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let can_connect = self.state.can_connect();
        let can_disconnect = self.state.can_disconnect();

        vec![
            StandardItem {
                label: "Show Window".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.commands.send(TrayCommand::ShowWindow);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Connect".into(),
                enabled: can_connect,
                activate: Box::new(|this: &mut Self| {
                    let _ = this.commands.send(TrayCommand::Connect);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Disconnect".into(),
                enabled: can_disconnect,
                activate: Box::new(|this: &mut Self| {
                    let _ = this.commands.send(TrayCommand::Disconnect);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.commands.send(TrayCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}
