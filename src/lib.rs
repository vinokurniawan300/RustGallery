//! Rust Gallery: galeri foto sederhana (egui/eframe) untuk Android & desktop.
use eframe::egui::{self, pos2, vec2, Color32, ColorImage, Rect, Sense, TextureHandle, TextureOptions};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "android")]
mod android;

const EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];
const THUMB_PX: u32 = 256;
const FULL_PX: u32 = 2048;

// ---------------------------------------------------------------- platform
#[derive(Clone)]
pub struct Host {
    #[cfg(target_os = "android")]
    app: android_activity::AndroidApp,
}

impl Host {
    #[cfg(target_os = "android")]
    pub fn new(app: android_activity::AndroidApp) -> Self {
        Host { app }
    }
    #[cfg(not(target_os = "android"))]
    pub fn desktop() -> Self {
        Host {}
    }

    fn has_permission(&self) -> bool {
        #[cfg(target_os = "android")]
        return android::has_permission(&self.app);
        #[cfg(not(target_os = "android"))]
        true
    }

    fn request_permission(&self) {
        #[cfg(target_os = "android")]
        android::request_permission(&self.app);
    }

    fn media_dirs(&self) -> Vec<PathBuf> {
        #[cfg(target_os = "android")]
        {
            ["DCIM", "Pictures", "Download"]
                .iter()
                .map(|d| PathBuf::from("/storage/emulated/0").join(d))
                .collect()
        }
        #[cfg(not(target_os = "android"))]
        {
            let home = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .unwrap_or_default();
            vec![PathBuf::from(home).join("Pictures")]
        }
    }

    fn top_inset(&self) -> f32 {
        if cfg!(target_os = "android") { 32.0 } else { 0.0 }
    }
}

// ----------------------------------------------------------------- loading
enum Job {
    Thumb(usize, PathBuf),
    Full(usize, PathBuf),
}
enum Done {
    Thumb(usize, ColorImage),
    Full(usize, ColorImage),
    Scan(Vec<PathBuf>),
}

fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn scan(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<(SystemTime, PathBuf)> = vec![];
    let mut stack: Vec<PathBuf> = dirs.to_vec();
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with('.') {
                continue; // lewati .thumbnails, .trashed, dll
            }
            let Ok(md) = e.metadata() else { continue };
            let p = e.path();
            if md.is_dir() {
                stack.push(p);
            } else if is_image(&p) {
                out.push((md.modified().unwrap_or(UNIX_EPOCH), p));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0)); // terbaru dulu
    out.into_iter().map(|x| x.1).collect()
}

fn load(path: &Path, max: u32) -> Option<ColorImage> {
    let img = image::open(path).ok()?;
    let img = if img.width() > max || img.height() > max {
        img.thumbnail(max, max)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

// --------------------------------------------------------------------- app
pub struct GalleryApp {
    host: Host,
    images: Vec<PathBuf>,
    thumbs: HashMap<usize, TextureHandle>,
    requested: HashSet<usize>,
    viewing: Option<usize>,
    full: Option<(usize, TextureHandle)>,
    drag_acc: f32,
    perm_ok: bool,
    scanning: bool,
    last_check: Instant,
    jobs: Sender<Job>,
    done_tx: Sender<Done>,
    done_rx: Receiver<Done>,
}

impl GalleryApp {
    pub fn new(cc: &eframe::CreationContext<'_>, host: Host) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (jobs, job_rx) = mpsc::channel::<Job>();
        let job_rx = Arc::new(Mutex::new(job_rx));
        let (done_tx, done_rx) = mpsc::channel::<Done>();
        for _ in 0..3 {
            let rx = job_rx.clone();
            let tx = done_tx.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || loop {
                let job = { rx.lock().unwrap().recv() };
                match job {
                    Ok(Job::Thumb(i, p)) => {
                        if let Some(img) = load(&p, THUMB_PX) {
                            let _ = tx.send(Done::Thumb(i, img));
                            ctx.request_repaint();
                        }
                    }
                    Ok(Job::Full(i, p)) => {
                        if let Some(img) = load(&p, FULL_PX) {
                            let _ = tx.send(Done::Full(i, img));
                            ctx.request_repaint();
                        }
                    }
                    Err(_) => break,
                }
            });
        }
        let mut app = GalleryApp {
            host,
            images: vec![],
            thumbs: HashMap::new(),
            requested: HashSet::new(),
            viewing: None,
            full: None,
            drag_acc: 0.0,
            perm_ok: false,
            scanning: false,
            last_check: Instant::now(),
            jobs,
            done_tx,
            done_rx,
        };
        app.perm_ok = app.host.has_permission();
        if app.perm_ok {
            app.start_scan(&cc.egui_ctx);
        } else {
            app.host.request_permission();
        }
        app
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let dirs = self.host.media_dirs();
        let tx = self.done_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Done::Scan(scan(&dirs)));
            ctx.request_repaint();
        });
    }

    fn open(&mut self, idx: usize) {
        self.viewing = Some(idx);
        self.full = None;
        self.drag_acc = 0.0;
        let _ = self.jobs.send(Job::Full(idx, self.images[idx].clone()));
    }

    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(d) = self.done_rx.try_recv() {
            match d {
                Done::Scan(list) => {
                    self.images = list;
                    self.thumbs.clear();
                    self.requested.clear();
                    self.viewing = None;
                    self.full = None;
                    self.scanning = false;
                }
                Done::Thumb(i, img) => {
                    let t = ctx.load_texture(format!("t{i}"), img, TextureOptions::LINEAR);
                    self.thumbs.insert(i, t);
                }
                Done::Full(i, img) => {
                    if self.viewing == Some(i) {
                        let t = ctx.load_texture(format!("f{i}"), img, TextureOptions::LINEAR);
                        self.full = Some((i, t));
                    }
                }
            }
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui) {
        let sp = 3.0;
        ui.spacing_mut().item_spacing = vec2(sp, sp);
        let w = ui.available_width();
        let cols = ((w / 130.0).floor() as usize).clamp(3, 8);
        let cell = (w - sp * (cols as f32 - 1.0)) / cols as f32;
        let rows = self.images.len().div_ceil(cols);

        let mut clicked = None;
        let mut need: Vec<usize> = vec![];
        let (thumbs, requested, total) = (&self.thumbs, &self.requested, self.images.len());

        egui::ScrollArea::vertical().auto_shrink([false; 2]).show_rows(
            ui,
            cell + sp,
            rows,
            |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        for c in 0..cols {
                            let idx = row * cols + c;
                            if idx >= total {
                                break;
                            }
                            let (rect, resp) = ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                            if let Some(t) = thumbs.get(&idx) {
                                // center-crop ke persegi
                                let s = t.size_vec2();
                                let m = s.x.min(s.y);
                                let (ux, uy) = ((s.x - m) / 2.0 / s.x, (s.y - m) / 2.0 / s.y);
                                let uv = Rect::from_min_max(pos2(ux, uy), pos2(1.0 - ux, 1.0 - uy));
                                ui.painter().image(t.id(), rect, uv, Color32::WHITE);
                            } else {
                                ui.painter().rect_filled(rect, 0.0, Color32::from_gray(40));
                                if !requested.contains(&idx) {
                                    need.push(idx);
                                }
                            }
                            if resp.clicked() {
                                clicked = Some(idx);
                            }
                        }
                    });
                }
            },
        );

        for idx in need {
            if self.requested.insert(idx) {
                let _ = self.jobs.send(Job::Thumb(idx, self.images[idx].clone()));
            }
        }
        if let Some(i) = clicked {
            self.open(i);
        }
    }

    fn viewer(&mut self, ui: &mut egui::Ui, idx: usize) {
        let n = self.images.len();
        let name = self.images[idx]
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();

        ui.horizontal(|ui| {
            if ui.button("‹ Kembali").clicked() {
                self.viewing = None;
                self.full = None;
            }
            ui.label(format!("{}/{}  {}", idx + 1, n, name));
        });

        let rect = ui.available_rect_before_wrap();
        let resp = ui.interact(rect, ui.id().with("viewer"), Sense::drag());
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);

        let tex = match &self.full {
            Some((i, t)) if *i == idx => Some(t),
            _ => self.thumbs.get(&idx), // placeholder sementara
        };
        if let Some(t) = tex {
            let s = t.size_vec2();
            let k = (rect.width() / s.x).min(rect.height() / s.y);
            let r = Rect::from_center_size(rect.center(), s * k);
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Memuat…",
                egui::FontId::proportional(18.0),
                Color32::GRAY,
            );
        }

        // geser kiri/kanan untuk ganti foto
        if resp.dragged() {
            self.drag_acc += resp.drag_delta().x;
        }
        if resp.drag_stopped() {
            if self.drag_acc < -80.0 && idx + 1 < n {
                self.open(idx + 1);
            } else if self.drag_acc > 80.0 && idx > 0 {
                self.open(idx - 1);
            }
            self.drag_acc = 0.0;
        }
    }
}

impl eframe::App for GalleryApp {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.drain(ctx);

        // tunggu izin diberikan, lalu scan
        if !self.perm_ok && self.last_check.elapsed() > Duration::from_millis(1500) {
            self.last_check = Instant::now();
            if self.host.has_permission() {
                self.perm_ok = true;
                self.start_scan(ctx);
            }
        }
        if !self.perm_ok {
            ctx.request_repaint_after(Duration::from_millis(1500));
        }

        let inset = self.host.top_inset();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(inset);
            if !self.perm_ok {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);
                    ui.heading("Izin akses foto diperlukan");
                    ui.add_space(12.0);
                    if ui.button("Beri izin").clicked() {
                        self.host.request_permission();
                    }
                });
                return;
            }
            if let Some(idx) = self.viewing.filter(|i| *i < self.images.len()) {
                self.viewer(ui, idx);
                return;
            }
            ui.horizontal(|ui| {
                ui.heading("Galeri");
                ui.label(format!("{} foto", self.images.len()));
                if ui.button("⟳").clicked() {
                    self.start_scan(ctx);
                }
            });
            if self.scanning {
                ui.label("Memindai…");
            } else if self.images.is_empty() {
                ui.label("Tidak ada foto ditemukan.");
            }
            self.grid(ui);
        });
    }
}

// ------------------------------------------------------------- entrypoints
#[cfg(not(target_os = "android"))]
pub fn run_desktop() {
    let _ = eframe::run_native(
        "Rust Gallery",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(GalleryApp::new(cc, Host::desktop())))),
    );
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    let host = Host::new(app.clone());
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |b| {
            b.with_android_app(app);
        })),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Rust Gallery",
        options,
        Box::new(move |cc| Ok(Box::new(GalleryApp::new(cc, host)))),
    );
}
