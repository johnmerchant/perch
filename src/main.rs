mod about;
mod cases;
mod chat_object;
mod client_object;
mod events;
mod explore_object;
mod exports_object;
mod faces_object;
mod frigate;
#[cfg(test)]
mod fuzz;
mod gamepad;
mod gamepad_object;
mod grid_object;
mod health;
mod health_object;
mod instance;
mod krunner;
mod krunner_object;
mod krunner_query;
mod live;
mod live_object;
mod live_popup;
mod live_popup_object;
mod logger;
mod model;
mod motion;
mod motion_object;
mod movement;
mod movement_object;
mod native;
mod period;
mod pictures;
mod popup;
mod proxy;
mod request_object;
mod servers;
mod session;
mod shortcuts;
mod shortcuts_object;
mod sync;
mod timeline;
mod tray;
mod variant;
mod view;
mod watch;

fn main() {
    // The tray applet's commands: answered by the running copy.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = tray::cli(&args) {
        std::process::exit(code);
    }
    logger::init();
    if !instance::claim() {
        return; // the running copy shows its window instead
    }
    session::init_tls();
    client_object::migrate_autostart();
    let code = native::run_app();
    shortcuts_object::stop();
    events::settle();
    std::process::exit(code);
}
