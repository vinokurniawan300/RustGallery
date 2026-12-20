// Uji coba di PC: cargo run --example desktop
fn main() {
    #[cfg(not(target_os = "android"))]
    rust_gallery::run_desktop();
}
