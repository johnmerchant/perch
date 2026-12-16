mod client_object;
mod events;
mod instance;
mod native;
mod proxy;
mod session;

fn main() {
    // ureq and tungstenite share rustls; pick its crypto once for both.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    if !instance::claim() {
        return; // the running copy shows its window instead
    }
    std::process::exit(native::run_app());
}
