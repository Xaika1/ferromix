#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

#[macro_use]
mod i18n;

mod api;
mod app;
mod audio;
mod compositor;
mod crashlog;
mod dialogs;
mod gpu;
mod input;
mod media;
mod mixer;
mod output;
mod preset;
mod present;
mod studio;
mod title;
mod update;


use eframe::egui;

#[cfg(windows)]
fn use_bundled_gstreamer() {
    let Some(bin) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) else { return };
    let Some(root) = bin.parent() else { return };
    let plugins = root.join("lib").join("gstreamer-1.0");
    if !plugins.is_dir() {
        return;
    }
    let scanner = root.join("libexec").join("gstreamer-1.0").join("gst-plugin-scanner.exe");
    let gio = root.join("lib").join("gio").join("modules");
    let registry = std::env::var("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("FerroMix").join("gst-registry.bin"))
        .ok();
    unsafe {
        std::env::set_var("GST_PLUGIN_SYSTEM_PATH_1_0", &plugins);
        std::env::set_var("GST_PLUGIN_PATH_1_0", &plugins);
        if scanner.exists() {
            std::env::set_var("GST_PLUGIN_SCANNER_1_0", &scanner);
        }
        if gio.is_dir() {
            std::env::set_var("GIO_EXTRA_MODULES", &gio);
        }
        if let Some(r) = registry {
            if let Some(parent) = r.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::env::set_var("GST_REGISTRY_1_0", r);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--gpu-info") {
        std::process::exit(gpu::run_info(args.get(i + 1).map(String::as_str)));
    }
    i18n::set(preset::load_settings().language);
    crashlog::init_gui();
    #[cfg(windows)]
    use_bundled_gstreamer();
    if let Err(e) = gstreamer::init() {
        let m = trf!("Не удалось инициализировать GStreamer: {e}", "Could not initialise GStreamer: {e}");
        eprintln!("{m}");
        crashlog::write(&m);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(app::window_title())
            .with_app_id("ferromix")
            .with_inner_size([1600.0, 920.0])
            .with_min_inner_size([1100.0, 650.0]),
        wgpu_options: gpu::configuration(),
        ..Default::default()
    };
    let r = eframe::run_native("FerroMix", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))));
    if let Err(e) = &r {
        crashlog::write(&trf!("Не удалось открыть окно программы: {e}", "Could not open the program window: {e}"));
    }
    crashlog::finish();
    r
}
