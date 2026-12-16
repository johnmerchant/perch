mod client_object;
mod events;
mod instance;
mod native;
mod proxy;
mod session;
mod tray;

fn main() {
    // ureq and tungstenite share rustls; pick its crypto once for both.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // The tray applet's commands: answered by the running copy.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = tray::cli(&args) {
        std::process::exit(code);
    }
    if !instance::claim() {
        return; // the running copy shows its window instead
    }
    std::process::exit(native::run_app());
}
