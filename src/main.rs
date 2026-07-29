mod app;
mod config;
mod ui;
mod utils;
mod vpn;

fn main() -> gtk::glib::ExitCode {
    utils::logging::init();

    // A multi-thread Tokio runtime backs the VPN manager (process I/O,
    // timers, DNS restoration). GTK owns the main thread's event loop, so
    // we `enter()` the runtime here to make `tokio::spawn` and async I/O
    // usable from GTK callbacks without ever calling `block_on` — the
    // runtime's own worker threads drive everything in the background.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to start Tokio runtime");
    let _guard = runtime.enter();

    app::run()
}
