// Su Windows niente finestra di console dietro l'app (solo nella build release).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! luci3d — programmazione offline di luci e fumo per centralina DMX 192 via file MIDI.

mod app;
mod audio;
mod beat;
mod capture;
mod export;
mod history;
mod library;
mod midi_import;
mod model;
mod output;
mod perf;
mod scan;
mod ui;
mod update;
mod view3d;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .init();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        // Vsync spento: con la sincronizzazione le finestre trascinate restano indietro rispetto al mouse.
        // I fotogrammi in riproduzione sono limitati dall'app (vedi FRAME in app.rs).
        vsync: false,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            present_mode: wgpu::PresentMode::AutoNoVsync,
            desired_maximum_frame_latency: Some(1),
            ..Default::default()
        },
        viewport: egui::ViewportBuilder::default()
            .with_title("Luci3D")
            .with_inner_size([1400.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../packaging/icona/icon-256.png"))
                    .expect("icona non valida"),
            ),
        ..Default::default()
    };
    let start = std::env::args().nth(1).map(std::path::PathBuf::from);
    eframe::run_native("Luci3D", options, Box::new(move |cc| Ok(Box::new(app::LuciApp::new(cc, start)))))
}
