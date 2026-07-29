//! The main application window: status, controls, and a live log view.
//!
//! GTK's main loop is single-threaded and not `Send`; the VPN manager's
//! actual work happens on a Tokio runtime instead (see `main.rs`). We
//! bridge the two with `glib::MainContext::spawn_local`, which lets a
//! future `.await` on Tokio-backed channels while still being polled by
//! the GTK main loop, with no thread-hopping required.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::glib;

use crate::vpn::manager::VpnManager;
use crate::vpn::state::{ConnectionState, TrayColor, VpnEvent};

const WINDOW_HEIGHT: i32 = 620;
const STATE_STYLE_CLASSES: [&str; 3] = ["success", "warning", "error"];

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    status_icon: gtk::Image,
    status_label: gtk::Label,
    duration_row: adw::ActionRow,
    ip_row: adw::ActionRow,
    connect_button: gtk::Button,
    disconnect_button: gtk::Button,
    edit_button: gtk::Button,
    portal_row: adw::ActionRow,
    portal_value: RefCell<String>,
    log_buffer: gtk::TextBuffer,
    log_view: gtk::TextView,
    duration_start: RefCell<Option<Instant>>,
}

impl MainWindow {
    pub fn new(app: &adw::Application, manager: Rc<VpnManager>, portal: &str) -> Rc<Self> {
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Open Connect Simple UI")
            .default_width(420)
            .default_height(WINDOW_HEIGHT)
            .resizable(false)
            .build();
        window.set_icon_name(Some("network-vpn"));

        // Header: brand mark + title/subtitle live in the header bar
        // itself (via AdwWindowTitle) instead of a separate banner row in
        // the content area — one less thing competing for vertical space,
        // which matters once the log panel can collapse the window down
        // to `COMPACT_HEIGHT`.
        let header = adw::HeaderBar::new();
        let window_title =
            adw::WindowTitle::new("Open Connect Simple UI", "Simple VPN connection helper");
        header.set_title_widget(Some(&window_title));

        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_top(0);
        root.set_margin_bottom(16);
        root.set_margin_start(16);
        root.set_margin_end(16);

        // Status row: a small recolorable dot icon + text. Using the
        // `success`/`warning`/`error` style classes (instead of raw emoji)
        // means the color comes from the user's actual GTK theme — it
        // stays legible in dark mode, high-contrast themes, etc., and
        // doesn't depend on the system having a colored emoji font.
        let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let status_icon = gtk::Image::from_icon_name("media-record-symbolic");
        status_icon.set_pixel_size(14);
        let status_label = gtk::Label::new(Some("Disconnected"));
        status_label.add_css_class("title-2");
        status_row.append(&status_icon);
        status_row.append(&status_label);

        // Info: a native libadwaita list instead of a raw Grid — matches
        // GNOME's settings-row look or free (dividers, alignment, hover)
        // rather than hand-rolling it.
        let info_group = adw::PreferencesGroup::new();
        let portal_row = adw::ActionRow::builder()
            .title("Portal")
            .subtitle(portal)
            .activatable(true)
            .build();
        let duration_row = adw::ActionRow::builder()
            .title("Duration")
            .subtitle("--:--:--")
            .build();
        let ip_row = adw::ActionRow::builder()
            .title("IP Address")
            .subtitle("—")
            .build();
        info_group.add(&portal_row);
        info_group.add(&duration_row);
        info_group.add(&ip_row);

        let button_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let connect_content = adw::ButtonContent::builder()
            .icon_name("network-vpn-symbolic")
            .label("Connect")
            .build();
        let connect_button = gtk::Button::builder().child(&connect_content).build();
        connect_button.add_css_class("suggested-action");
        connect_button.add_css_class("pill");

        let disconnect_content = adw::ButtonContent::builder()
            .icon_name("process-stop-symbolic")
            .label("Disconnect")
            .build();
        let disconnect_button = gtk::Button::builder().child(&disconnect_content).build();
        disconnect_button.add_css_class("destructive-action");
        disconnect_button.add_css_class("pill");
        disconnect_button.set_sensitive(false);

        let edit_button = gtk::Button::with_label("Edit Portal");
        edit_button.add_css_class("pill");

        button_row.append(&connect_button);
        button_row.append(&disconnect_button);
        button_row.append(&edit_button);
        button_row.set_halign(gtk::Align::Start);

        let log_buffer = gtk::TextBuffer::new(None::<&gtk::TextTagTable>);
        let log_view = gtk::TextView::builder()
            .buffer(&log_buffer)
            .editable(false)
            .monospace(true)
            .top_margin(6)
            .bottom_margin(6)
            .left_margin(8)
            .right_margin(8)
            .build();
        let log_scroller = gtk::ScrolledWindow::builder()
            .child(&log_view)
            .vexpand(false)
            .min_content_height(180)
            .build();
        log_scroller.add_css_class("card");

        let log_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let log_caption = gtk::Label::new(Some("Logs"));
        log_caption.set_halign(gtk::Align::Start);
        log_caption.set_hexpand(true);
        log_caption.add_css_class("dim-label");
        log_header.append(&log_caption);

        root.append(&status_row);
        root.append(&info_group);
        root.append(&button_row);
        root.append(&log_header);
        root.append(&log_scroller);

        let clamp = adw::Clamp::builder().maximum_size(440).child(&root).build();

        let toolbar_view = adw::ToolbarView::new();
        toolbar_view.add_top_bar(&header);
        toolbar_view.set_content(Some(&clamp));
        window.set_content(Some(&toolbar_view));

        let this = Rc::new(Self {
            window,
            status_icon,
            status_label,
            duration_row,
            ip_row,
            connect_button,
            disconnect_button,
            edit_button,
            portal_row,
            portal_value: RefCell::new(portal.to_string()),
            log_buffer,
            log_view,
            duration_start: RefCell::new(None),
        });

        this.set_status_style("error"); // starting state is Disconnected
        this.wire_buttons(manager.clone(), portal.to_string());
        this.spawn_event_listener(manager);
        this.spawn_duration_ticker();

        this
    }

    fn wire_buttons(self: &Rc<Self>, manager: Rc<VpnManager>, _initial_portal: String) {
        let m = manager.clone();
        self.connect_button.connect_clicked(move |_| {
            let m = m.clone();
            glib::MainContext::default().spawn_local(async move {
                m.connect().await;
            });
        });

        let m = manager.clone();
        self.disconnect_button.connect_clicked(move |_| {
            let m = m.clone();
            glib::MainContext::default().spawn_local(async move {
                m.disconnect().await;
            });
        });

        let manager_for_edit = manager.clone();
        let this_for_edit = self.clone();
        self.edit_button.connect_clicked(move |_| {
            let initial_value = this_for_edit.portal_value.borrow().clone();
            let manager = manager_for_edit.clone();
            Self::edit_portal(&this_for_edit, initial_value, manager);
        });

        let manager_for_row = manager.clone();
        let this_for_row = self.clone();
        self.portal_row.connect_activated(move |_| {
            let initial_value = this_for_row.portal_value.borrow().clone();
            let manager = manager_for_row.clone();
            Self::edit_portal(&this_for_row, initial_value, manager);
        });
    }

    fn edit_portal(self: &Rc<Self>, initial_value: String, manager: Rc<VpnManager>) {
        let default_value = initial_value.trim().to_string();

        let popup = gtk::Window::builder()
            .title("Configure VPN portal")
            .modal(true)
            .destroy_with_parent(true)
            .resizable(false)
            .default_width(420)
            .build();
        popup.set_transient_for(Some(self.window.upcast_ref::<gtk::Window>()));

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
            .text(&default_value)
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
        save_button.add_css_class("suggested-action");
        let cancel_button = gtk::Button::with_label("Cancel");
        buttons.append(&cancel_button);
        buttons.append(&save_button);

        content.append(&label);
        content.append(&entry);
        content.append(&hint);
        content.append(&buttons);
        popup.set_child(Some(&content));

        let popup_for_cancel = popup.clone();
        cancel_button.connect_clicked(move |_| {
            popup_for_cancel.set_visible(false);
            popup_for_cancel.close();
        });

        let popup_for_activate = popup.clone();
        let save_button_for_activate = save_button.clone();
        entry.connect_activate(move |_| {
            // Use the same path as clicking Save so behavior stays identical.
            save_button_for_activate.emit_clicked();
            popup_for_activate.close();
        });

        let this_for_save = self.clone();
        let manager_for_save = manager.clone();
        let popup_for_save = popup.clone();
        let entry_for_save = entry.clone();
        save_button.connect_clicked(move |_| {
            let new_portal = entry_for_save.text().to_string().trim().to_string();
            popup_for_save.set_visible(false);
            popup_for_save.close();
            if new_portal.is_empty() {
                return;
            }

            let this = this_for_save.clone();
            let manager = manager_for_save.clone();
            glib::MainContext::default().spawn_local(async move {
                if let Err(err) = manager.update_portal(&new_portal).await {
                    eprintln!("failed to save portal: {err}");
                } else {
                    *this.portal_value.borrow_mut() = new_portal.clone();
                    this.portal_row.set_subtitle(&new_portal);
                }
            });
        });

        popup.connect_close_request(|w| {
            w.set_visible(false);
            gtk::glib::Propagation::Proceed
        });

        popup.present();
    }

    /// Bridges the Tokio-backed `broadcast::Receiver<VpnEvent>` into GTK's
    /// main loop.
    fn spawn_event_listener(self: &Rc<Self>, manager: Rc<VpnManager>) {
        let mut rx = manager.subscribe();
        let this = self.clone();
        glib::MainContext::default().spawn_local(async move {
            loop {
                match rx.recv().await {
                    Ok(event) => this.handle_event(event),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!("UI event listener lagged, dropped {n} events");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    fn handle_event(self: &Rc<Self>, event: VpnEvent) {
        match event {
            VpnEvent::StateChanged(state) => self.apply_state(state),
            VpnEvent::LogLine(line) => self.append_log(&line),
            // Desktop notifications are handled by `ui::notifications`,
            // which subscribes independently — nothing to do here.
            VpnEvent::Notify(_) => {}
        }
    }

    fn set_status_style(&self, class: &'static str) {
        for c in STATE_STYLE_CLASSES {
            self.status_icon.remove_css_class(c);
            self.status_label.remove_css_class(c);
        }
        self.status_icon.add_css_class(class);
        self.status_label.add_css_class(class);
    }

    fn apply_state(self: &Rc<Self>, state: ConnectionState) {
        self.append_log_separator(&format!("STATE => {}", state.label()));

        self.status_label.set_label(state.label());
        self.set_status_style(match state.tray_color() {
            TrayColor::Green => "success",
            TrayColor::Yellow => "warning",
            TrayColor::Red => "error",
        });
        self.connect_button.set_sensitive(state.can_connect());
        self.disconnect_button.set_sensitive(state.can_disconnect());

        match &state {
            ConnectionState::Connected(info) => {
                self.ip_row.set_subtitle(info.ip.as_deref().unwrap_or("—"));
                *self.duration_start.borrow_mut() = Some(info.since);
            }
            ConnectionState::Failed(reason) => {
                self.ip_row.set_subtitle("—");
                self.duration_row.set_subtitle("--:--:--");
                *self.duration_start.borrow_mut() = None;
                self.append_log(&format!("[failed] {reason}"));
            }
            ConnectionState::Disconnected => {
                self.ip_row.set_subtitle("—");
                self.duration_row.set_subtitle("--:--:--");
                *self.duration_start.borrow_mut() = None;
            }
            _ => {}
        }
    }

    fn append_log(&self, line: &str) {
        let mut end = self.log_buffer.end_iter();
        self.log_buffer.insert(&mut end, &format!("{line}\n"));
        let mark = self
            .log_buffer
            .create_mark(None, &self.log_buffer.end_iter(), false);
        self.log_view.scroll_mark_onscreen(&mark);
    }

    fn append_log_separator(&self, label: &str) {
        let separator = format!("\n---------------- {label} ----------------\n");
        let mut end = self.log_buffer.end_iter();
        self.log_buffer.insert(&mut end, &separator);
    }

    fn spawn_duration_ticker(self: &Rc<Self>) {
        let this = self.clone();
        glib::timeout_add_seconds_local(1, move || {
            if let Some(since) = *this.duration_start.borrow() {
                let elapsed = since.elapsed();
                let hrs = elapsed.as_secs() / 3600;
                let mins = (elapsed.as_secs() % 3600) / 60;
                let secs = elapsed.as_secs() % 60;
                this.duration_row
                    .set_subtitle(&format!("{hrs:02}:{mins:02}:{secs:02}"));
            }
            glib::ControlFlow::Continue
        });
    }
}
