# Rust Gallery

Aplikasi galeri foto Android sederhana, ditulis dengan Rust (eframe/egui).

Fitur: pindai DCIM/Pictures/Download, grid thumbnail (dimuat di background),
penampil layar penuh dengan geser kiri/kanan, minta izin baca gambar saat runtime.

## Build lokal
```bash
rustup target add aarch64-linux-android
cargo install cargo-apk --locked
# butuh ANDROID_HOME dan ANDROID_NDK_ROOT (NDK dari Android Studio -> SDK Manager)
cargo apk build --release --lib      # hasil: target/release/apk/RustGallery.apk
cargo apk run --release --lib        # install & jalankan ke HP (USB debugging)
```
Tes di PC: `cargo run --example desktop`

## GitHub
Setiap push ke `main` menjalankan workflow **Build APK**; unduh APK dari tab
Actions -> Artifacts. (Pakai debug keystore, cukup untuk sideload/uji.)
