//! Applicazione: pannelli, trasporto, file e scorciatoie.

use crate::audio::{self, AudioClip, Player};
use crate::export::{midi, sheet};
use crate::model::console::Trigger;
use crate::model::fixture::{self, Fixture};
use crate::model::{Cue, Destination, Project, Section, PROJECT_EXT};
use crate::ui::stage::{self, StageState};
use crate::ui::theme::{self, icon};
use crate::ui::timeline::{self, TimelineAction, TimelineState};
use crate::view3d::View3D;
use egui::{Color32, Key, RichText};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

/// Intervallo minimo tra i fotogrammi quando l'app ridisegna di continuo (riproduzione, fumo):
/// senza vsync, circa 60 al secondo invece di quanti ne regge la scheda video
/// (di più non si vede e il portatile scalda).
const FRAME: std::time::Duration = std::time::Duration::from_millis(16);

/// Esito dei lavori sulla libreria in background
enum LibJob {
    Checked(Result<crate::library::CheckResult, String>),
    Updated(Result<String, String>),
}

/// File MIDI letto, in attesa delle scelte nella finestra di importazione
struct MidiImport {
    name: String,
    file: crate::midi_import::MidiFile,
    channel: u8,
    base: u8,
    use_tempo: bool,
    replace: bool,
    markers: bool,
}

pub struct LuciApp {
    project: Project,
    /// Annulla / Ripeti
    history: crate::history::History,
    pending_midi: Option<MidiImport>,
    path: Option<PathBuf>,
    dirty: bool,
    clip: Option<AudioClip>,
    player: Option<Player>,
    loading: Option<mpsc::Receiver<Result<AudioClip, String>>>,
    tl: TimelineState,
    stage: StageState,
    /// Richiamo che si inserisce cliccando sulla timeline
    current: Trigger,
    edit_bank: u8,
    edit_scene: u8,
    edit_scanner: u8,
    preview_edit: bool,
    clipboard: Option<Vec<u8>>,
    status: String,
    /// Riproduzione senza audio: istante di partenza e secondi iniziali
    clock: Option<(Instant, f64)>,
    pos_sec: f64,
    /// Posizione da cui è partito il play (lo Stop ci torna)
    play_start_s: f64,
    /// Tasto di trasporto tenuto premuto: (id, inizio, ripetizioni fatte)
    hold: Option<(egui::Id, Instant, u32)>,
    taps: Vec<Instant>,
    new_preset: usize,
    new_section: String,
    volume: f32,
    last_title: String,
    render_state: Option<eframe::egui_wgpu::RenderState>,
    view3d: View3D,
    /// Esito dell'ultimo rilevamento automatico dei BPM
    beat_info: Option<String>,
    beat_rx: Option<mpsc::Receiver<Option<crate::beat::BeatResult>>>,
    /// Modello QLC+ letto, in attesa della scelta della modalità
    pending_qxf: Option<(crate::model::qlc::QxfDef, usize)>,
    lib: Option<Vec<crate::model::qlc::LibEntry>>,
    lib_rx: Option<mpsc::Receiver<Vec<crate::model::qlc::LibEntry>>>,
    lib_open: bool,
    lib_query: String,
    lib_focus: bool,
    lib_job: Option<mpsc::Receiver<LibJob>>,
    lib_progress: std::sync::Arc<std::sync::Mutex<String>>,
    lib_check: Option<crate::library::CheckResult>,
    lib_msg: String,
    capture: Option<crate::capture::Capture>,
    capture_port: String,
    /// Il palco mostra quello che arriva dalla centralina
    live_preview: bool,
    capture_advance: bool,
    /// Uscita MIDI dal vivo verso la centralina (per la scansione automatica)
    midi_out: Option<crate::scan::MidiOut>,
    midi_port: String,
    scan: Option<crate::scan::Scan>,
    /// Durante il Play i richiami partono anche verso la centralina (uscita MIDI)
    midi_play: bool,
    /// Battito della testina all'ultimo fotogramma in riproduzione
    midi_last: Option<f64>,
    /// Nota da spegnere: (quando è partita, canale, nota)
    midi_off: Option<(Instant, u8, u8)>,
    scan_banks: (u8, u8),
    scan_detect: bool,
    /// Scene com'erano prima dell'ultima scansione (per ripristinarle)
    scan_backup: Option<Vec<crate::model::Scene>>,
    /// Verifica e aggiornamento del programma
    update: crate::update::UpdateState,
    /// Uscita DMX dal vivo (Art-Net o Luci3D Player via USB)
    live_out: Option<crate::output::Live>,
    live_last: Instant,
    /// Inizio dell'ultimo fotogramma, per il tetto ai fotogrammi al secondo
    frame_start: Instant,
    /// Attesa del tetto nel fotogramma precedente (da togliere dal suo tempo di calcolo)
    slept_ms: f32,
    /// Finestra Vista > Prestazioni
    perf_open: bool,
    /// Prova delle prestazioni in corso, con il palco dimostrativo che usa
    bench: Option<crate::perf::Bench>,
    bench_scene: Option<(Project, Vec<u8>)>,
    /// Durante la misura dell'interfaccia c'è il progetto dimostrativo: qui quello dell'utente
    /// (con le selezioni di palco e timeline), rimesso a posto subito dopo
    bench_saved: Option<(Project, Option<usize>, Option<usize>)>,
    meter: crate::perf::Meter,
    /// Solo sviluppo (LUCI3D_PROFILO=file.txt): una riga al secondo con fotogrammi e tempi
    profile: Option<std::fs::File>,
    dev_open: bool,
    /// Finestra "Centralina": cattura con Arduino e scansione automatica
    console_open: bool,
    dev_port: String,
    artnet_ip: String,
    artnet_universe: u16,
    test_note: u8,
    /// Caricamento delle scene sul Player in corso: avanzamento e, alla fine, il collegamento
    upload: Option<(mpsc::Receiver<(crate::output::PlayerLink, Result<(), String>)>, std::sync::Arc<std::sync::Mutex<f32>>)>,
    /// Solo sviluppo (LUCI3D_SCREENSHOT=file.png): salva una schermata dopo qualche fotogramma e chiude
    shot: Option<(PathBuf, u32)>,
}

impl LuciApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start: Option<PathBuf>) -> Self {
        tracing::info!("Creazione dell'interfaccia");
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let render_state = cc.wgpu_render_state.clone();
        tracing::info!(wgpu_disponibile = render_state.is_some(), "Inizializzazione della vista 3D");
        let view3d = View3D::new(render_state.as_ref(), Project::default().stage);
        tracing::info!(vista_3d_disponibile = view3d.available(), "Vista 3D inizializzata");
        let mut app = Self {
            project: Project::default(),
            history: crate::history::History::new(&Project::default()),
            pending_midi: None,
            path: None,
            dirty: false,
            clip: None,
            player: None,
            loading: None,
            tl: TimelineState::default(),
            stage: StageState::default(),
            current: Trigger::Scene { bank: 1, scene: 1 },
            edit_bank: 1,
            edit_scene: 1,
            edit_scanner: 1,
            preview_edit: false,
            clipboard: None,
            status: "Pronto. Carica un audio e imposta i BPM.".into(),
            clock: None,
            pos_sec: 0.0,
            play_start_s: 0.0,
            hold: None,
            taps: Vec::new(),
            new_preset: 1,
            new_section: "Strofa".into(),
            volume: 0.8,
            last_title: String::new(),
            render_state,
            view3d,
            beat_info: None,
            beat_rx: None,
            pending_qxf: None,
            lib: None,
            lib_rx: None,
            lib_open: false,
            lib_query: String::new(),
            lib_focus: false,
            lib_job: None,
            lib_progress: Default::default(),
            lib_check: None,
            lib_msg: String::new(),
            capture: None,
            capture_port: String::new(),
            live_preview: true,
            capture_advance: true,
            midi_out: None,
            midi_port: String::new(),
            scan: None,
            midi_play: true,
            midi_last: None,
            midi_off: None,
            scan_banks: (1, 1),
            scan_detect: true,
            scan_backup: None,
            update: Default::default(),
            live_out: None,
            live_last: Instant::now(),
            frame_start: Instant::now(),
            slept_ms: 0.0,
            perf_open: false,
            bench: None,
            bench_scene: None,
            bench_saved: None,
            meter: Default::default(),
            profile: std::env::var_os("LUCI3D_PROFILO").and_then(|p| std::fs::File::create(p).ok()),
            dev_open: false,
            console_open: false,
            dev_port: String::new(),
            artnet_ip: "255.255.255.255".into(),
            artnet_universe: 0,
            test_note: 0,
            upload: None,
            shot: std::env::var_os("LUCI3D_SCREENSHOT").map(|p| (PathBuf::from(p), 0)),
        };
        // Tema: quello salvato, oppure LUCI3D_TEMA (per le anteprime)
        let tema = std::env::var("LUCI3D_TEMA").unwrap_or_else(|_| app.update.settings.theme.clone());
        theme::set(theme::Theme::from_name(&tema).unwrap_or(theme::Theme::Studio));
        theme::apply(&cc.egui_ctx);
        crate::update::cleanup_previous();
        if app.update.settings.check_at_start && app.shot.is_none() {
            app.update.check(false);
        }
        if !app.view3d.available() {
            app.stage.view = stage::ViewKind::Front;
        }
        // Primo avvio: prova delle prestazioni per scegliere la qualità (come nei giochi)
        if app.update.settings.bench.is_none() && app.view3d.available() && app.shot.is_none() && std::env::var_os("LUCI3D_NO_PROVA").is_none() {
            app.bench = Some(crate::perf::Bench::new(30));
        }
        if let Some(p) = start {
            app.open_project(&p);
        }
        // Solo per le schermate di sviluppo: collega la prima uscita MIDI
        if std::env::var_os("LUCI3D_USCITA_MIDI").is_some() {
            app.midi_out = crate::scan::midi_ports().first().and_then(|p| crate::scan::MidiOut::open(p).ok());
        }
        // Solo per le schermate di sviluppo: apre la finestra di importazione MIDI
        if let Some(m) = std::env::var_os("LUCI3D_MIDI") {
            app.open_midi(Path::new(&m));
        }
        // Solo per le schermate di sviluppo: apre la finestra Centralina
        app.console_open = std::env::var_os("LUCI3D_CENTRALINA").is_some();
        // Solo per le schermate di sviluppo: apre la finestra Prestazioni
        app.perf_open = std::env::var_os("LUCI3D_PRESTAZIONI").is_some();
        if let Some(sec) = std::env::var("LUCI3D_POS").ok().and_then(|s| s.parse::<f64>().ok()) {
            app.seek(sec);
        }
        tracing::info!("Interfaccia pronta");
        app
    }

    /// Schermata automatica per le anteprime (vedi `shot`)
    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some((path, n)) = &mut self.shot else { return };
        *n += 1;
        ctx.request_repaint();
        if *n == 150 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let img = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = img {
            if let Err(e) = save_png(path, &img) {
                eprintln!("Schermata non salvata: {e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ---------- trasporto ----------

    fn position(&self) -> f64 {
        if let Some(p) = &self.player {
            return p.position();
        }
        match self.clock {
            Some((t0, base)) => base + t0.elapsed().as_secs_f64(),
            None => self.pos_sec,
        }
    }

    fn playing(&self) -> bool {
        match &self.player {
            Some(p) => p.is_playing(),
            None => self.clock.is_some(),
        }
    }

    fn toggle_play(&mut self) {
        if self.playing() {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Avvia dalla posizione della testina e la ricorda per lo Stop
    fn play(&mut self) {
        if self.playing() {
            return;
        }
        self.play_start_s = self.position();
        self.tl.follow = true;
        if let Some(p) = &self.player {
            p.set_playing(true);
        } else {
            self.clock = Some((Instant::now(), self.pos_sec));
        }
    }

    /// Ferma dove si trova
    fn pause(&mut self) {
        if let Some(p) = &self.player {
            p.set_playing(false);
            self.pos_sec = p.position();
        } else if self.clock.is_some() {
            self.pos_sec = self.position();
            self.clock = None;
        }
    }

    /// Come nelle DAW: ferma e torna al punto di partenza; da fermo torna all'inizio
    fn stop(&mut self) {
        if self.playing() {
            self.pause();
            self.seek(self.play_start_s);
        } else {
            self.seek(0.0);
        }
    }

    /// Salta all'inizio della battuta precedente (o successiva). Se la testina è appena
    /// dopo l'inizio di una battuta, indietro va a quella prima, come nelle DAW.
    fn step_bar(&mut self, forward: bool) {
        let bpb = self.project.tempo.beats_per_bar.max(1) as f64;
        let bar = self.playhead_beat() / bpb;
        let grace = if self.playing() { 0.25 } else { 0.02 };
        let target = if forward {
            bar.floor() + 1.0
        } else if bar - bar.floor() < grace {
            bar.floor() - 1.0
        } else {
            bar.floor()
        };
        let sec = self.project.tempo.beat_to_sec(target * bpb).max(0.0);
        self.seek(sec);
        self.tl.follow = true;
    }

    fn seek(&mut self, sec: f64) {
        let sec = sec.max(0.0);
        self.pos_sec = sec;
        if let Some(p) = &self.player {
            p.seek(sec);
        }
        if self.clock.is_some() {
            self.clock = Some((Instant::now(), sec));
        }
    }

    fn playhead_beat(&self) -> f64 {
        self.project.tempo.sec_to_beat(self.position())
    }

    fn insert_at_playhead(&mut self, t: Trigger) {
        let beat = self.tl.snap(self.playhead_beat(), self.project.tempo.beats_per_bar);
        // Sostituisce un cue già presente sullo stesso punto
        self.project.cues.retain(|c| (c.beat - beat).abs() > 1e-6);
        self.project.cues.push(Cue::new(beat, t));
        self.project.sort_cues();
        self.tl.selected = self.project.cues.iter().position(|c| c.beat == beat);
        self.dirty = true;
    }

    fn tap(&mut self) {
        let now = Instant::now();
        self.taps.retain(|t| now.duration_since(*t).as_secs_f64() < 3.0);
        self.taps.push(now);
        if self.taps.len() >= 3 {
            let span = now.duration_since(self.taps[0]).as_secs_f64();
            let bpm = 60.0 * (self.taps.len() - 1) as f64 / span;
            self.project.tempo.bpm = (bpm * 10.0).round() / 10.0;
            self.dirty = true;
            self.status = format!("Tap tempo: {:.1} BPM", self.project.tempo.bpm);
        }
    }

    // ---------- file ----------

    /// Finestra file che parte dalla cartella del progetto (o dell'audio)
    fn dialog(&self) -> rfd::FileDialog {
        let dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .or_else(|| self.project.audio_path(None).and_then(|a| a.parent().map(Path::to_path_buf)))
            .filter(|d| d.is_dir());
        match dir {
            Some(d) => rfd::FileDialog::new().set_directory(d),
            None => rfd::FileDialog::new(),
        }
    }

    fn load_audio(&mut self, path: &Path) {
        if let Some(p) = &self.player {
            p.set_playing(false);
        }
        self.player = None;
        self.clip = None;
        let (tx, rx) = mpsc::channel();
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(audio::decode(&path));
        });
        self.loading = Some(rx);
        self.status = "Caricamento audio…".into();
    }

    fn poll_loading(&mut self) {
        let Some(rx) = &self.loading else { return };
        let Ok(res) = rx.try_recv() else { return };
        self.loading = None;
        match res {
            Ok(clip) => {
                match Player::new(&clip) {
                    Ok(p) => {
                        p.set_volume(self.volume);
                        p.seek(self.pos_sec);
                        self.player = Some(p);
                        self.clock = None;
                        self.status = format!("Audio caricato: {:.1} s, {} Hz", clip.duration(), clip.rate);
                    }
                    Err(e) => self.status = format!("Audio caricato ma non riproducibile: {e}"),
                }
                self.clip = Some(clip);
                // Progetto nuovo (tempo mai impostato e nessun cue): rileva subito i BPM
                if self.project.cues.is_empty() && self.project.tempo == crate::model::tempo::TempoMap::default() {
                    self.detect_beats();
                }
            }
            Err(e) => self.status = format!("Errore audio: {e}"),
        }
    }

    /// Avvia il rilevamento automatico di BPM e battuta 1 (in un thread a parte)
    fn detect_beats(&mut self) {
        let Some(clip) = &self.clip else {
            self.status = "Carica prima un audio".into();
            return;
        };
        let copy = AudioClip { samples: clip.samples.clone(), rate: clip.rate, channels: clip.channels, peaks: Vec::new() };
        let bpb = self.project.tempo.beats_per_bar;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::beat::detect(&copy, bpb));
        });
        self.beat_rx = Some(rx);
        self.status = "Analisi del tempo in corso…".into();
    }

    fn poll_beats(&mut self) {
        let Some(rx) = &self.beat_rx else { return };
        let Ok(res) = rx.try_recv() else { return };
        self.beat_rx = None;
        match res {
            Some(r) => {
                self.project.tempo.bpm = r.bpm;
                self.project.tempo.offset_s = r.offset_s;
                self.project.tempo.changes.clear();
                self.dirty = true;
                let quality = if r.confidence > 0.6 { "alta" } else if r.confidence > 0.35 { "media" } else { "bassa: controlla a orecchio" };
                let msg = format!(
                    "BPM rilevati: {:.2}, battuta 1 a {:.3} s (affidabilità {quality}). Se è il doppio o la metà usa ×2 / ÷2; se la battuta 1 è spostata, metti in pausa sul primo battere e premi «Qui».",
                    r.bpm, r.offset_s
                );
                self.beat_info = Some(format!("auto: {:.2} BPM", r.bpm));
                self.status = msg;
            }
            None => self.status = "Tempo non rilevato (audio troppo corto o senza attacchi): imposta i BPM a mano".into(),
        }
    }

    fn choose_audio(&mut self) {
        if let Some(p) = self.dialog()
            .add_filter("Audio", &["wav", "mp3", "flac", "aif", "aiff", "m4a", "aac"])
            .pick_file()
        {
            self.project.audio = Some(p.to_string_lossy().into_owned());
            if self.project.title == "Nuovo brano" {
                if let Some(stem) = p.file_stem() {
                    self.project.title = stem.to_string_lossy().into_owned();
                }
            }
            self.dirty = true;
            self.load_audio(&p);
        }
    }

    /// Annulla (o Ripeti) l'ultima modifica al progetto
    fn undo_redo(&mut self, redo: bool) {
        let audio = self.project.audio.clone();
        let ok = if redo { self.history.redo(&mut self.project) } else { self.history.undo(&mut self.project) };
        if !ok {
            return;
        }
        self.dirty = true;
        if self.tl.selected.is_some_and(|i| i >= self.project.cues.len()) {
            self.tl.selected = None;
        }
        if self.stage.selected.is_some_and(|i| i >= self.project.fixtures.len()) {
            self.stage.selected = None;
        }
        if self.project.audio != audio {
            match self.project.audio_path(self.path.as_deref()) {
                Some(a) if a.exists() => self.load_audio(&a),
                _ => {
                    self.clip = None;
                    self.player = None;
                }
            }
        }
        self.status = if redo { "Ripetuto".into() } else { "Annullato".into() };
    }

    /// Sceglie un file MIDI e apre la finestra di importazione
    fn import_midi(&mut self) {
        let Some(path) = self.dialog().add_filter("File MIDI", &["mid", "midi"]).pick_file() else { return };
        self.open_midi(&path);
    }

    fn open_midi(&mut self, path: &Path) {
        let read = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| crate::midi_import::read(&b));
        let file = match read {
            Ok(f) => f,
            Err(e) => {
                self.status = format!("Impossibile importare {}: {e}", path.display());
                return;
            }
        };
        let chans = file.channels();
        if chans.is_empty() {
            self.status = "Il file MIDI non contiene note.".into();
            return;
        }
        let m = &self.project.console.midi;
        // Il canale della centralina se c'è, altrimenti quello con più note
        let channel = if chans.iter().any(|c| c.0 == m.channel) { m.channel } else { chans.iter().max_by_key(|c| c.1).unwrap().0 };
        self.pending_midi = Some(MidiImport {
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            channel,
            base: m.scene_note_base,
            use_tempo: self.project.cues.is_empty(),
            replace: true,
            markers: self.project.sections.is_empty() && !file.markers.is_empty(),
            file,
        });
    }

    fn midi_window(&mut self, ctx: &egui::Context) {
        let Some(imp) = &mut self.pending_midi else { return };
        let mut console = self.project.console.clone();
        console.midi.scene_note_base = imp.base;
        let tempo = if imp.use_tempo { imp.file.tempo_map(self.project.tempo.beats_per_bar) } else { self.project.tempo.clone() };
        let conv = {
            let f = &imp.file;
            let use_tempo = imp.use_tempo;
            f.convert(imp.channel, &console, |tick| if use_tempo { f.beat_of(tick) } else { tempo.sec_to_beat(f.tick_to_sec(tick)) })
        };
        let n_cues = self.project.cues.len();
        let mut action = None;
        egui::Window::new("Importa MIDI").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            let f = &imp.file;
            ui.label(RichText::new(&imp.name).strong());
            let chans = f.channels();
            ui.horizontal(|ui| {
                ui.label("Canale delle luci");
                let label = |c: (u8, usize)| format!("Canale {} ({} note)", c.0, c.1);
                let cur = chans.iter().find(|c| c.0 == imp.channel).copied().map(label).unwrap_or_default();
                egui::ComboBox::from_id_salt("midi_ch").selected_text(cur).show_ui(ui, |ui| {
                    for c in &chans {
                        ui.selectable_value(&mut imp.channel, c.0, label(*c));
                    }
                });
            })
            .response
            .on_hover_text("Le note degli altri canali (batteria, basso…) non vengono importate");
            ui.horizontal(|ui| {
                ui.label("Nota di B1·S1");
                ui.radio_value(&mut imp.base, 0, "0");
                ui.radio_value(&mut imp.base, 36, "36");
                ui.add(egui::DragValue::new(&mut imp.base).range(0..=127));
            })
            .response
            .on_hover_text("La base della mappa MIDI della centralina (la trova la scansione automatica). Si salva nel profilo.");
            let bpm = f.tempos[0].1;
            let n = f.tempos.len() - 1;
            let what = if n > 0 { format!("{bpm:.1} BPM e {n} cambi") } else { format!("{bpm:.1} BPM") };
            ui.checkbox(&mut imp.use_tempo, format!("Usa il tempo del file ({what})"))
                .on_hover_text("Senza spunta i richiami vanno allo stesso istante in secondi, sul tempo attuale del progetto");
            if n_cues > 0 {
                ui.checkbox(&mut imp.replace, format!("Sostituisci i {n_cues} richiami già presenti"));
            }
            if !f.markers.is_empty() {
                ui.checkbox(&mut imp.markers, format!("Importa i {} marker come sezioni", f.markers.len()));
            }
            ui.separator();
            ui.label(format!("Richiami: {}", crate::midi_import::summary(&conv.cues)));
            if !conv.unknown.is_empty() {
                let list: Vec<String> = conv.unknown.iter().take(8).map(|u| format!("{} ({}×)", u.0, u.1)).collect();
                let more = if conv.unknown.len() > 8 { ", …" } else { "" };
                ui.colored_label(theme::pal().warn, format!("Note fuori mappa, non importate: {}{more}", list.join(", ")));
                for alt in [0u8, 36] {
                    if alt != imp.base && f.unknown_with_base(imp.channel, &console, alt) == 0 {
                        ui.weak(format!("Con la nota di B1·S1 = {alt} verrebbero riconosciute tutte."));
                    }
                }
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!conv.cues.is_empty(), egui::Button::new("Importa")).clicked() {
                    action = Some(true);
                }
                if ui.button("Annulla").clicked() {
                    action = Some(false);
                }
            });
        });
        let Some(ok) = action else { return };
        let imp = self.pending_midi.take().unwrap();
        if !ok {
            return;
        }
        let p = &mut self.project;
        if imp.use_tempo {
            // I richiami e le sezioni che restano tengono il loro istante in secondi
            let old = std::mem::replace(&mut p.tempo, tempo);
            for c in &mut p.cues {
                c.beat = p.tempo.sec_to_beat(old.beat_to_sec(c.beat));
            }
            for s in &mut p.sections {
                s.beat = p.tempo.sec_to_beat(old.beat_to_sec(s.beat));
            }
        }
        if imp.replace {
            p.cues.clear();
        }
        let n = conv.cues.len();
        p.cues.extend(conv.cues);
        if imp.markers {
            for (tick, name) in &imp.file.markers {
                let beat = if imp.use_tempo { imp.file.beat_of(*tick) } else { p.tempo.sec_to_beat(imp.file.tick_to_sec(*tick)) };
                p.sections.push(Section { beat, name: name.clone() });
            }
        }
        p.console.midi.channel = imp.channel;
        p.console.midi.scene_note_base = imp.base;
        if p.title == Project::default().title {
            let stem = imp.name.rsplit_once('.').map(|s| s.0).unwrap_or(&imp.name);
            p.title = stem.trim_end_matches(" luci").to_string();
        }
        p.sort_cues();
        self.tl.selected = None;
        self.tl.fit = true;
        self.dirty = true;
        self.status = format!("Importati {n} richiami da {} (Ctrl+Z per annullare)", imp.name);
    }

    fn open_project(&mut self, path: &Path) {
        match Project::load(path) {
            Ok(p) => {
                self.project = p;
                self.history.reset(&self.project);
                self.path = Some(path.to_path_buf());
                self.dirty = false;
                self.tl = TimelineState::default();
                self.stage = StageState::default();
                self.clip = None;
                self.player = None;
                self.clock = None;
                self.pos_sec = 0.0;
                match self.project.audio_path(Some(path)) {
                    Some(a) if a.exists() => self.load_audio(&a),
                    Some(a) => self.status = format!("Progetto aperto, ma l'audio non si trova: {}", a.display()),
                    None => self.status = "Progetto aperto".into(),
                }
            }
            Err(e) => self.status = format!("Impossibile aprire: {e}"),
        }
    }

    fn save(&mut self, save_as: bool) {
        let path = match (&self.path, save_as) {
            (Some(p), false) => p.clone(),
            _ => match self.dialog()
                .add_filter("Progetto Luci3D", &[PROJECT_EXT])
                .set_file_name(format!("{}.{PROJECT_EXT}", self.project.title))
                .save_file()
            {
                Some(p) => p,
                None => return,
            },
        };
        // Audio con percorso relativo se sta vicino al progetto
        if let (Some(a), Some(dir)) = (self.project.audio_path(self.path.as_deref()), path.parent()) {
            if let Ok(rel) = a.strip_prefix(dir) {
                self.project.audio = Some(rel.to_string_lossy().replace('\\', "/"));
            } else {
                self.project.audio = Some(a.to_string_lossy().into_owned());
            }
        }
        match self.project.save(&path) {
            Ok(()) => {
                self.path = Some(path.clone());
                self.dirty = false;
                self.status = format!("Salvato: {}", path.display());
            }
            Err(e) => self.status = format!("Errore di salvataggio: {e}"),
        }
    }

    fn export_midi(&mut self, ty: midi::SmfType) {
        let Some(path) = self.dialog()
            .add_filter("File MIDI", &["mid"])
            .set_file_name(format!("{} luci.mid", self.project.title))
            .save_file()
        else {
            return;
        };
        let (bytes, rep) = midi::build(&self.project, ty);
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                self.status = format!("MIDI esportato: {} note", rep.notes);
                if let Some(w) = self.console_warning() {
                    self.status += &format!(" · {w}");
                }
                if !rep.skipped.is_empty() {
                    self.status += &format!(
                        " · {} cue NON esportati (fuori dalla mappa MIDI): {}",
                        rep.skipped.len(),
                        rep.skipped.join(", ")
                    );
                }
            }
            Err(e) => self.status = format!("Errore di scrittura: {e}"),
        }
    }

    /// Cosa la centralina 192W non farà, se il progetto è anche per lei
    fn console_warning(&self) -> Option<String> {
        if !self.project.destination.console() {
            return None;
        }
        let mut w = Vec::new();
        let fades = self.project.cues.iter().filter(|c| c.fade_s > 0.0).count();
        if fades > 0 {
            w.push(format!("{fades} dissolvenze che la 192W ignora"));
        }
        if self.project.console.total_channels() > 192 {
            w.push("canali oltre il 192 che la 192W non ha".to_string());
        }
        (!w.is_empty()).then(|| format!("Attenzione: {}", w.join(", ")))
    }

    fn export_show(&mut self) {
        let Some(path) = self.dialog().add_filter("Scene Luci3D Player", &["bin"]).set_file_name("show.bin").save_file() else {
            return;
        };
        let (bytes, rep) = crate::export::player::show_bin(&self.project);
        self.status = match std::fs::write(&path, &bytes) {
            Ok(()) => format!(
                "show.bin salvato: {} scene, {} chase, {} note MIDI{}",
                rep.scenes,
                rep.chases,
                rep.notes,
                if rep.empty.is_empty() { String::new() } else { format!(" · scene vuote (sul Player = buio): {}", rep.empty.join(", ")) }
            ),
            Err(e) => format!("Errore di scrittura: {e}"),
        };
    }

    /// Finestra: uscita dal vivo (Art-Net / Player USB), caricamento delle scene, prova note
    fn device_window(&mut self, ctx: &egui::Context) {
        // Caricamento in corso: alla fine il collegamento torna come uscita dal vivo
        if let Some((rx, _)) = &self.upload {
            match rx.try_recv() {
                Ok((link, res)) => {
                    self.status = match res {
                        Ok(()) => "Scene caricate sul Player: dal vivo userà queste.".into(),
                        Err(e) => format!("Caricamento non riuscito: {e}"),
                    };
                    self.live_out = Some(crate::output::Live::Player(link));
                    self.upload = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = "Caricamento interrotto".into();
                    self.upload = None;
                }
            }
        }
        if !self.dev_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Luci dal vivo e Luci3D Player").open(&mut open).resizable(false).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new("Destinatario dal vivo").strong());
            ui.horizontal(|ui| {
                for d in [Destination::Console, Destination::Player, Destination::Both] {
                    if ui.radio_value(&mut self.project.destination, d, d.label()).changed() {
                        self.dirty = true;
                    }
                }
            });
            ui.weak(
                "Il file MIDI per il B.Beat è lo stesso: con il Player contiene in più BPM e dissolvenze (CC 20–22). \
                 Le scene del Player si caricano da qui, non si programmano a mano.",
            );
            let is_player_profile = self.project.console.is_player();
            ui.horizontal(|ui| {
                ui.label(format!("Profilo: {} ({} canali)", self.project.console.name, self.project.console.total_channels()));
                if !is_player_profile && ui.button("Usa 512 canali (Player)").on_hover_text("32 tasti Scanner da 16 canali; banchi, scene e mappa MIDI restano uguali").clicked() {
                    let midi = self.project.console.midi.clone();
                    self.project.console = crate::model::console::ConsoleProfile { midi, ..crate::model::console::ConsoleProfile::player() };
                    self.dirty = true;
                }
            });
            ui.separator();

            ui.label(RichText::new("Uscita dal vivo").strong());
            ui.weak("Le luci vere seguono l'anteprima mentre programmi (play, scene, cattura).");
            match self.live_out.as_ref().map(|l| l.label()) {
                Some(label) => {
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::from_rgb(110, 220, 130), format!("Collegato: {label}"));
                        if ui.button("Scollega").clicked() {
                            self.live_out = None;
                        }
                    });
                }
                None if self.upload.is_some() => {
                    ui.label("Caricamento in corso…");
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.label("Art-Net verso");
                        ui.add(egui::TextEdit::singleline(&mut self.artnet_ip).desired_width(120.0));
                        ui.label("universo");
                        ui.add(egui::DragValue::new(&mut self.artnet_universe).range(0..=32767));
                        if ui.button("Collega").clicked() {
                            match crate::output::ArtNet::new(&self.artnet_ip, self.artnet_universe) {
                                Ok(a) => self.live_out = Some(crate::output::Live::ArtNet(a)),
                                Err(e) => self.status = e,
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Player USB");
                        let ports = crate::capture::ports();
                        egui::ComboBox::from_id_salt("player_port")
                            .selected_text(if self.dev_port.is_empty() { "scegli la porta" } else { self.dev_port.as_str() })
                            .show_ui(ui, |ui| {
                                for p in ports {
                                    ui.selectable_value(&mut self.dev_port, p.clone(), p);
                                }
                            });
                        if ui.add_enabled(!self.dev_port.is_empty(), egui::Button::new("Collega")).clicked() {
                            match crate::output::PlayerLink::open(&self.dev_port) {
                                Ok(l) => self.live_out = Some(crate::output::Live::Player(l)),
                                Err(e) => self.status = e,
                            }
                        }
                    });
                }
            }
            if let Some((_, prog)) = &self.upload {
                let f = *prog.lock().unwrap();
                ui.add(egui::ProgressBar::new(f).text(format!("Caricamento scene {:.0}%", f * 100.0)));
            }
            ui.separator();

            ui.label(RichText::new("Luci3D Player").strong());
            let player_ok = matches!(self.live_out, Some(crate::output::Live::Player(_)));
            ui.horizontal(|ui| {
                if ui.add_enabled(player_ok, egui::Button::new("Carica le scene sul Player")).clicked() {
                    if let Some(crate::output::Live::Player(mut link)) = self.live_out.take() {
                        let (bytes, rep) = crate::export::player::show_bin(&self.project);
                        if !rep.empty.is_empty() {
                            self.status = format!("Scene vuote (sul Player = buio): {}", rep.empty.join(", "));
                        }
                        let prog = std::sync::Arc::new(std::sync::Mutex::new(0.0f32));
                        let p2 = prog.clone();
                        let (tx, rx) = mpsc::channel();
                        std::thread::spawn(move || {
                            let res = link.upload(&bytes, &|f| *p2.lock().unwrap() = f);
                            let _ = tx.send((link, res));
                        });
                        self.upload = Some((rx, prog));
                    }
                }
                if ui.button("Salva show.bin…").clicked() {
                    self.export_show();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Prova nota MIDI");
                ui.add(egui::DragValue::new(&mut self.test_note).range(0..=127));
                ui.weak(self.project.console.note_name(self.test_note));
                if ui.add_enabled(player_ok, egui::Button::new("Manda")).on_hover_text("Il Player fa quello che farebbe ricevendo questa nota dal B.Beat (l'uscita dal vivo si ferma per 2 s)").clicked() {
                    if let Some(crate::output::Live::Player(l)) = &mut self.live_out {
                        if let Err(e) = l.note(self.test_note) {
                            self.status = e;
                        }
                        self.live_last = Instant::now() + std::time::Duration::from_secs(2);
                    }
                }
                if ui.add_enabled(player_ok, egui::Button::new("Blackout")).clicked() {
                    if let Some(crate::output::Live::Player(l)) = &mut self.live_out {
                        if let Err(e) = l.blackout() {
                            self.status = e;
                        }
                        self.live_last = Instant::now() + std::time::Duration::from_secs(2);
                    }
                }
            });
            if let Some(w) = self.console_warning() {
                ui.colored_label(Color32::from_rgb(240, 180, 80), w);
            }
        });
        if !open {
            self.dev_open = false;
        }
    }

    fn export_test_midi(&mut self) {
        let Some(path) = self.dialog().add_filter("File MIDI", &["mid"]).set_file_name("prova mappa MIDI.mid").save_file() else {
            return;
        };
        let p = midi::test_project(&self.project, 4);
        let (bytes, rep) = midi::build(&p, midi::SmfType::Single);
        self.status = match std::fs::write(&path, bytes) {
            Ok(()) => format!("MIDI di prova: {} note a 120 BPM (B1·S1 a battuta 1, B1·S2 a battuta 2…, blackout alla fine)", rep.notes),
            Err(e) => format!("Errore di scrittura: {e}"),
        };
    }

    fn export_sheet(&mut self) {
        let Some(path) = self.dialog()
            .add_filter("Pagina HTML", &["html"])
            .set_file_name(format!("{} scheda luci.html", self.project.title))
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, sheet::build(&self.project)) {
            Ok(()) => self.status = format!("Scheda salvata: {} (aprila nel browser e stampala)", path.display()),
            Err(e) => self.status = format!("Errore di scrittura: {e}"),
        }
    }

    // ---------- pannelli ----------

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                if theme::theme().modern() {
                    ui.add_space(2.0);
                    ui.label(theme::ico(icon::LIGHTBULB_FILAMENT, 16.0, theme::pal().accent));
                    ui.label(RichText::new("Luci3D").family(theme::semibold()).size(14.5).color(theme::pal().text));
                    ui.separator();
                }
                ui.menu_button("File", |ui| {
                    if ui.button("Nuovo progetto").clicked() {
                        let console = self.project.console.clone();
                        let fixtures = self.project.fixtures.clone();
                        let scenes = self.project.scenes.clone();
                        let stage = self.project.stage;
                        self.project = Project { console, fixtures, scenes, stage, ..Default::default() };
                        self.history.reset(&self.project);
                        self.path = None;
                        self.clip = None;
                        self.player = None;
                        self.clock = None;
                        self.pos_sec = 0.0;
                        self.dirty = false;
                        self.status = "Nuovo progetto (luci, scene e profilo centralina mantenuti)".into();
                        ui.close_menu();
                    }
                    if ui.button("Apri…").clicked() {
                        ui.close_menu();
                        if let Some(p) = self.dialog().add_filter("Progetto Luci3D", &[PROJECT_EXT]).pick_file() {
                            self.open_project(&p);
                        }
                    }
                    if ui.button("Salva   (Ctrl+S)").clicked() {
                        ui.close_menu();
                        self.save(false);
                    }
                    if ui.button("Salva con nome…").clicked() {
                        ui.close_menu();
                        self.save(true);
                    }
                    ui.separator();
                    if ui.button("Carica audio di riferimento…").clicked() {
                        ui.close_menu();
                        self.choose_audio();
                    }
                    if ui
                        .button("Importa MIDI (per esempio quello del B.Beat)…")
                        .on_hover_text("Le note del file diventano richiami sulla timeline, con la mappa MIDI della centralina")
                        .clicked()
                    {
                        ui.close_menu();
                        self.import_midi();
                    }
                    ui.separator();
                    if ui.button("Esporta MIDI (tipo 0, una traccia)…").clicked() {
                        ui.close_menu();
                        self.export_midi(midi::SmfType::Single);
                    }
                    if ui.button("Esporta MIDI (tipo 1, multitraccia)…").clicked() {
                        ui.close_menu();
                        self.export_midi(midi::SmfType::Multi);
                    }
                    if ui.button("MIDI di prova (scene banchi 1–4, una per battuta)…").clicked() {
                        ui.close_menu();
                        self.export_test_midi();
                    }
                    if ui.button("Scheda di programmazione (HTML)…").clicked() {
                        ui.close_menu();
                        self.export_sheet();
                    }
                });
                ui.menu_button("Dispositivo", |ui| {
                    ui.label(RichText::new("Destinatario dal vivo").strong());
                    for d in [Destination::Console, Destination::Player, Destination::Both] {
                        if ui.radio_value(&mut self.project.destination, d, d.label()).changed() {
                            self.dirty = true;
                        }
                    }
                    ui.separator();
                    if ui.button("Luci dal vivo e Luci3D Player…").clicked() {
                        ui.close_menu();
                        self.dev_open = true;
                    }
                    if ui.button("Salva il file delle scene per il Player (show.bin)…").clicked() {
                        ui.close_menu();
                        self.export_show();
                    }
                });
                ui.menu_button("Centralina", |ui| {
                    if ui.button(theme::with_icon(icon::USB, "Cattura e scansione delle scene…")).clicked() {
                        ui.close_menu();
                        self.console_open = true;
                    }
                    ui.weak("Arduino sul DMX OUT; USB-MIDI per la scansione");
                });
                ui.menu_button("Vista", |ui| {
                    if ui.button("Prestazioni…").on_hover_text("Qualità della vista 3D e fotogrammi al secondo: meno calcolo, meno calore").clicked() {
                        ui.close_menu();
                        self.perf_open = true;
                    }
                    ui.separator();
                    ui.label(RichText::new("Tema").strong());
                    for t in theme::Theme::ALL {
                        if ui.radio(theme::theme() == t, t.label()).clicked() && theme::theme() != t {
                            theme::set(t);
                            theme::apply(ctx);
                            self.update.settings.theme = t.name().to_string();
                            self.update.settings.save();
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Aiuto", |ui| {
                    ui.strong(concat!("Luci3D versione ", env!("CARGO_PKG_VERSION")));
                    if ui.add_enabled(!self.update.busy(), egui::Button::new("Verifica aggiornamenti…")).clicked() {
                        ui.close_menu();
                        self.update.check(true);
                    }
                    if ui.checkbox(&mut self.update.settings.check_at_start, "Verifica aggiornamenti all'avvio").changed() {
                        self.update.settings.save();
                    }
                    if ui
                        .checkbox(&mut self.update.settings.beta, "Ricevi anche le versioni beta (di prova)")
                        .on_hover_text("Le beta hanno le novità prima, ma possono avere errori")
                        .changed()
                    {
                        self.update.settings.save();
                    }
                    ui.separator();
                    if ui.button("Guida (si apre nel browser)").clicked() {
                        ui.close_menu();
                        self.status = open_guide();
                    }
                    ui.separator();
                    ui.label(
                        "Spazio: play/pausa · Home: inizio\n\
                         1–8: scena del banco in modifica (in riproduzione la inserisce)\n\
                         B: blackout · Invio: inserisce il richiamo corrente alla testina\n\
                         Canc: elimina il cue selezionato · frecce sx/dx: spostano il cue selezionato\n\
                         T: tap tempo · Ctrl+S: salva · Ctrl+Z / Ctrl+Y: annulla / ripeti\n\
                         Pagina su/giù: battuta precedente/successiva\n\
                         Timeline: clic = aggiungi, trascina = sposta, tasto destro = elimina,\n\
                         rotella = scorri, Ctrl+rotella = zoom, clic sul righello = posizionati",
                    );
                });
                ui.separator();
                let col = if theme::theme().modern() { theme::pal().text } else { ui.visuals().text_color() };
                let can_undo = self.history.can_undo(&self.project);
                if ui
                    .add_enabled(can_undo, egui::Button::new(theme::ico(icon::ARROW_COUNTER_CLOCKWISE, 15.0, col)).frame(false))
                    .on_hover_text("Annulla (Ctrl+Z)")
                    .clicked()
                {
                    self.undo_redo(false);
                }
                if ui
                    .add_enabled(self.history.can_redo(), egui::Button::new(theme::ico(icon::ARROW_CLOCKWISE, 15.0, col)).frame(false))
                    .on_hover_text("Ripeti (Ctrl+Y)")
                    .clicked()
                {
                    self.undo_redo(true);
                }
                self.console_badge(ui);
                ui.separator();
                ui.label("Titolo");
                if ui.add(egui::TextEdit::singleline(&mut self.project.title).desired_width(160.0)).changed() {
                    self.dirty = true;
                }
            });
        });
    }

    /// Barra di trasporto in basso, tra la vista grafica e la timeline
    fn transport_ui(&mut self, ui: &mut egui::Ui) {
        ui.scope(|ui| {
            ui.add_space(if theme::theme().modern() { 5.0 } else { 2.0 });
            ui.horizontal(|ui| {
                let playing = self.playing();
                if transport_button(ui, Icon::ToStart, false, "Inizio (Home)").clicked() {
                    self.seek(0.0);
                }
                let back = transport_button(ui, Icon::Back, false, "Battuta precedente (Pagina su); tieni premuto per ripetere");
                if press_or_repeat(ui, &back, &mut self.hold) {
                    self.step_bar(false);
                }
                if transport_button(ui, Icon::Stop, false, "Stop: torna al punto di partenza; da fermo, all'inizio").clicked() {
                    self.stop();
                }
                if transport_button(ui, Icon::Pause, false, "Pausa: ferma qui").clicked() {
                    self.pause();
                }
                if transport_button(ui, Icon::Play, playing, "Play (Spazio = play/pausa)").clicked() {
                    self.play();
                }
                let fwd = transport_button(ui, Icon::Forward, false, "Battuta successiva (Pagina giù); tieni premuto per ripetere");
                if press_or_repeat(ui, &fwd, &mut self.hold) {
                    self.step_bar(true);
                }
                ui.add_space(6.0);
                let pos = self.position();
                let beat = self.playhead_beat();
                let time_txt = format!(
                    "{:02}:{:05.2}   {}",
                    (pos / 60.0) as u32,
                    pos % 60.0,
                    self.project.tempo.bar_beat_label(beat.floor())
                );
                if theme::theme().modern() {
                    let p = theme::pal();
                    egui::Frame::new().fill(p.sunken).stroke(egui::Stroke::new(1.0_f32, p.line)).corner_radius(6).inner_margin(egui::Margin::symmetric(12, 3)).show(ui, |ui| {
                        ui.label(RichText::new(time_txt).monospace().size(19.0).color(p.accent));
                    });
                } else {
                    ui.label(RichText::new(time_txt).monospace().size(18.0).color(Color32::from_rgb(140, 230, 160)));
                }
                if self.midi_out.is_some() {
                    ui.separator();
                    ui.checkbox(&mut self.midi_play, "Play sulla centralina")
                        .on_hover_text("I richiami partono anche verso la centralina, via USB-MIDI");
                }
                ui.separator();
                let tm = &mut self.project.tempo;
                let mut ch = false;
                ch |= ui.add(egui::DragValue::new(&mut tm.bpm).range(20.0..=300.0).speed(0.05).suffix(" BPM")).changed();
                if ui.button("Tap").on_hover_text("Batti il tempo (anche tasto T)").clicked() {
                    self.tap();
                }
                let busy = self.beat_rx.is_some();
                if ui.add_enabled(self.clip.is_some() && !busy, egui::Button::new(if busy { "Analisi…" } else { "Auto" }))
                    .on_hover_text("Rileva BPM e battuta 1 dall'audio")
                    .clicked()
                {
                    self.detect_beats();
                }
                if ui.small_button("×2").on_hover_text("Raddoppia i BPM (la battuta 1 resta dov'è)").clicked() {
                    self.project.tempo.bpm = (self.project.tempo.bpm * 2.0).min(300.0);
                    ch = true;
                }
                if ui.small_button("÷2").on_hover_text("Dimezza i BPM").clicked() {
                    self.project.tempo.bpm = (self.project.tempo.bpm / 2.0).max(20.0);
                    ch = true;
                }
                if let Some(info) = &self.beat_info {
                    ui.weak(info);
                }
                let tm = &mut self.project.tempo;
                ui.label("in");
                ch |= ui.add(egui::DragValue::new(&mut tm.beats_per_bar).range(1..=12).suffix("/4")).changed();
                ui.label("Battuta 1 a");
                ch |= ui.add(egui::DragValue::new(&mut tm.offset_s).range(0.0..=600.0).speed(0.001).suffix(" s").max_decimals(3)).changed();
                if ui.button("Qui").on_hover_text("La battuta 1 inizia alla posizione della testina").clicked() {
                    self.project.tempo.offset_s = (pos * 1000.0).round() / 1000.0;
                    ch = true;
                }
                if ui.button("Cambio tempo qui").on_hover_text("Nuovo BPM dalla battuta della testina (uguale al BPM attuale: modificalo nel pannello Profilo)").clicked() {
                    let b = self.tl.snap(beat, self.project.tempo.beats_per_bar).max(1.0);
                    let bpm = self.project.tempo.bpm_at(b);
                    self.project.tempo.changes.push(crate::model::tempo::TempoChange { beat: b, bpm });
                    ch = true;
                }
                self.dirty |= ch;
                ui.separator();
                if ui.add(egui::Slider::new(&mut self.volume, 0.0..=1.0).show_value(false).text("Vol")).changed() {
                    if let Some(p) = &self.player {
                        p.set_volume(self.volume);
                    }
                }
            });
            ui.add_space(2.0);
        });
    }

    fn scenes_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("scene").resizable(true).default_width(380.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                theme::section(ui, icon::LIGHTNING, "Richiami");
                theme::card(ui, |ui| {
                let banks = self.project.console.banks;
                let per = self.project.console.scenes_per_bank;
                ui.horizontal(|ui| {
                    if ui.button("◀").clicked() && self.edit_bank > 1 {
                        self.edit_bank -= 1;
                    }
                    ui.add(egui::DragValue::new(&mut self.edit_bank).range(1..=banks).prefix("Banco "));
                    if ui.button("▶").clicked() && self.edit_bank < banks {
                        self.edit_bank += 1;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for s in 1..=per {
                        let t = Trigger::Scene { bank: self.edit_bank, scene: s };
                        let defined = self.project.scene(self.edit_bank, s).is_some();
                        let name = self.project.scene(self.edit_bank, s).map(|x| x.name.clone()).unwrap_or_default();
                        let mut txt = RichText::new(format!("S{s}"));
                        if defined {
                            txt = txt.color(timeline::trigger_color(&t)).strong();
                        }
                        let r = ui.selectable_label(self.current == t, txt);
                        let note = self.project.console.note_for(t).map(|n| format!("nota {n} ({})", self.project.console.note_name(n))).unwrap_or_else(|| "fuori mappa MIDI".into());
                        let r = r.on_hover_text(if name.is_empty() { note } else { format!("{name} · {note}") });
                        if r.clicked() {
                            self.current = t;
                            self.edit_scene = s;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for n in 1..=self.project.console.chases {
                        let t = Trigger::Chase { n };
                        if ui.selectable_label(self.current == t, format!("Chase {n}")).clicked() {
                            self.current = t;
                        }
                    }
                    if ui.selectable_label(self.current == Trigger::Blackout, "Blackout").clicked() {
                        self.current = Trigger::Blackout;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Inserisci alla testina").on_hover_text("Inserisce il richiamo scelto alla posizione della testina (tasto Invio)").clicked() {
                        self.insert_at_playhead(self.current);
                    }
                    if self.midi_out.is_some() {
                        let ok = self.scan.is_none() && self.project.console.note_for(self.current).is_some();
                        if ui
                            .add_enabled(ok, egui::Button::new(theme::with_icon(icon::PAPER_PLANE_TILT, "Manda alla centralina")))
                            .on_hover_text("Manda subito la nota del richiamo scelto alla centralina (uscita USB-MIDI)")
                            .clicked()
                        {
                            self.send_now(self.current);
                        }
                    }
                    match self.project.console.note_for(self.current) {
                        Some(n) => ui.label(format!("{} = nota {n} ({})", self.current.label(), self.project.console.note_name(n)))
                            .on_hover_text("Nota MIDI che il file per il B.Beat manda alla centralina"),
                        None => ui.colored_label(Color32::from_rgb(240, 120, 80), format!("{}: fuori mappa MIDI", self.current.label()))
                            .on_hover_text("Non raggiungibile via MIDI con il profilo attuale"),
                    };
                });

                if let Trigger::Chase { n } = self.current {
                    ui.separator();
                    self.chase_editor(ui, n);
                }

                });
                theme::gap(ui);
                self.scene_editor(ui);
            });
        });
    }

    fn chase_editor(&mut self, ui: &mut egui::Ui, n: u8) {
        ui.label(RichText::new(format!("Chase {n} (solo per l'anteprima)")).strong());
        ui.small("Sulla centralina la velocità del chase dipende dal fader Speed: qui imposti passi e durata per vederlo in anteprima.");
        if self.project.chase(n).is_none() {
            if ui.button("Definisci passi").clicked() {
                self.project.chases.push(crate::model::Chase { n, steps: Vec::new(), step_beats: 1.0 });
                self.dirty = true;
            }
            return;
        }
        let (eb, es) = (self.edit_bank, self.edit_scene);
        let c = self.project.chases.iter_mut().find(|c| c.n == n).unwrap();
        let mut ch = false;
        ch |= ui.add(egui::DragValue::new(&mut c.step_beats).range(0.125..=16.0).speed(0.05).prefix("Passo ").suffix(" quarti")).changed();
        let steps: Vec<String> = c.steps.iter().map(|(b, s)| format!("B{b}·S{s}")).collect();
        ui.label(if steps.is_empty() { "Nessun passo".into() } else { steps.join("  >  ") });
        ui.horizontal(|ui| {
            if ui.button(format!("+ B{eb}·S{es}")).clicked() {
                c.steps.push((eb, es));
                ch = true;
            }
            if ui.button("Togli ultimo").clicked() {
                c.steps.pop();
                ch = true;
            }
        });
        self.dirty |= ch;
    }

    /// Salva nella scena in modifica i valori che arrivano dalla centralina
    fn capture_scene(&mut self) {
        let Some(frame) = self.capture.as_ref().and_then(|c| c.current()) else {
            self.status = "Niente da catturare: nessun segnale DMX dalla centralina".into();
            return;
        };
        let (bank, sc) = (self.edit_bank, self.edit_scene);
        let n = self.project.console.total_channels();
        let mut v = frame;
        v.resize(n, 0);
        let lit = v.iter().filter(|&&x| x > 0).count();
        self.project.scene_mut(bank, sc).values = v;
        self.dirty = true;
        self.status = format!("Catturata B{bank}·S{sc} ({lit} canali accesi)");
        if self.capture_advance {
            let per = self.project.console.scenes_per_bank;
            if sc < per {
                self.edit_scene += 1;
            } else if bank < self.project.console.banks {
                self.edit_bank += 1;
                self.edit_scene = 1;
            }
            self.current = Trigger::Scene { bank: self.edit_bank, scene: self.edit_scene };
        }
    }

    fn capture_ui(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, icon::USB, "Cattura con Arduino + shield DMX");
        ui.scope(|ui| {
                if let Some(c) = &self.capture {
                    let (ok, msg) = c.status();
                    ui.colored_label(if ok { Color32::from_rgb(120, 220, 120) } else { Color32::from_rgb(240, 180, 80) }, msg);
                    let port = c.port.clone();
                    let mut close = false;
                    ui.horizontal(|ui| {
                        ui.label(format!("Porta {port}"));
                        close = ui.button("Scollega").clicked();
                    });
                    if close {
                        self.capture = None;
                    }
                } else {
                    ui.horizontal(|ui| {
                        let ports = crate::capture::ports();
                        if !ports.contains(&self.capture_port) {
                            self.capture_port = ports.iter().find(|p| p.contains("usb") || p.contains("COM")).or(ports.first()).cloned().unwrap_or_default();
                        }
                        egui::ComboBox::from_id_salt("porta").width(170.0)
                            .selected_text(if self.capture_port.is_empty() { "nessuna porta" } else { &self.capture_port })
                            .show_ui(ui, |ui| {
                                for p in &ports {
                                    ui.selectable_value(&mut self.capture_port, p.clone(), p);
                                }
                            });
                        if ui.add_enabled(!self.capture_port.is_empty(), egui::Button::new("Collega")).clicked() {
                            match crate::capture::Capture::open(&self.capture_port) {
                                Ok(c) => {
                                    self.capture = Some(c);
                                    self.status = "Arduino collegato".into();
                                }
                                Err(e) => self.status = e,
                            }
                        }
                    });
                    ui.small("Sketch: firmware/luci3d_cattura_dmx. Cavo dal DMX OUT della centralina all'ingresso XLR della shield.");
                }
                if self.capture.is_some() {
                    ui.checkbox(&mut self.live_preview, "Il palco mostra la centralina in tempo reale");
                    ui.checkbox(&mut self.capture_advance, "Dopo la cattura passa alla scena successiva");
                    let (b, s) = (self.edit_bank, self.edit_scene);
                    if ui.button(RichText::new(format!("Cattura in B{b}·S{s}   (tasto C)")).strong()).clicked() {
                        self.capture_scene();
                    }
                    ui.small("Richiama la stessa scena sulla centralina, poi premi Cattura.");
                }
            });
    }

    /// Scansione automatica: USB-MIDI del PC → MIDI IN della centralina, Arduino sul DMX OUT
    fn scan_ui(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, icon::PIANO_KEYS, "Scansione automatica (USB-MIDI)");
        ui.scope(|ui| {
                if let Some(m) = &self.midi_out {
                    let name = m.name.clone();
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::from_rgb(120, 220, 120), format!("MIDI: {name}"));
                        if ui.add_enabled(self.scan.is_none(), egui::Button::new("Scollega")).clicked() {
                            self.midi_out = None;
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        let ports = crate::scan::midi_ports();
                        if !ports.contains(&self.midi_port) {
                            self.midi_port = ports.first().cloned().unwrap_or_default();
                        }
                        egui::ComboBox::from_id_salt("porta_midi").width(170.0)
                            .selected_text(if self.midi_port.is_empty() { "nessuna porta MIDI" } else { &self.midi_port })
                            .show_ui(ui, |ui| {
                                for p in &ports {
                                    ui.selectable_value(&mut self.midi_port, p.clone(), p);
                                }
                            });
                        if ui.add_enabled(!self.midi_port.is_empty(), egui::Button::new("Collega")).clicked() {
                            match crate::scan::MidiOut::open(&self.midi_port) {
                                Ok(m) => {
                                    self.status = format!("Uscita MIDI collegata: {}", m.name);
                                    self.midi_out = Some(m);
                                }
                                Err(e) => self.status = e,
                            }
                        }
                    });
                    ui.small("Interfaccia USB-MIDI del PC collegata al MIDI IN della centralina.");
                }

                let (b, s) = (self.edit_bank, self.edit_scene);
                let note = self.project.console.note_for(Trigger::Scene { bank: b, scene: s });
                let can_send = self.midi_out.is_some() && self.scan.is_none() && note.is_some();
                if ui.add_enabled(can_send, egui::Button::new(format!("Richiama B{b}·S{s} sulla centralina")))
                    .on_hover_text("Manda la nota della scena: utile per provare il collegamento o per la cattura manuale")
                    .clicked()
                {
                    if let (Some(m), Some(n)) = (&mut self.midi_out, note) {
                        let mm = &self.project.console.midi;
                        let r = m.note_on(mm.channel, n, mm.velocity).and_then(|_| {
                            std::thread::sleep(crate::scan::NOTE_LEN);
                            m.note_off(mm.channel, n)
                        });
                        self.status = match r {
                            Ok(()) => format!("Mandata nota {n} ({}) sul canale {}", self.project.console.note_name(n), mm.channel),
                            Err(e) => e,
                        };
                    }
                }

                ui.checkbox(&mut self.midi_play, "Durante il Play manda i richiami alla centralina")
                    .on_hover_text("Con l'uscita MIDI collegata, il Play di Luci3D pilota la centralina come farà il B.Beat col file esportato");

                ui.separator();
                let max_bank = self.project.console.midi.banks_via_midi.min(self.project.console.banks).max(1);
                ui.horizontal(|ui| {
                    ui.label("Banchi da");
                    ui.add(egui::DragValue::new(&mut self.scan_banks.0).range(1..=max_bank));
                    ui.label("a");
                    ui.add(egui::DragValue::new(&mut self.scan_banks.1).range(1..=max_bank));
                });
                self.scan_banks.0 = self.scan_banks.0.clamp(1, max_bank);
                self.scan_banks.1 = self.scan_banks.1.clamp(self.scan_banks.0, max_bank);
                ui.checkbox(&mut self.scan_detect, "Trova da solo la nota di banco 1 · scena 1 (0 o 36)")
                    .on_hover_text("Manda le note 0–7 e guarda se il DMX cambia; se no prova 36–43. Serve che il banco 1 abbia scene diverse tra loro.");

                if let Some(scan) = &self.scan {
                    let (done, total, label) = scan.progress();
                    let f = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                    ui.add(egui::ProgressBar::new(f).text(format!("{done}/{total}  {label}")));
                    if ui.button("Ferma").clicked() {
                        self.scan = None;
                        self.status = "Scansione fermata: le scene già lette restano salvate".into();
                    }
                } else {
                    let signal = self.capture.as_ref().is_some_and(|c| c.current().is_some());
                    let ready = signal && self.midi_out.is_some();
                    let (from, to) = self.scan_banks;
                    let n = (to - from + 1) as usize * self.project.console.scenes_per_bank as usize;
                    if ui.add_enabled(ready, egui::Button::new(RichText::new(format!("Scansiona {n} scene")).strong()))
                        .on_hover_text(format!("Sovrascrive le scene dei banchi {from}–{to} con quelle della centralina"))
                        .clicked()
                    {
                        self.start_scan();
                    }
                    if !ready {
                        ui.small("Servono l'Arduino collegato con segnale DMX e l'uscita MIDI.");
                    }
                    ui.small("Prima: Fade Time a zero, blackout spento, nessun chase in corso.");
                    if self.scan_backup.is_some() && ui.button("Ripristina le scene di prima della scansione").clicked() {
                        if let Some(b) = self.scan_backup.take() {
                            self.project.scenes = b;
                            self.dirty = true;
                            self.status = "Scene ripristinate com'erano prima della scansione".into();
                        }
                    }
                }
            });
    }

    fn start_scan(&mut self) {
        let reference = self.capture.as_ref().and_then(|c| c.current());
        self.scan_backup = Some(self.project.scenes.clone());
        self.scan = Some(crate::scan::Scan::new(self.project.console.clone(), self.scan_banks, self.scan_detect, reference));
        self.live_preview = true;
        self.status = "Scansione in corso…".into();
    }

    /// Un passo della scansione automatica (chiamato a ogni fotogramma)
    /// Manda subito un richiamo alla centralina (la nota si spegne da sola dopo poco)
    fn send_now(&mut self, t: Trigger) {
        let (Some(m), Some(note)) = (&mut self.midi_out, self.project.console.note_for(t)) else { return };
        let mm = &self.project.console.midi;
        if let Some((_, ch, n)) = self.midi_off.take() {
            let _ = m.note_off(ch, n);
        }
        match m.note_on(mm.channel, note, mm.velocity) {
            Ok(()) => {
                self.midi_off = Some((Instant::now(), mm.channel, note));
                self.status = format!("{} mandato alla centralina: nota {note} ({}) sul canale {}", t.label(), self.project.console.note_name(note), mm.channel);
            }
            Err(e) => {
                self.status = format!("{e} (uscita MIDI scollegata)");
                self.midi_out = None;
            }
        }
    }

    /// Durante il Play manda alla centralina i richiami che la testina attraversa
    fn midi_play_step(&mut self, ctx: &egui::Context) {
        let active = self.midi_play && self.scan.is_none() && self.playing();
        let beat = self.playhead_beat();
        let Some(m) = &mut self.midi_out else {
            self.midi_off = None;
            self.midi_last = None;
            return;
        };
        let mut err = None;
        if let Some((t, ch, n)) = self.midi_off {
            if t.elapsed() >= crate::scan::NOTE_LEN {
                err = m.note_off(ch, n).err();
                self.midi_off = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(10));
            }
        }
        if !active {
            self.midi_last = None;
        } else {
            let send = self.project.cue_to_send(self.midi_last, beat);
            self.midi_last = Some(beat);
            if let Some(note) = send.and_then(|t| self.project.console.note_for(t)) {
                let mm = &self.project.console.midi;
                if let Some((_, ch, n)) = self.midi_off.take() {
                    let _ = m.note_off(ch, n);
                }
                match m.note_on(mm.channel, note, mm.velocity) {
                    Ok(()) => self.midi_off = Some((Instant::now(), mm.channel, note)),
                    Err(e) => err = Some(e),
                }
            }
        }
        if let Some(e) = err {
            self.status = format!("{e} (uscita MIDI scollegata)");
            self.midi_out = None;
            self.midi_off = None;
        }
    }

    fn scan_step(&mut self, ctx: &egui::Context) {
        let Some(scan) = &mut self.scan else { return };
        let (Some(cap), Some(midi)) = (&self.capture, &mut self.midi_out) else {
            self.scan = None;
            self.status = "Scansione interrotta: Arduino o uscita MIDI scollegati".into();
            return;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(20));
        let count = cap.shared.lock().unwrap().frames;
        let frame = cap.current();
        let ch = self.project.console.midi.channel;
        let vel = self.project.console.midi.velocity;
        let n = self.project.console.total_channels();
        let mut err = None;
        for a in scan.tick(Instant::now(), count, frame.as_deref()) {
            use crate::scan::Action;
            match a {
                Action::NoteOn(note) => {
                    if let Err(e) = midi.note_on(ch, note, vel) {
                        err = Some(e);
                    }
                }
                Action::NoteOff(note) => {
                    if let Err(e) = midi.note_off(ch, note) {
                        err = Some(e);
                    }
                }
                Action::Base(base) => {
                    if self.project.console.midi.scene_note_base != base {
                        self.dirty = true;
                    }
                    self.project.console.midi.scene_note_base = base;
                    self.status = format!("La centralina risponde con la nota base {base}: impostata nel profilo");
                }
                Action::Save { bank, scene, mut values, .. } => {
                    values.resize(n, 0);
                    self.project.scene_mut(bank, scene).values = values;
                    self.edit_bank = bank;
                    self.edit_scene = scene;
                    self.dirty = true;
                }
                Action::Finished(msg) | Action::Failed(msg) => self.status = msg,
            }
        }
        if let Some(e) = err {
            self.status = format!("Scansione interrotta: {e}");
            self.scan = None;
        } else if self.scan.as_ref().is_some_and(|s| s.is_done()) {
            self.scan = None;
        }
    }

    /// Finestra con cattura e scansione (si apre dal menu Centralina o dall'indicatore in alto)
    /// Prova delle prestazioni: prima l'interfaccia da sola, poi la vista 3D a ogni livello di qualità
    fn bench_step(&mut self, ctx: &egui::Context, cpu_ms: Option<f32>) {
        let Some(b) = &mut self.bench else { return };
        ctx.request_repaint();
        if b.wait > 0 {
            b.wait -= 1;
            return;
        }
        if b.phase == 0 {
            // Interfaccia misurata con un progetto vero (luci, cue, scene), non con quello vuoto del primo avvio
            if self.bench_saved.is_none() {
                let demo = bench_scene().0;
                let user = std::mem::replace(&mut self.project, demo);
                self.bench_saved = Some((user, self.stage.selected.take(), self.tl.selected.take()));
                return;
            }
            if let Some(ms) = cpu_ms {
                b.add_ui(ms);
            }
            if b.phase == 0 {
                return;
            }
        }
        if let Some((user, sel, cue)) = self.bench_saved.take() {
            self.project = user;
            self.stage.selected = sel;
            self.tl.selected = cue;
        }
        if let (Some(p), Some(rs)) = (b.current(), &self.render_state) {
            let (proj, dmx) = self.bench_scene.get_or_insert_with(bench_scene);
            // Qualche disegno per fotogramma, così la prova dura pochi secondi
            for _ in 0..6 {
                if b.current() != Some(p) {
                    break;
                }
                let ms = self.view3d.bench_frame(rs, proj, dmx, &p.quality(), b.r3d.len());
                b.add_3d(ms);
            }
            return;
        }
        if let Some(res) = b.finish() {
            self.status = format!(
                "Prova delle prestazioni finita: qualità {} (si cambia da Vista > Prestazioni)",
                res.choice.label().to_lowercase()
            );
            self.update.settings.quality = res.choice.quality();
            self.update.settings.bench = Some(res);
            self.update.settings.save();
        }
        self.bench = None;
        self.bench_scene = None;
    }

    fn perf_window(&mut self, ctx: &egui::Context) {
        if let Some(b) = &self.bench {
            egui::Window::new("Prova delle prestazioni")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label("Misuro quanto regge questo computer per scegliere la qualità della vista 3D. Bastano pochi secondi.");
                    ui.add(egui::ProgressBar::new(b.progress()).show_percentage());
                });
        }
        if !self.perf_open {
            return;
        }
        let mut open = true;
        let mut run = false;
        egui::Window::new("Prestazioni").open(&mut open).resizable(false).show(ctx, |ui| {
            ui.set_width(440.0);
            let s = &mut self.update.settings;
            let mut q = s.quality;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Qualità").strong());
                for p in crate::perf::Preset::ALL {
                    if ui.radio(q.preset() == Some(p), p.label()).clicked() {
                        q = p.quality();
                    }
                }
                if q.preset().is_none() {
                    ui.weak("(personalizzata)");
                }
            });
            ui.add_space(4.0);
            egui::Grid::new("prestazioni").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Risoluzione della vista 3D");
                let mut pct = (q.scale * 100.0).round() as u32;
                if ui.add(egui::Slider::new(&mut pct, 40..=100).step_by(5.0).suffix(" %")).changed() {
                    q.scale = pct as f32 / 100.0;
                }
                ui.end_row();
                ui.label("Bordi lisci (antialiasing)");
                let mut aa = q.msaa > 1;
                if ui.checkbox(&mut aa, "").changed() {
                    q.msaa = if aa { 4 } else { 1 };
                }
                ui.end_row();
                ui.label("Fotogrammi al secondo (massimo)");
                ui.add(egui::Slider::new(&mut q.fps, 20..=60).step_by(5.0));
                ui.end_row();
                ui.label("Dettaglio dei fasci");
                ui.add(egui::Slider::new(&mut q.detail, 8..=32).step_by(2.0));
                ui.end_row();
            });
            if q != s.quality {
                s.quality = q.clamped();
                s.save();
            }
            ui.small("Sui portatili Media o Bassa scaldano meno e tengono la ventola più tranquilla. L'uscita MIDI e DMX non cambia.");
            ui.separator();
            match self.meter.last {
                Some((fps, ms, v3d)) => {
                    ui.label(format!(
                        "Ultimo secondo di movimento: {fps:.0} fotogrammi/s, {ms:.1} ms di calcolo per fotogramma (vista 3D {v3d:.1} ms), circa {:.0}% di un core.",
                        ms * fps / 10.0
                    ));
                }
                None => {
                    ui.weak("Muovi il palco o premi Play per vedere quanto calcola il programma.");
                }
            }
            ui.weak("Da fermo il programma non ridisegna e non consuma.");
            if let Some(rs) = &self.render_state {
                let info = rs.adapter.get_info();
                ui.weak(format!("Scheda video in uso: {} ({:?})", info.name, info.backend));
            }
            ui.separator();
            match &s.bench {
                Some(b) => {
                    ui.label(b.describe());
                    ui.label(format!("Qualità consigliata dalla prova: {}.", b.choice.label().to_lowercase()));
                }
                None => {
                    ui.weak("Prova delle prestazioni non ancora fatta.");
                }
            }
            if ui
                .add_enabled(self.bench.is_none() && self.view3d.available(), egui::Button::new("Esegui la prova delle prestazioni"))
                .on_hover_text("Misura questo computer e imposta la qualità consigliata")
                .clicked()
            {
                run = true;
            }
        });
        if run {
            self.bench = Some(crate::perf::Bench::new(5));
        }
        self.perf_open = open;
    }

    fn console_window(&mut self, ctx: &egui::Context) {
        if !self.console_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Centralina: cattura e scansione delle scene")
            .open(&mut open)
            .resizable(false)
            .default_width(380.0)
            .default_pos(ctx.screen_rect().right_top() + egui::vec2(-720.0, 60.0))
            .show(ctx, |ui| {
                let (b, s) = (self.edit_bank, self.edit_scene);
                ui.weak(format!("Le scene catturate vanno nella scena in modifica (ora B{b}·S{s}) o nei banchi scansionati."));
                theme::card(ui, |ui| self.capture_ui(ui));
                ui.add_space(6.0);
                theme::card(ui, |ui| self.scan_ui(ui));
            });
        if !open {
            self.console_open = false;
        }
    }

    /// Indicatore nella barra in alto: stato di Arduino e scansione; un clic apre la finestra
    fn console_badge(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal();
        let text = if let Some(scan) = &self.scan {
            let (done, total, _) = scan.progress();
            Some((format!("Scansione {done}/{total}"), p.warn))
        } else if let Some(c) = &self.capture {
            let (ok, _) = c.status();
            Some((if ok { "Arduino: segnale DMX ok".to_string() } else { "Arduino: nessun segnale".to_string() }, if ok { p.ok } else { p.warn }))
        } else {
            None
        };
        if let Some((t, col)) = text {
            ui.separator();
            let r = ui.add(egui::Button::new(RichText::new(theme::with_icon(icon::USB, &t)).color(col)).frame(false));
            if r.on_hover_text("Apri cattura e scansione").clicked() {
                self.console_open = true;
            }
        }
    }

    fn scene_editor(&mut self, ui: &mut egui::Ui) {
        let (bank, sc) = (self.edit_bank, self.edit_scene);
        theme::section(ui, icon::SLIDERS_HORIZONTAL, &format!("Scena B{bank}·S{sc}"));
        theme::card(ui, |ui| {
        let exists = self.project.scene(bank, sc).is_some();
        ui.checkbox(&mut self.preview_edit, "Mostra questa scena sul palco (da fermo)")
            .on_hover_text("Copia qui i valori programmati sulla centralina (o programmali qui e poi riportali con la scheda). Con la spunta il palco mostra questa scena invece della timeline, a riproduzione ferma.");
        if !exists {
            if ui.button("Crea scena").clicked() {
                self.project.scene_mut(bank, sc);
                self.dirty = true;
            }
            if let Some(clip) = &self.clipboard {
                if ui.button("Incolla scena copiata").clicked() {
                    let v = clip.clone();
                    self.project.scene_mut(bank, sc).values = v;
                    self.dirty = true;
                }
            }
            return;
        }
        let per = self.project.console.channels_per_scanner as usize;
        let scanners = self.project.console.scanners;
        // Etichette canale dalle fixture (solo i canali del tasto Scanner mostrato)
        let first = (self.edit_scanner as usize - 1) * per;
        let labels: Vec<String> = (first + 1..=(first + per).min(self.project.console.total_channels()))
            .map(|ch| {
                self.project
                    .fixtures
                    .iter()
                    .find_map(|f| {
                        let a = f.address as usize;
                        (ch >= a && ch < a + f.roles.len()).then(|| format!("{}\n{}", short_name(&f.name), f.channel_label(ch - a)))
                    })
                    .unwrap_or_default()
            })
            .collect();
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let s = self.project.scene_mut(bank, sc);
            changed |= ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("Nome della scena").desired_width(120.0)).changed();
            if ui.button("Copia").clicked() {
                self.clipboard = Some(self.project.scene_mut(bank, sc).values.clone());
            }
            if let Some(clip) = self.clipboard.clone() {
                if ui.button("Incolla").clicked() {
                    self.project.scene_mut(bank, sc).values = clip;
                    changed = true;
                }
            }
            if ui.button("Azzera").clicked() {
                self.project.scene_mut(bank, sc).values.fill(0);
                changed = true;
            }
            if ui.button("Elimina").clicked() {
                self.project.scenes.retain(|s| !(s.bank == bank && s.scene == sc));
                changed = true;
            }
        });
        if self.project.scene(bank, sc).is_none() {
            self.dirty |= changed;
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for s in 1..=scanners {
                let used = {
                    let v = &self.project.scene(bank, sc).unwrap().values;
                    v[(s as usize - 1) * per..(s as usize * per).min(v.len())].iter().any(|&x| x > 0)
                };
                let txt = if used { RichText::new(format!("{s}")).strong().color(Color32::from_rgb(120, 200, 255)) } else { RichText::new(format!("{s}")) };
                if ui.selectable_label(self.edit_scanner == s, txt).on_hover_text(format!("Tasto Scanner {s} della centralina (16 canali)")).clicked() {
                    self.edit_scanner = s;
                }
            }
        });
        let base = (self.edit_scanner as usize - 1) * per;
        let values = &mut self.project.scene_mut(bank, sc).values;
        egui::ScrollArea::horizontal().id_salt("fader").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = 140.0;
                for i in 0..per {
                    let ch = base + i;
                    if ch >= values.len() {
                        break;
                    }
                    ui.vertical(|ui| {
                        ui.set_width(34.0);
                        ui.small(format!("{}", i + 1));
                        let mut v = values[ch];
                        if ui.add(egui::Slider::new(&mut v, 0..=255).vertical().show_value(false)).changed() {
                            values[ch] = v;
                            changed = true;
                        }
                        if ui.add(egui::DragValue::new(&mut v).range(0..=255)).changed() {
                            values[ch] = v;
                            changed = true;
                        }
                        ui.small(labels.get(i).map(String::as_str).unwrap_or("")).on_hover_text(format!("Canale DMX {}", ch + 1));
                    });
                }
            });
        });
        self.dirty |= changed;
        });
    }

    /// Aggiunge una luce al primo tasto Scanner libero (una luce per Scanner, come si fa di solito)
    fn add_fixture(&mut self, mut f: Fixture) {
        let per = self.project.console.channels_per_scanner as u16;
        let next = self.project.fixtures.iter().map(|f| f.last_channel()).max().unwrap_or(0);
        f.address = next.div_ceil(per) * per + 1;
        let [w, h, _] = self.project.stage;
        let is_fog = f.roles.contains(&fixture::Role::Fog);
        let y = if is_fog { 0.2 } else { h * 0.9 };
        // Il punto della fila più lontano dalle luci già presenti alla stessa altezza
        let others: Vec<f32> = self.project.fixtures.iter().filter(|o| (o.pos[1] - y).abs() < 0.6).map(|o| o.pos[0]).collect();
        let mut best = (0.0f32, f32::MIN);
        let mut x = -w / 2.0 + 0.5;
        while x <= w / 2.0 - 0.5 {
            let d = others.iter().map(|o| (o - x).abs()).fold(f32::MAX, f32::min);
            if d > best.1 + 0.01 {
                best = (x, d);
            }
            x += 0.25;
        }
        // Di norma in fila da sinistra a destra, a 1,2 m dall'ultima; a fila piena, il punto più libero
        let next = others.iter().copied().fold(f32::MIN, f32::max) + 1.2;
        let x = if others.is_empty() {
            -w / 2.0 + 0.8
        } else if next <= w / 2.0 - 0.4 {
            next
        } else {
            best.0
        };
        f.pos = if is_fog { [w / 2.0 - 0.8, 0.2, -1.0] } else { [x, y, 0.0] };
        self.project.fixtures.push(f);
        self.stage.selected = Some(self.project.fixtures.len() - 1);
        self.dirty = true;
    }

    /// Cartella da cui parte la finestra "Da file…"
    fn qxf_start_dir() -> Option<PathBuf> {
        crate::library::bundled_dir()
            .or_else(|| [r"C:\QLC+\Fixtures", "/Applications/QLC+.app/Contents/Resources/Fixtures"].iter().map(PathBuf::from).find(|p| p.is_dir()))
    }

    /// Apre la ricerca nella libreria; al primo uso indicizza i file in un thread
    fn open_library(&mut self) {
        self.lib_open = true;
        if self.lib.is_none() && self.lib_rx.is_none() {
            let roots = crate::library::roots();
            if roots.is_empty() {
                self.status = "Cartella fixtures non trovata: copiala accanto al programma".into();
                return;
            }
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::model::qlc::scan_library(&roots));
            });
            self.lib_rx = Some(rx);
        }
    }

    /// Controllo aggiornamenti della libreria (in un thread: usa internet)
    fn library_check(&mut self) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(LibJob::Checked(crate::library::check()));
        });
        self.lib_job = Some(rx);
        *self.lib_progress.lock().unwrap() = "Controllo in corso…".into();
    }

    fn library_update(&mut self, c: crate::library::CheckResult) {
        let (tx, rx) = mpsc::channel();
        let prog = self.lib_progress.clone();
        std::thread::spawn(move || {
            let report = |m: String| *prog.lock().unwrap() = m;
            let mut parts = Vec::new();
            let mut res: Result<(), String> = Ok(());
            if c.qlc_new() {
                match crate::library::update_qlcplus(&c.remote.qlcplus, &report) {
                    Ok(n) => parts.push(format!("QLC+: {n} file nuovi o cambiati")),
                    Err(e) => res = Err(e),
                }
            }
            if res.is_ok() && c.ofl_new() {
                match crate::library::update_ofl(&c.remote.ofl, &report) {
                    Ok(n) => parts.push(format!("OFL: {n} modelli")),
                    Err(e) => res = Err(e),
                }
            }
            let _ = tx.send(LibJob::Updated(res.map(|_| parts.join(" · "))));
        });
        self.lib_job = Some(rx);
    }

    fn poll_library_job(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.lib_job else { return };
        let Ok(job) = rx.try_recv() else {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            return;
        };
        self.lib_job = None;
        match job {
            LibJob::Checked(Ok(c)) => {
                self.lib_msg = if c.qlc_new() || c.ofl_new() {
                    let mut v = Vec::new();
                    if c.qlc_new() {
                        v.push(format!("QLC+ del {}", crate::library::short_date(&c.remote.qlcplus.date)));
                    }
                    if c.ofl_new() {
                        v.push(format!("OFL del {}", crate::library::short_date(&c.remote.ofl.date)));
                    }
                    format!("Aggiornamenti disponibili: {}", v.join(", "))
                } else {
                    "La libreria è aggiornata".into()
                };
                self.lib_check = Some(c);
            }
            LibJob::Checked(Err(e)) => self.lib_msg = format!("Controllo non riuscito (serve internet): {e}"),
            LibJob::Updated(Ok(m)) => {
                self.lib_msg = format!("Libreria aggiornata. {m}");
                self.lib_check = None;
                // Rilegge la libreria con i file nuovi
                self.lib = None;
                self.open_library();
            }
            LibJob::Updated(Err(e)) => self.lib_msg = format!("Aggiornamento non riuscito: {e}"),
        }
    }

    /// Riga con le versioni e i pulsanti di aggiornamento
    fn library_sources_ui(&mut self, ui: &mut egui::Ui) {
        let v = crate::library::installed();
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!(
                "Fonti: QLC+ al {} · Open Fixture Library al {}",
                crate::library::short_date(&v.qlcplus.date),
                crate::library::short_date(&v.ofl.date)
            ));
        });
        ui.horizontal(|ui| {
            if self.lib_job.is_some() {
                ui.spinner();
                ui.label(self.lib_progress.lock().unwrap().clone());
                return;
            }
            if ui.button("Controlla aggiornamenti").clicked() {
                self.library_check();
            }
            if let Some(c) = self.lib_check.clone() {
                if (c.qlc_new() || c.ofl_new()) && ui.button(RichText::new("Aggiorna").strong()).clicked() {
                    self.library_update(c);
                }
            }
            if !self.lib_msg.is_empty() {
                ui.label(&self.lib_msg);
            }
        });
    }

    fn load_qxf(&mut self, path: &Path) {
        let res = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| crate::model::qlc::parse(&t));
        match res {
            Ok(def) => {
                // Preferisce la modalità a 9 canali se c'è (più comoda con 16 fader per Scanner)
                let m = def.modes.iter().position(|m| m.channels.len() == 9).unwrap_or(0);
                self.pending_qxf = Some((def, m));
            }
            Err(e) => self.status = format!("Impossibile leggere {}: {e}", path.display()),
        }
    }

    fn library_window(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.lib_rx {
            if let Ok(lib) = rx.try_recv() {
                self.lib = Some(lib);
                self.lib_rx = None;
            } else {
                ctx.request_repaint_after(FRAME);
            }
        }
        if !self.lib_open {
            return;
        }
        let mut open = true;
        let mut chosen: Option<PathBuf> = None;
        let mut from_file = false;
        self.poll_library_job(ctx);
        egui::Window::new("Libreria luci").default_size([560.0, 500.0]).open(&mut open).show(ctx, |ui| {
            self.library_sources_ui(ui);
            ui.separator();
            let Some(lib) = &self.lib else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Lettura della libreria…");
                });
                return;
            };
            ui.horizontal(|ui| {
                ui.label("Cerca");
                let r = ui.add(egui::TextEdit::singleline(&mut self.lib_query).hint_text("es. lixada moving, par rgbw, fog").desired_width(280.0));
                if self.lib_focus {
                    r.request_focus();
                    self.lib_focus = false;
                }
                if ui.button("Da file…").on_hover_text("Un .qxf scaricato altrove").clicked() {
                    from_file = true;
                }
            });
            let hits = crate::model::qlc::search(lib, &self.lib_query);
            ui.weak(format!("{} modelli su {}", hits.len(), lib.len()));
            ui.separator();
            let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, hits.len(), |ui, range| {
                for e in &hits[range] {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(false, format!("{} — {}", e.manufacturer, e.model)).clicked() {
                            chosen = Some(e.path.clone());
                        }
                        ui.weak(format!("{} · {}", e.kind, e.source));
                    });
                }
            });
        });
        if from_file {
            self.lib_open = false;
            self.import_qxf();
        } else if let Some(p) = chosen {
            self.lib_open = false;
            self.load_qxf(&p);
        } else {
            self.lib_open = open;
        }
    }

    fn import_qxf(&mut self) {
        let mut dlg = rfd::FileDialog::new().add_filter("Fixture QLC+", &["qxf"]);
        if let Some(d) = Self::qxf_start_dir() {
            dlg = dlg.set_directory(d);
        }
        let Some(path) = dlg.pick_file() else { return };
        self.load_qxf(&path);
    }

    /// Finestra per scegliere la modalità canali del modello importato
    fn qxf_window(&mut self, ctx: &egui::Context) {
        let Some((def, mut mode)) = self.pending_qxf.take() else { return };
        let mut open = true;
        let mut add = false;
        egui::Window::new("Importa da QLC+").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).open(&mut open).show(ctx, |ui| {
            ui.label(RichText::new(def.title()).strong());
            if !def.kind.is_empty() {
                ui.small(&def.kind);
            }
            ui.label("Modalità canali (deve essere quella impostata sul display della luce):");
            for (i, m) in def.modes.iter().enumerate() {
                ui.radio_value(&mut mode, i, format!("{} ({} canali)", m.name, m.channels.len()));
            }
            ui.separator();
            egui::Grid::new("qxf_ch").striped(true).show(ui, |ui| {
                for (k, c) in def.modes[mode].channels.iter().enumerate() {
                    ui.label(format!("{}", k + 1));
                    ui.label(&c.name);
                    ui.weak(c.role.short());
                    ui.end_row();
                }
            });
            if ui.button("Aggiungi la luce").clicked() {
                add = true;
            }
        });
        if add {
            let n = self.project.fixtures.len() + 1;
            let short = def.manufacturer.split_whitespace().next().filter(|m| !m.is_empty() && *m != "Generic").map(String::from)
                .unwrap_or_else(|| def.model.split_whitespace().take(2).collect::<Vec<_>>().join(" "));
            let f = def.to_fixture(mode, format!("{short} {n}"), 1);
            self.status = format!("Aggiunta {} ({})", f.name, f.model);
            self.add_fixture(f);
        } else if open {
            self.pending_qxf = Some((def, mode));
        }
    }

    fn fixtures_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("luci").resizable(true).default_width(320.0).max_width(420.0).show(ctx, |ui| {
            // Come a sinistra: la colonna si restringe e quello che non ci sta scorre (anche in orizzontale)
            egui::ScrollArea::both().show(ui, |ui| {
                theme::section(ui, icon::LIGHTBULB, "Luci");
                theme::card(ui, |ui| {
                let presets = fixture::presets();
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 80.0).clamp(90.0, 200.0);
                    egui::ComboBox::from_id_salt("preset").width(w).selected_text(presets[self.new_preset].0).show_ui(ui, |ui| {
                        for (i, (n, _)) in presets.iter().enumerate() {
                            ui.selectable_value(&mut self.new_preset, i, *n);
                        }
                    });
                    if ui.button("Aggiungi").clicked() {
                        let (name, roles) = presets[self.new_preset].clone();
                        let n = self.project.fixtures.len() + 1;
                        let is_fog = roles == vec![fixture::Role::Fog];
                        let f = Fixture {
                            name: format!("{} {n}", name.split(' ').next().unwrap_or("Luce")),
                            roles,
                            aim: [0.0, if is_fog { 90.0 } else { 20.0 }],
                            ..Default::default()
                        };
                        self.add_fixture(f);
                    }
                });
                if ui
                    .button("Cerca modello nella libreria…")
                    .on_hover_text("Librerie QLC+ e Open Fixture Library: canali e valori esatti di ogni luce")
                    .clicked()
                {
                    self.lib_focus = true;
                    self.open_library();
                }
                });
                theme::gap(ui);
                theme::card(ui, |ui| {
                let mut remove = None;
                let n_total = self.project.console.total_channels() as u16;
                let per = self.project.console.channels_per_scanner as usize;
                for i in 0..self.project.fixtures.len() {
                    let sel = self.stage.selected == Some(i);
                    let overlap = {
                        let f = &self.project.fixtures[i];
                        self.project.fixtures.iter().enumerate().any(|(j, g)| j != i && f.address <= g.last_channel() && g.address <= f.last_channel())
                    };
                    let f = &mut self.project.fixtures[i];
                    let (sc, fd) = self.project.console.scanner_fader(f.address as usize);
                    let head = format!("{}  ·  DMX {}–{}  ·  Scanner {sc}/fader {fd}", f.name, f.address, f.last_channel());
                    let resp = egui::CollapsingHeader::new(RichText::new(head).color(if sel { Color32::WHITE } else if theme::theme().modern() { theme::pal().text } else { Color32::LIGHT_GRAY }))
                        .id_salt(("fx", i))
                        .default_open(false)
                        .show(ui, |ui| {
                            let mut ch = false;
                            if !f.model.is_empty() {
                                ui.weak(&f.model);
                            }
                            ui.horizontal(|ui| {
                                ui.label("Nome");
                                ch |= ui.text_edit_singleline(&mut f.name).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Indirizzo DMX");
                                ch |= ui.add(egui::DragValue::new(&mut f.address).range(1..=n_total)).changed();
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Canali:");
                                for (k, r) in f.roles.iter_mut().enumerate() {
                                    egui::ComboBox::from_id_salt(("role", i, k)).width(52.0).selected_text(r.short()).show_ui(ui, |ui| {
                                        for opt in fixture::Role::ALL {
                                            ch |= ui.selectable_value(r, opt, opt.short()).changed();
                                        }
                                    });
                                }
                                if ui.small_button("+").clicked() {
                                    f.roles.push(fixture::Role::Other);
                                    ch = true;
                                }
                                if f.roles.len() > 1 && ui.small_button("-").clicked() {
                                    f.roles.pop();
                                    ch = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Pos (m)");
                                for (k, n) in ["x", "y", "z"].iter().enumerate() {
                                    ch |= ui.add(egui::DragValue::new(&mut f.pos[k]).speed(0.05).prefix(format!("{n} ")).max_decimals(2)).changed();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Supporto");
                                let before = f.mount;
                                egui::ComboBox::from_id_salt(("mount", i)).width(130.0).selected_text(f.mount.label()).show_ui(ui, |ui| {
                                    for m in fixture::Mount::ALL {
                                        ui.selectable_value(&mut f.mount, m, m.label());
                                    }
                                });
                                if f.mount != before {
                                    // Posizione e puntamento tipici del supporto scelto
                                    match f.mount {
                                        fixture::Mount::Floor => {
                                            f.pos[1] = 0.15;
                                            f.aim[1] = 150.0;
                                        }
                                        fixture::Mount::Stand => {
                                            f.pos[1] = f.pos[1].clamp(1.0, 2.5).max(1.8);
                                            f.aim[1] = 70.0;
                                        }
                                        fixture::Mount::Truss if f.pos[1] < 2.0 => f.pos[1] = self.project.stage[1] * 0.9,
                                        _ => {}
                                    }
                                    ch = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Puntamento");
                                ch |= ui.add(egui::DragValue::new(&mut f.aim[0]).range(-180.0..=180.0).suffix("° oriz")).changed();
                                ch |= ui.add(egui::DragValue::new(&mut f.aim[1]).range(0.0..=180.0).suffix("° da verticale")).changed();
                            });
                            if (f.address as usize - 1) / per != (f.last_channel() as usize - 1) / per {
                                ui.colored_label(Color32::from_rgb(240, 180, 80), "Occupa due tasti Scanner");
                            }
                            if f.last_channel() > n_total {
                                ui.colored_label(Color32::from_rgb(240, 100, 80), "Supera i canali della centralina");
                            }
                            if ui.button("Rimuovi").clicked() {
                                remove = Some(i);
                            }
                            ch
                        });
                    if resp.header_response.clicked() {
                        self.stage.selected = Some(i);
                    }
                    if resp.body_returned == Some(true) {
                        self.dirty = true;
                    }
                    if overlap {
                        ui.colored_label(Color32::from_rgb(240, 100, 80), "  ! canali sovrapposti a un'altra luce");
                    }
                }
                if let Some(i) = remove {
                    self.project.fixtures.remove(i);
                    self.stage.selected = None;
                    self.dirty = true;
                }

                });
                theme::gap(ui);
                theme::card(ui, |ui| {
                    egui::CollapsingHeader::new(theme::with_icon(icon::PIANO_KEYS, "Profilo centralina e mappa MIDI")).show(ui, |ui| self.profile_editor(ui));
                    egui::CollapsingHeader::new(theme::with_icon(icon::METRONOME, "Cambi di tempo")).show(ui, |ui| self.tempo_editor(ui));
                });
            });
        });
    }

    fn profile_editor(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.project.console;
        let mut ch = false;
        ui.horizontal(|ui| {
            ui.label("Nome");
            ch |= ui.text_edit_singleline(&mut c.name).changed();
        });
        egui::Grid::new("profilo").num_columns(2).show(ui, |ui| {
            let m = &mut c.midi;
            ui.label("Canale MIDI");
            ch |= ui.add(egui::DragValue::new(&mut m.channel).range(1..=16)).changed();
            ui.end_row();
            ui.label("Nota banco 1 · scena 1");
            ch |= ui.add(egui::DragValue::new(&mut m.scene_note_base).range(0..=127)).changed();
            ui.end_row();
            ui.label("Banchi raggiungibili via MIDI");
            ch |= ui.add(egui::DragValue::new(&mut m.banks_via_midi).range(1..=30)).changed();
            ui.end_row();
            ui.label("Nota chase 1");
            ch |= ui.add(egui::DragValue::new(&mut m.chase_note_base).range(0..=127)).changed();
            ui.end_row();
            ui.label("Nota blackout");
            ch |= ui.add(egui::DragValue::new(&mut m.blackout_note).range(0..=127)).changed();
            ui.end_row();
            ui.label("Velocity");
            ch |= ui.add(egui::DragValue::new(&mut m.velocity).range(1..=127)).changed();
            ui.end_row();
            ui.label("Durata nota (sedicesimi)");
            ch |= ui.add(egui::DragValue::new(&mut m.note_len_16th).range(1..=16)).changed();
            ui.end_row();
            ui.label("Banchi / scene per banco");
            ui.horizontal(|ui| {
                ch |= ui.add(egui::DragValue::new(&mut c.banks).range(1..=60)).changed();
                ch |= ui.add(egui::DragValue::new(&mut c.scenes_per_bank).range(1..=16)).changed();
            });
            ui.end_row();
            ui.label("Chase");
            ch |= ui.add(egui::DragValue::new(&mut c.chases).range(0..=12)).changed();
            ui.end_row();
        });
        ui.small("Nota = base + (banco-1)×scene per banco + (scena-1). Verifica con la tastiera MIDI: se una scena risponde a un'altra nota, aggiungi un'eccezione.");
        ui.label("Eccezioni (banco, scena, nota):");
        let mut remove = None;
        for (i, o) in c.midi.overrides.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ch |= ui.add(egui::DragValue::new(&mut o.0).range(1..=60).prefix("B")).changed();
                ch |= ui.add(egui::DragValue::new(&mut o.1).range(1..=16).prefix("S")).changed();
                ch |= ui.add(egui::DragValue::new(&mut o.2).range(0..=127).prefix("nota ")).changed();
                if ui.small_button("x").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            c.midi.overrides.remove(i);
            ch = true;
        }
        if ui.button("+ eccezione").clicked() {
            c.midi.overrides.push((1, 1, 0));
            ch = true;
        }
        if ch {
            self.dirty = true;
            self.project.normalize();
        }
    }

    fn tempo_editor(&mut self, ui: &mut egui::Ui) {
        let mut remove = None;
        let mut ch = false;
        let bpb = self.project.tempo.beats_per_bar.max(1) as f64;
        for (i, c) in self.project.tempo.changes.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let mut bar = c.beat / bpb + 1.0;
                if ui.add(egui::DragValue::new(&mut bar).range(1.0..=999.0).speed(0.05).prefix("battuta ").max_decimals(2)).changed() {
                    c.beat = (bar - 1.0) * bpb;
                    ch = true;
                }
                ch |= ui.add(egui::DragValue::new(&mut c.bpm).range(20.0..=300.0).speed(0.05).suffix(" BPM")).changed();
                if ui.small_button("x").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.project.tempo.changes.remove(i);
            ch = true;
        }
        if self.project.tempo.changes.is_empty() {
            ui.small("Nessuno: il brano ha tempo costante. Usa «Cambio tempo qui» nella barra in alto.");
        }
        self.dirty |= ch;
    }

    /// Finestre degli aggiornamenti e installazione della versione scaricata
    fn update_windows(&mut self, ctx: &egui::Context) {
        let Some(crate::update::Request::Install { package, save_first }) = self.update.draw(ctx, self.dirty) else {
            return;
        };
        if save_first {
            self.save(false);
            if self.dirty {
                self.update.message = Some("Progetto non salvato: aggiornamento annullato.".into());
                return;
            }
        }
        if let Some(p) = &self.player {
            p.set_playing(false);
        }
        match crate::update::install_and_restart(&package) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                self.update.message = Some(format!(
                    "Aggiornamento non riuscito: {e}. Puoi scaricare lo zip dalla pagina delle versioni: https://github.com/matteo80/luci3d/releases"
                ))
            }
        }
    }

    fn timeline_panel(&mut self, ctx: &egui::Context) {
        // Trasporto e timeline in un solo pannello: il bordo in alto si trascina per alzarli o abbassarli
        egui::TopBottomPanel::bottom("timeline").resizable(true).default_height(310.0).min_height(210.0).show(ctx, |ui| {
            self.transport_ui(ui);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Canale MIDI");
                if ui
                    .add(egui::DragValue::new(&mut self.project.console.midi.channel).range(1..=16))
                    .on_hover_text("Canale su cui il file MIDI manda le note: deve essere quello impostato sulla centralina (tasto MIDI/ADD). È lo stesso valore del pannello Profilo.")
                    .changed()
                {
                    self.dirty = true;
                }
                ui.separator();
                ui.label("Aggancio");
                let names = [(0u32, "battuta"), (1, "1/4"), (2, "1/8"), (4, "1/16"), (3, "terzine")];
                let cur = names.iter().find(|n| n.0 == self.tl.snap_div).map(|n| n.1).unwrap_or("?");
                egui::ComboBox::from_id_salt("snap").width(80.0).selected_text(cur).show_ui(ui, |ui| {
                    for (v, n) in names {
                        ui.selectable_value(&mut self.tl.snap_div, v, n);
                    }
                });
                ui.add(egui::Slider::new(&mut self.tl.px_per_beat, 4.0..=400.0).logarithmic(true).show_value(false).text("Zoom"));
                if ui.button("Adatta").on_hover_text("Mostra tutto il brano").clicked() {
                    self.tl.fit = true;
                }
                ui.checkbox(&mut self.tl.follow, "Segui");
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.new_section).desired_width(90.0));
                if ui.button("+ Sezione").on_hover_text("Etichetta alla battuta della testina").clicked() {
                    let beat = self.tl.snap(self.playhead_beat(), self.project.tempo.beats_per_bar);
                    self.project.sections.push(Section { beat, name: self.new_section.clone() });
                    self.project.sort_cues();
                    self.dirty = true;
                }
                if !self.project.sections.is_empty() && ui.button("- ultima sez.").clicked() {
                    let ph = self.playhead_beat();
                    if let Some(i) = self.project.sections.iter().rposition(|s| s.beat <= ph + 1e-6) {
                        self.project.sections.remove(i);
                        self.dirty = true;
                    }
                }
                ui.separator();
                if let Some(i) = self.tl.selected {
                    if let Some(c) = self.project.cues.get(i) {
                        ui.label(format!("Selezionato: {} a {}", c.trigger.label(), self.project.tempo.bar_beat_label(c.beat)));
                        if self.project.destination.player() {
                            let mut f = c.fade_s;
                            if ui
                                .add(egui::DragValue::new(&mut f).range(0.0..=12.7).speed(0.05).suffix(" s").max_decimals(1))
                                .on_hover_text("Dissolvenza verso questo richiamo (solo Luci3D Player)")
                                .changed()
                            {
                                self.project.cues[i].fade_s = f;
                                self.dirty = true;
                            }
                        }
                        if ui.button("Sostituisci col corrente").clicked() {
                            let cur = self.current;
                            self.project.cues[i].trigger = cur;
                            self.dirty = true;
                        }
                        if ui.button("Elimina").clicked() {
                            self.project.cues.remove(i);
                            self.tl.selected = None;
                            self.dirty = true;
                        }
                    }
                }
                ui.label(format!("{} cue", self.project.cues.len()));
            });
            let pos = self.position();
            let playing = self.playing();
            if let Some(TimelineAction::Seek(s)) =
                timeline::show(ui, &mut self.tl, &mut self.project, self.clip.as_ref(), pos, playing, self.current, &mut self.dirty)
            {
                self.seek(s);
            }
        });
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // Con un campo di testo attivo o una finestra di dialogo aperta i tasti non sono scorciatoie
        if ctx.wants_keyboard_input() || self.lib_open || self.pending_qxf.is_some() || self.pending_midi.is_some() {
            return;
        }
        let (redo, undo) = ctx.input_mut(|i| {
            let redo = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::Z) || i.consume_key(egui::Modifiers::COMMAND, Key::Y);
            (redo, i.consume_key(egui::Modifiers::COMMAND, Key::Z))
        });
        if undo || redo {
            self.undo_redo(redo);
        }
        let (space, home, del, enter, b, t, save, left, right, num, cap) = ctx.input(|i| {
            let num = (0..8).find(|k| {
                let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
                i.key_pressed(keys[*k])
            });
            (
                i.key_pressed(Key::Space),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::B),
                i.key_pressed(Key::T),
                i.modifiers.command && i.key_pressed(Key::S),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                num,
                i.key_pressed(Key::C),
            )
        });
        if space {
            self.toggle_play();
        }
        if cap && self.capture.is_some() && self.scan.is_none() {
            self.capture_scene();
        }
        if home {
            self.seek(0.0);
        }
        let (pg_up, pg_down) = ctx.input(|i| (i.key_pressed(Key::PageUp), i.key_pressed(Key::PageDown)));
        if pg_up || pg_down {
            self.step_bar(pg_down);
        }
        if save {
            self.save(false);
        }
        if t {
            self.tap();
        }
        if del {
            if let Some(i) = self.tl.selected.take() {
                if i < self.project.cues.len() {
                    self.project.cues.remove(i);
                    self.dirty = true;
                }
            }
        }
        if left || right {
            if let Some(c) = self.tl.selected.and_then(|i| self.project.cues.get_mut(i)) {
                let step = if self.tl.snap_div == 0 { self.project.tempo.beats_per_bar as f64 } else { 1.0 / self.tl.snap_div as f64 };
                c.beat = (c.beat + if right { step } else { -step }).max(-16.0);
                let moved = c.clone();
                self.project.sort_cues();
                self.tl.selected = self.project.cues.iter().position(|x| *x == moved);
                self.dirty = true;
            }
        }
        if let Some(k) = num {
            let s = k as u8 + 1;
            if s <= self.project.console.scenes_per_bank {
                self.current = Trigger::Scene { bank: self.edit_bank, scene: s };
                self.edit_scene = s;
                if self.playing() {
                    self.insert_at_playhead(self.current);
                }
            }
        }
        if b {
            self.current = Trigger::Blackout;
            if self.playing() {
                self.insert_at_playhead(Trigger::Blackout);
            }
        }
        if enter {
            self.insert_at_playhead(self.current);
        }
    }
}

/// Apre la guida HTML nel browser. Restituisce il messaggio per la barra di stato.
fn open_guide() -> String {
    let mut cands = vec![PathBuf::from("guida")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.insert(0, d.join("guida"));
            cands.insert(1, d.join("../Resources/guida"));
        }
    }
    cands.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("guida"));
    let Some(file) = cands.into_iter().map(|d| d.join("Guida-Luci3D.html")).find(|p| p.is_file()) else {
        return "Guida non trovata (cartella guida accanto al programma)".into();
    };
    let res = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(&file).spawn()
    } else if cfg!(windows) {
        std::process::Command::new("explorer").arg(&file).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(&file).spawn()
    };
    match res {
        Ok(_) => "Guida aperta nel browser".into(),
        Err(e) => format!("Impossibile aprire la guida: {e} ({})", file.display()),
    }
}

fn short_name(s: &str) -> String {
    s.chars().take(6).collect()
}

impl eframe::App for LuciApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Tetto ai fotogrammi: senza vsync, se qualcosa chiede un ridisegno immediato a ogni giro
        // (animazioni dell'interfaccia durante il Play) si arriverebbe a centinaia al secondo
        // Calcolo del fotogramma precedente (eframe lo misura con l'attesa qui sotto, che va tolta)
        let cpu_ms = _frame.info().cpu_usage.map(|s| (s * 1000.0 - self.slept_ms).max(0.0));
        if let Some(ms) = cpu_ms {
            if let Some((fps, ms, v3d)) = self.meter.add(ms, self.view3d.last_ms) {
                if let Some(f) = &mut self.profile {
                    use std::io::Write;
                    let _ = writeln!(f, "fps {fps:.1}  calcolo {ms:.2} ms  vista3d {v3d:.2} ms  core {:.0}%", ms * fps / 10.0);
                }
            }
        }
        self.view3d.last_ms = 0.0;
        let t_sleep = Instant::now();
        if let Some(rest) = self.update.settings.quality.frame().checked_sub(self.frame_start.elapsed()) {
            std::thread::sleep(rest);
        }
        self.slept_ms = t_sleep.elapsed().as_secs_f32() * 1000.0;
        self.frame_start = Instant::now();
        self.bench_step(ctx, cpu_ms);
        self.poll_loading();
        self.poll_beats();
        self.shortcuts(ctx);
        if self.playing() || self.loading.is_some() || self.beat_rx.is_some() {
            ctx.request_repaint_after(FRAME);
        }

        let title = format!(
            "Luci3D — {}{}",
            self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.project.title.clone()),
            if self.dirty { " •" } else { "" }
        );
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        self.screenshot_step(ctx);
        self.top_bar(ctx);
        egui::TopBottomPanel::bottom("stato").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if theme::theme().modern() {
                    ui.label(theme::ico(icon::INFO, 14.0, theme::pal().dim));
                    ui.label(RichText::new(&self.status).color(theme::pal().dim).size(12.5));
                } else {
                    ui.label(&self.status);
                }
            });
        });
        self.timeline_panel(ctx);
        self.scenes_panel(ctx);
        self.fixtures_panel(ctx);
        self.library_window(ctx);
        self.update_windows(ctx);
        self.device_window(ctx);
        self.console_window(ctx);
        self.qxf_window(ctx);
        self.midi_window(ctx);
        self.perf_window(ctx);

        self.scan_step(ctx);
        self.midi_play_step(ctx);
        let beat = self.playhead_beat();
        let live = if self.live_preview && !self.playing() { self.capture.as_ref().and_then(|c| c.current()) } else { None };
        if self.capture.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let (dmx, active) = if let Some(mut v) = live {
            v.resize(self.project.console.total_channels(), 0);
            (v, "dal vivo (centralina)".to_string())
        } else if self.preview_edit && !self.playing() {
            let n = self.project.console.total_channels();
            let v = self.project.scene(self.edit_bank, self.edit_scene).map(|s| s.values.clone()).unwrap_or_else(|| vec![0; n]);
            (v, format!("Anteprima B{}·S{}", self.edit_bank, self.edit_scene))
        } else {
            let (v, c) = if self.project.destination.player() { self.project.dmx_at_faded(beat) } else { self.project.dmx_at(beat) };
            let label = c.map(|c| c.trigger.label()).unwrap_or_else(|| "nessun cue".into());
            (v, label)
        };
        // Vista 3D da ferma: si anima solo se il fumo esce davvero o uno strobo è acceso
        if self.stage.view == stage::ViewKind::Persp && !self.playing() {
            let anim = self.project.fixtures.iter().any(|f| {
                let s = f.state(&dmx);
                s.fog > 0.01 || (s.strobe > 0.05 && s.intensity > 0.01)
            });
            if anim {
                ctx.request_repaint_after(FRAME);
            }
        }
        // Uscita dal vivo: al massimo 30 fotogrammi al secondo
        if let Some(out) = &mut self.live_out {
            if self.live_last <= Instant::now() && self.live_last.elapsed() >= std::time::Duration::from_millis(33) {
                self.live_last = Instant::now();
                if let Err(e) = out.send(&dmx) {
                    self.status = format!("{e} (uscita dal vivo scollegata)");
                    self.live_out = None;
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        let time = self.position();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if theme::theme().modern() {
                    let p = theme::pal();
                    ui.label(theme::ico(icon::BROADCAST, 15.0, p.accent));
                    ui.label(RichText::new("IN USCITA").family(theme::semibold()).size(11.5).color(p.dim).extra_letter_spacing(0.8));
                    ui.label(RichText::new(&active).family(theme::semibold()).color(p.text));
                } else {
                    ui.label(RichText::new(format!("In uscita: {active}")).strong());
                }
                if let Some(Trigger::Chase { n }) = self.project.dmx_at(beat).1.map(|c| c.trigger) {
                    if self.project.chase(n).is_none() {
                        ui.colored_label(Color32::from_rgb(240, 180, 80), "(chase senza passi definiti: anteprima spenta)");
                    }
                }
            });
            if stage::header(ui, &mut self.stage, &mut self.project, &mut self.dirty) {
                if self.bench.as_ref().map(|b| b.phase > 0).unwrap_or(false) {
                    // Durante la prova la scheda video lavora per la misura: la vista aspetta
                    ui.centered_and_justified(|ui| ui.weak("Prova delle prestazioni in corso…"));
                } else if let Some(i) =
                    self.view3d.show(ui, self.render_state.as_ref(), &self.project, &dmx, time, self.stage.selected, &self.update.settings.quality)
                {
                    self.stage.selected = Some(i);
                }
            } else {
                stage::show(ui, &mut self.stage, &mut self.project, &dmx, time, &mut self.dirty);
            }
        });

        // Annulla: registra le modifiche a gesto finito (niente trascinamenti, scritture o scansioni in corso)
        if self.scan.is_none() && self.bench_saved.is_none() && !ctx.wants_keyboard_input() && !ctx.input(|i| i.pointer.any_down()) {
            self.history.commit(&self.project);
        }
    }
}

/// Palco per la prova delle prestazioni: il progetto dimostrativo, nel momento con più luci accese
fn bench_scene() -> (Project, Vec<u8>) {
    let mut p: Project = toml::from_str(include_str!("../esempi/demo.luci3d")).unwrap_or_default();
    p.normalize();
    let beats: Vec<f64> = p.cues.iter().map(|c| c.beat + 0.01).collect();
    let dmx = beats
        .into_iter()
        .map(|b| p.dmx_at(b).0)
        .max_by_key(|v| v.iter().map(|&x| x as u32).sum::<u32>())
        .unwrap_or_else(|| p.dmx_at(0.0).0);
    (p, dmx)
}

/// PNG minimale (RGBA, senza filtri) per le schermate di sviluppo
fn save_png(path: &Path, img: &egui::ColorImage) -> std::io::Result<()> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend(kind);
        out.extend(data);
        out.extend(crc.sum().to_be_bytes());
    }
    let [w, h] = img.size;
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in img.pixels.chunks(w) {
        raw.push(0);
        for c in row {
            raw.extend(c.to_srgba_unmultiplied());
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&raw)?;
    let mut out = vec![0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z.finish()?);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)
}

// ---------- tasti di trasporto ----------

#[derive(Clone, Copy)]
enum Icon {
    ToStart,
    Back,
    Stop,
    Pause,
    Play,
    Forward,
}

/// Tasto con icona disegnata (non dipende dai simboli presenti nel font)
fn transport_button(ui: &mut egui::Ui, icon: Icon, active: bool, tip: &str) -> egui::Response {
    let size = egui::vec2(34.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let resp = resp.on_hover_text(tip);
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact_selectable(&resp, active);
        let p = ui.painter();
        p.rect(rect, 4.0, v.weak_bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
        let col = match icon {
            Icon::Play if active => theme::pal().ok,
            _ => v.fg_stroke.color,
        };
        let c = rect.center();
        let h = 7.0;
        let tri = |p: &egui::Painter, x: f32, right: bool| {
            let (a, b) = if right { (x - h * 0.8, x + h * 0.8) } else { (x + h * 0.8, x - h * 0.8) };
            p.add(egui::Shape::convex_polygon(
                vec![egui::pos2(a, c.y - h), egui::pos2(b, c.y), egui::pos2(a, c.y + h)],
                col,
                egui::Stroke::NONE,
            ));
        };
        let bar = |p: &egui::Painter, x: f32, w: f32| {
            p.rect_filled(egui::Rect::from_center_size(egui::pos2(x, c.y), egui::vec2(w, h * 2.0)), 1.0, col);
        };
        match icon {
            Icon::ToStart => {
                bar(p, c.x - 6.5, 2.5);
                tri(p, c.x + 1.5, false);
            }
            Icon::Back => {
                tri(p, c.x - 3.5, false);
                tri(p, c.x + 4.5, false);
            }
            Icon::Stop => {
                p.rect_filled(egui::Rect::from_center_size(c, egui::vec2(h * 1.8, h * 1.8)), 1.5, col);
            }
            Icon::Pause => {
                bar(p, c.x - 3.5, 4.0);
                bar(p, c.x + 3.5, 4.0);
            }
            Icon::Play => tri(p, c.x + 1.0, true),
            Icon::Forward => {
                tri(p, c.x - 4.5, true);
                tri(p, c.x + 3.5, true);
            }
        }
    }
    resp
}

/// Vero alla pressione del tasto e poi, tenendolo premuto, a ripetizione
/// (la prima dopo 0,4 s, poi ogni 0,15 s)
fn press_or_repeat(ui: &egui::Ui, resp: &egui::Response, hold: &mut Option<(egui::Id, Instant, u32)>) -> bool {
    let down = resp.is_pointer_button_down_on();
    match hold {
        Some((id, t0, n)) if *id == resp.id => {
            if !down {
                *hold = None;
                return false;
            }
            ui.ctx().request_repaint_after(FRAME);
            if t0.elapsed().as_secs_f32() >= 0.4 + 0.15 * *n as f32 {
                *n += 1;
                return true;
            }
            false
        }
        _ if down => {
            *hold = Some((resp.id, Instant::now(), 0));
            true
        }
        _ => false,
    }
}
