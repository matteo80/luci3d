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
    #[cfg(windows)]
    if let Err(error) = init_file_logging() {
        rfd::MessageDialog::new()
            .set_title("Luci3D: registro diagnostico non disponibile")
            .set_description(&format!(
                "Non è stato possibile creare il file di log in %APPDATA%\\Luci3D\\logs.\n\
                 Dettagli: {error}"
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }

    #[cfg(not(windows))]
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .init();
    #[cfg(windows)]
    std::panic::set_hook(Box::new(|panic| {
        tracing::error!("Panic: {panic}");
    }));
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Avvio Luci3D");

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
    let result = eframe::run_native(
        "Luci3D",
        options,
        Box::new(move |cc| Ok(Box::new(app::LuciApp::new(cc, start)))),
    );
    if let Err(error) = &result {
        tracing::error!("Errore durante l'avvio dell'interfaccia: {error}");
    }
    result
}

#[cfg(windows)]
fn init_file_logging() -> Result<(), String> {
    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| "La variabile APPDATA non è definita.".to_string())?;
    let directory = std::path::PathBuf::from(appdata)
        .join("Luci3D")
        .join("logs");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Creazione della cartella non riuscita: {error}"))?;

    let appender = tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("luci3d")
        .filename_suffix("log")
        .max_log_files(5)
        .build(&directory)
        .map_err(|error| format!("Creazione del file non riuscita: {error}"))?;

    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .with_writer(appender)
        .try_init()
        .map_err(|error| format!("Inizializzazione del registro non riuscita: {error}"))?;

    Ok(())
}
