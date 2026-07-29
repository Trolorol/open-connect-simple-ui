//! Wires together config, the VPN manager, the main window, the tray icon,
//! and desktop notifications into one running GTK application.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use tokio::sync::mpsc;
use tracing::error;

use crate::config::Config;
use crate::ui::notification;
use crate::ui::tray::{AppTray, TrayCommand};
use crate::ui::window::MainWindow;
use crate::vpn::manager::VpnManager;
use crate::vpn::state::{ConnectionState, VpnEvent};

const APP_ID: &str = "org.openconnect.simple-ui";

pub fn run() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();

    app.connect_activate(|app| {
        let config = Config::load_or_default(app).unwrap_or_else(|e| {
            error!("failed to load config, using defaults: {e}");
            Config::default()
        });
        let auto_connect = config.auto_connect;
        let portal = config.portal.clone();

        let manager = Rc::new(VpnManager::new(config));

        let window = MainWindow::new(app, manager.clone(), &portal);
        notification::spawn_listener(manager.clone());
        spawn_tray(app, manager.clone(), window.clone());

        {
            let manager = manager.clone();
            glib::MainContext::default().spawn_local(async move {
                manager.recover_stale_session().await;
            });
        }

        if auto_connect {
            let manager = manager.clone();
            glib::MainContext::default().spawn_local(async move {
                manager.connect().await;
            });
        }

        window.window.present();
    });

    app.run()
}

/// Spawns the tray icon on its own thread — `ksni::TrayService` runs its
/// own D-Bus event loop — and bridges its menu clicks back to the GTK main
/// thread via an unbounded channel.
fn spawn_tray(app: &adw::Application, manager: Rc<VpnManager>, window: Rc<MainWindow>) {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<TrayCommand>();

    let tray = AppTray {
        // Always `Disconnected` at startup — the manager hasn't done
        // anything yet, so there's nothing to query.
        state: ConnectionState::Disconnected,
        commands: cmd_tx,
    };
    let service = ksni::TrayService::new(tray);
    let handle = service.handle();
    service.spawn();

    // Keep the tray's displayed state in sync with the VPN manager.
    {
        let mut rx = manager.subscribe();
        let handle = handle.clone();
        glib::MainContext::default().spawn_local(async move {
            loop {
                match rx.recv().await {
                    Ok(VpnEvent::StateChanged(state)) => {
                        handle.update(|tray: &mut AppTray| tray.state = state);
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    // Dispatch tray menu clicks back onto the GTK thread.
    let app = app.clone();
    glib::MainContext::default().spawn_local(async move {
        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                TrayCommand::ShowWindow => window.window.present(),
                TrayCommand::Connect => {
                    let m = manager.clone();
                    glib::MainContext::default().spawn_local(async move { m.connect().await });
                }
                TrayCommand::Disconnect => {
                    let m = manager.clone();
                    glib::MainContext::default().spawn_local(async move { m.disconnect().await });
                }
                TrayCommand::Quit => {
                    let m = manager.clone();
                    let app = app.clone();
                    glib::MainContext::default().spawn_local(async move {
                        // Best-effort graceful disconnect (restores DNS)
                        // before exiting. If this is skipped entirely —
                        // e.g. the process is killed outright — the
                        // startup `recover_stale_session` check is the
                        // real safety net for DNS restoration.
                        if m.current_state().await.can_disconnect() {
                            m.disconnect().await;
                        }
                        app.quit();
                    });
                }
            }
        }
    });
}
