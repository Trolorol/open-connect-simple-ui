//! User configuration, stored as TOML in the XDG config directory
//! (`~/.config/open-connect-simple-ui/config.toml`).
//!
//! The spec's example config is YAML-flavored; this uses TOML instead,
//! which is the more idiomatic choice in the Rust ecosystem (better serde
//! integration, actively maintained parser). The field names and defaults
//! match the spec 1:1.

use std::path::PathBuf;

use adw::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};

fn default_browser() -> String {
    "default".to_string()
}

fn default_portal() -> String {
    "vpn.example.com".to_string()
}

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

fn default_auth_timeout() -> u64 {
    120
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_portal")]
    pub portal: String,

    #[serde(default = "default_browser")]
    pub browser: String,

    #[serde(default = "default_true")]
    pub restore_dns: bool,

    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,

    #[serde(default = "default_false")]
    pub auto_connect: bool,

    /// Not in the spec's example config — added so the "Authentication
    /// Timeout" notification has a concrete threshold to trigger on.
    /// Raise this if your SSO/MFA flow routinely takes longer.
    #[serde(default = "default_auth_timeout")]
    pub auth_timeout_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            portal: default_portal(),
            browser: default_browser(),
            restore_dns: true,
            minimize_to_tray: true,
            auto_connect: false,
            auth_timeout_secs: default_auth_timeout(),
        }
    }
}

impl Config {
    pub fn config_path() -> anyhow::Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("org", "openconnect", "open-connect-simple-ui")
            .ok_or_else(|| anyhow::anyhow!("could not determine the config directory"))?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    pub fn prompt_for_portal(parent: Option<&gtk::Window>, initial_value: Option<&str>) -> Option<String> {
        let default_value = default_portal();
        let initial_value = initial_value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(default_value.as_str())
            .to_string();

        let window = gtk::Window::builder()
            .title("Configure VPN portal")
            .modal(true)
            .destroy_with_parent(true)
            .resizable(false)
            .default_width(420)
            .build();
        if let Some(parent) = parent {
            window.set_transient_for(Some(parent));
        }

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_margin_top(12);
        content.set_margin_bottom(12);
        content.set_margin_start(12);
        content.set_margin_end(12);

        let label = gtk::Label::new(Some(
            "Enter the VPN portal domain or hostname for your provider:",
        ));
        label.set_wrap(true);
        label.set_width_chars(36);

        let entry = gtk::Entry::builder()
            .text(&initial_value)
            .activates_default(true)
            .hexpand(true)
            .build();
        entry.grab_focus();
        entry.select_region(0, entry.text_length() as i32);

        let hint = gtk::Label::new(Some(
            "This value is saved for future use in your user config.",
        ));
        hint.add_css_class("dim-label");
        hint.set_wrap(true);

        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.set_halign(gtk::Align::End);

        let save_button = gtk::Button::with_label("Save");
        let cancel_button = gtk::Button::with_label("Cancel");
        buttons.append(&cancel_button);
        buttons.append(&save_button);

        content.append(&label);
        content.append(&entry);
        content.append(&hint);
        content.append(&buttons);
        window.set_child(Some(&content));

        let (tx, rx) = std::sync::mpsc::channel();
        let main_loop = glib::MainLoop::new(None, false);

        let loop_for_save = main_loop.clone();
        let tx_save = tx.clone();
        let entry_for_save = entry.clone();
        save_button.connect_clicked(move |_| {
            let value = entry_for_save.text().to_string().trim().to_string();
            let _ = tx_save.send(if value.is_empty() { None } else { Some(value) });
            loop_for_save.quit();
        });

        let loop_for_cancel = main_loop.clone();
        let tx_cancel = tx.clone();
        cancel_button.connect_clicked(move |_| {
            let _ = tx_cancel.send(None);
            loop_for_cancel.quit();
        });

        let loop_for_close = main_loop.clone();
        let tx_close = tx.clone();
        window.connect_close_request(move |_| {
            let _ = tx_close.send(None);
            loop_for_close.quit();
            gtk::glib::Propagation::Stop
        });

        let entry_for_activate = entry.clone();
        let loop_for_activate = main_loop.clone();
        let tx_activate = tx.clone();
        entry.connect_activate(move |_| {
            let value = entry_for_activate.text().to_string().trim().to_string();
            let _ = tx_activate.send(if value.is_empty() { None } else { Some(value) });
            loop_for_activate.quit();
        });

        window.present();
        main_loop.run();
        let result = rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap_or(None);
        window.close();
        result
    }

    /// Loads config from disk, prompting once on first run so the user can
    /// define the VPN domain that this installation should use.
    pub fn load_or_default(_app: &adw::Application) -> anyhow::Result<Self> {
        let path = Self::config_path()?;
        if !path.exists() {
            let portal = Self::prompt_for_portal(None, None).unwrap_or_else(default_portal);
            let cfg = Self {
                portal,
                browser: default_browser(),
                restore_dns: true,
                minimize_to_tray: true,
                auto_connect: false,
                auth_timeout_secs: default_auth_timeout(),
            };
            cfg.save()?;
            return Ok(cfg);
        }
        let raw = std::fs::read_to_string(&path)?;
        Ok(toml::from_str(&raw)?)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)?;
        std::fs::write(&path, raw)?;
        Ok(())
    }
}
