mod about;
mod actions;
mod actions_object;
mod bus;
mod cases;
mod chat_object;
mod client_object;
mod copies;
mod copies_object;
mod drag_object;
mod events;
mod explore_object;
mod exports_object;
mod faces_object;
mod feed;
mod fmp4;
mod frigate;
#[cfg(test)]
mod fuzz;
mod g711;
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
mod lock;
mod logger;
mod matroska;
mod memory;
mod microphone;
mod model;
mod motion;
mod motion_object;
mod movement;
mod movement_object;
mod native;
mod period;
mod pictures;
mod popup;
mod power;
mod power_object;
mod preroll;
mod preroll_object;
mod proxy;
#[cfg(test)]
mod qml_parts;
mod recorded;
mod recorded_object;
mod recording;
mod request_object;
mod servers;
mod session;
mod shortcuts;
mod shortcuts_object;
mod stream_info;
mod stream_info_object;
mod sync;
mod talk;
mod talk_object;
mod taskbar;
mod taskbar_object;
mod timeline;
mod tray;
mod update;
mod update_object;
mod variant;
mod view;
mod watch;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(exit_code_from_running_copy) = tray::cli(&args) {
        std::process::exit(exit_code_from_running_copy);
    }
    memory::limit_before_any_thread_starts();
    logger::init();
    let another_copy_started_meanwhile = !instance::claim();
    if another_copy_started_meanwhile {
        tray::cli(&args);
        return;
    }
    session::init_tls();
    client_object::migrate_autostart();
    lock::remove();
    let code = native::run_app();
    shortcuts_object::stop();
    lock::allow(Vec::new());
    events::settle();
    std::process::exit(code);
}
