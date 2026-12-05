//! Aggiornamento del programma dalle Release di GitHub (schema ripreso da Dima3D).
//!
//! All'avvio (se attivo) o dal menu Aiuto si chiede a GitHub l'ultima versione pubblicata. Se è
//! più nuova si mostrano le novità e si chiede se aggiornare. Lo zip giusto per il sistema
//! (`…-windows.zip` o `…-mac.zip`) si scarica con il curl di sistema e si estrae in una cartella
//! temporanea, poi:
//! - **Windows**: l'exe in uso viene rinominato (`luci3d.exe.old`: Windows non lascia
//!   sovrascrivere un programma aperto, ma lo lascia rinominare) e i file nuovi prendono il posto
//!   dei vecchi;
//! - **Mac**: `Luci3D.app` viene rinominata in `Luci3D.app.old` e la nuova app va al suo posto
//!   (scaricata con curl non ha la "quarantena", quindi si apre senza avvisi).
//!
//! Il programma si riapre da solo; la copia vecchia si cancella all'avvio successivo.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Repository delle Release.
const REPO: &str = "matteo80/luci3d";
/// Solo gli zip delle Release del progetto si possono scaricare.
const DOWNLOAD_PREFIX: &str = "https://github.com/matteo80/luci3d/releases/download/";
/// Nome dell'exe nel pacchetto Windows.
const EXE: &str = "luci3d.exe";
/// Nome dell'app nel pacchetto Mac.
const APP: &str = "Luci3D.app";
/// Cartella temporanea del download.
const TMP: &str = "Luci3D-aggiornamento";

/// Parte del nome dello zip per questo sistema.
fn platform_tag() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else {
        "windows"
    }
}

/// Versione pubblicata su GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// Senza la `v` davanti (es. `0.1.2`)
    pub version: String,
    pub zip_url: String,
    /// Dimensione dello zip in byte (0 se GitHub non la dice)
    pub size: u64,
    pub page_url: String,
    /// Note della versione (testo della Release)
    pub notes: String,
    /// Pubblicata come versione di prova (pre-release su GitHub)
    pub beta: bool,
}

/// Numeri della versione e, per le beta, il suffisso (`0.1.3-beta.2` → [0,1,3] e [2]).
/// Una beta viene prima della versione stabile con gli stessi numeri.
fn version_key(v: &str) -> (Vec<u64>, Option<Vec<u64>>) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let nums = |s: &str| -> Vec<u64> {
        s.split(['.', '-']).map(|p| p.trim_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0)).collect()
    };
    (nums(core), pre.map(nums))
}

/// `true` se `remote` (es. `v0.3.0`, `0.3.0`, `0.3.0-beta.1`) è più nuova di `current`.
pub fn is_newer(remote: &str, current: &str) -> bool {
    let ((r, rp), (c, cp)) = (version_key(remote), version_key(current));
    for i in 0..r.len().max(c.len()) {
        let (a, b) = (r.get(i).copied().unwrap_or(0), c.get(i).copied().unwrap_or(0));
        if a != b {
            return a > b;
        }
    }
    match (rp, cp) {
        (None, Some(_)) => true,
        (Some(_), None) | (None, None) => false,
        (Some(a), Some(b)) => a > b,
    }
}

/// Release dalla risposta di GitHub, con lo zip di questo sistema (`tag` = "windows" o "mac").
fn parse_release(v: &serde_json::Value, tag: &str) -> Result<Release, String> {
    let name = v["tag_name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        return Err("risposta di GitHub non valida".into());
    }
    let asset = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| {
            let n = a["name"].as_str().unwrap_or("").to_lowercase();
            n.ends_with(".zip") && n.contains(tag)
        })
        .ok_or_else(|| format!("la versione pubblicata non ha lo zip per {}", if tag == "mac" { "Mac" } else { "Windows" }))?;
    let zip_url = asset["browser_download_url"].as_str().unwrap_or("").to_string();
    if !zip_url.starts_with(DOWNLOAD_PREFIX) {
        return Err("lo zip pubblicato non viene dalle Release del progetto".into());
    }
    Ok(Release {
        version: name.trim_start_matches(['v', 'V']).to_string(),
        zip_url,
        size: asset["size"].as_u64().unwrap_or(0),
        page_url: v["html_url"].as_str().unwrap_or("").to_string(),
        // Le righe finali di attribuzione (da "🤖" in poi) non servono a chi aggiorna
        beta: v["prerelease"].as_bool().unwrap_or(false),
        notes: v["body"].as_str().unwrap_or("").replace("\r\n", "\n").split("🤖").next().unwrap_or("").trim().to_string(),
    })
}

/// Ultima versione pubblicata. Senza `beta` solo le stabili ("latest" di GitHub salta le
/// pre-release); con `beta` la più nuova tra tutte, beta comprese.
fn fetch_latest(beta: bool) -> Result<Release, String> {
    let url = if beta {
        format!("https://api.github.com/repos/{REPO}/releases?per_page=20")
    } else {
        format!("https://api.github.com/repos/{REPO}/releases/latest")
    };
    let v = crate::library::get_json(&url).map_err(|e| {
        if e.contains("404") {
            "su GitHub non c'è ancora una versione pubblicata".to_string()
        } else {
            format!("connessione a GitHub non riuscita ({})", e.chars().take(160).collect::<String>())
        }
    })?;
    if beta {
        newest(&v, platform_tag())
    } else {
        parse_release(&v, platform_tag())
    }
}

/// La più nuova di un elenco di release (bozze escluse) che ha lo zip per questo sistema.
fn newest(list: &serde_json::Value, tag: &str) -> Result<Release, String> {
    list.as_array()
        .ok_or("risposta di GitHub non valida")?
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter_map(|r| parse_release(r, tag).ok())
        .reduce(|a, b| if is_newer(&b.version, &a.version) { b } else { a })
        .ok_or_else(|| "su GitHub non c'è ancora una versione pubblicata".to_string())
}

/// Comando senza finestra di console (Windows).
fn quiet(mut c: Command) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

// ---------- impostazioni ----------

/// Preferenze degli aggiornamenti, nella cartella dati dell'utente (`aggiornamenti.txt`).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Verifica su GitHub all'avvio
    pub check_at_start: bool,
    /// Versione per cui l'utente ha scelto «Salta questa versione»
    pub skipped: String,
    /// Propone anche le versioni beta (pre-release)
    pub beta: bool,
    /// Aspetto dell'interfaccia: studio, palco o classico
    pub theme: String,
    /// Qualità della vista 3D e tetto ai fotogrammi (Vista > Prestazioni)
    pub quality: crate::perf::Quality,
    /// Esito dell'ultima prova delle prestazioni (None: mai fatta, si fa al primo avvio)
    pub bench: Option<crate::perf::BenchResult>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            check_at_start: true,
            skipped: String::new(),
            beta: false,
            theme: "studio".into(),
            quality: Default::default(),
            bench: None,
        }
    }
}

fn settings_path() -> PathBuf {
    let fixtures = crate::library::user_dir();
    fixtures.parent().map(Path::to_path_buf).unwrap_or_else(std::env::temp_dir).join("aggiornamenti.txt")
}

impl Settings {
    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "verifica_all_avvio" => s.check_at_start = v.trim() != "0",
                    "versione_saltata" => s.skipped = v.trim().to_string(),
                    "versioni_beta" => s.beta = v.trim() == "1",
                    "tema" => s.theme = v.trim().to_string(),
                    "qualita_3d" => s.quality = crate::perf::Quality::parse(v).unwrap_or_default(),
                    "prova_prestazioni" => s.bench = crate::perf::BenchResult::parse(v),
                    _ => {}
                }
            }
        }
        s
    }
    fn to_text(&self) -> String {
        format!(
            "verifica_all_avvio = {}\nversione_saltata = {}\nversioni_beta = {}\ntema = {}\nqualita_3d = {}\nprova_prestazioni = {}\n",
            u8::from(self.check_at_start),
            self.skipped,
            u8::from(self.beta),
            self.theme,
            self.quality.to_text(),
            self.bench.as_ref().map(|b| b.to_text()).unwrap_or_default()
        )
    }
    pub fn load() -> Self {
        std::fs::read_to_string(settings_path()).map(|t| Self::parse(&t)).unwrap_or_default()
    }
    pub fn save(&self) {
        let p = settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = std::fs::write(&p, self.to_text()) {
            tracing::warn!("Impostazioni aggiornamenti non salvate: {e}");
        }
    }
}

// ---------- download ----------

#[derive(Debug)]
enum DownloadEvent {
    /// Byte ricevuti
    Progress(u64),
    /// Download finito, estrazione in corso
    Extracting,
    /// Pacchetto estratto (cartella con l'exe, o la `Luci3D.app`), o l'errore
    Finished(Result<PathBuf, String>),
}

/// Processo di curl, condiviso con la finestra per «Annulla».
type ChildSlot = Arc<Mutex<Option<Child>>>;

fn download(release: &Release, tx: &Sender<DownloadEvent>, child: &ChildSlot) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(TMP);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join("pacchetto.zip");
    let mut c = Command::new("curl");
    c.args(["-sS", "-L", "--fail", "-A", "Luci3D", "--connect-timeout", "30"]);
    if cfg!(windows) {
        c.arg("--ssl-no-revoke");
    }
    c.arg("-o").arg(&zip).arg(&release.zip_url);
    c.stderr(std::process::Stdio::piped()).stdout(std::process::Stdio::null());
    let process = quiet(c).spawn().map_err(|e| format!("curl non disponibile: {e}"))?;
    *child.lock().unwrap() = Some(process);
    let status = loop {
        std::thread::sleep(Duration::from_millis(150));
        let mut slot = child.lock().unwrap();
        let Some(p) = slot.as_mut() else {
            return Err("annullato".into());
        };
        let _ = tx.send(DownloadEvent::Progress(std::fs::metadata(&zip).map(|m| m.len()).unwrap_or(0)));
        match p.try_wait() {
            Ok(Some(st)) => {
                let mut err = String::new();
                if let Some(mut e) = p.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut e, &mut err);
                }
                slot.take();
                break if st.success() { Ok(()) } else { Err(err) };
            }
            Ok(None) => {}
            Err(e) => break Err(e.to_string()),
        }
    };
    status.map_err(|e| format!("download non riuscito ({})", e.trim().chars().take(160).collect::<String>()))?;
    let _ = tx.send(DownloadEvent::Extracting);
    let out = dir.join("file");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    // macOS: ditto; Windows 10+: tar (legge anche gli zip). Percorsi relativi: niente "C:".
    let mut ex = if cfg!(target_os = "macos") {
        let mut c = Command::new("ditto");
        c.args(["-x", "-k", "pacchetto.zip", "file"]);
        c
    } else {
        let mut c = Command::new("tar");
        c.args(["-xf", "pacchetto.zip", "-C", "file"]);
        c
    };
    ex.current_dir(&dir);
    let st = quiet(ex).output().map_err(|e| format!("estrazione non riuscita: {e}"))?;
    if !st.status.success() {
        return Err(format!("estrazione non riuscita: {}", String::from_utf8_lossy(&st.stderr).trim()));
    }
    find_package(&out).ok_or_else(|| format!("nello zip non c'è {}", if cfg!(target_os = "macos") { APP } else { EXE }))
}

/// Windows: la cartella che contiene l'exe. Mac: la `Luci3D.app`.
fn find_package(root: &Path) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        if root.file_name().is_some_and(|n| n == APP) && root.is_dir() {
            return Some(root.to_path_buf());
        }
    } else if root.join(EXE).is_file() {
        return Some(root.to_path_buf());
    }
    std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find_map(|p| find_package(&p))
}

// ---------- installazione ----------

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Si può scrivere nella cartella (es. no in «Programmi» senza permessi da amministratore).
fn writable(dir: &Path) -> bool {
    let probe = dir.join(".luci3d-prova-scrittura");
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Windows: mette i file nuovi al posto di quelli della cartella `install` (dove sta l'exe in
/// uso). L'exe in uso viene rinominato, non sovrascritto; se qualcosa va storto torna al suo posto.
fn install_into(package: &Path, install: &Path) -> Result<(), String> {
    let exe = install.join(EXE);
    let old = install.join(format!("{EXE}.old"));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("la cartella del programma non si può modificare ({e})"))?;
    if let Err(e) = copy_dir(package, install) {
        let _ = std::fs::remove_file(&exe);
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("copia dei file nuovi non riuscita ({e})"));
    }
    Ok(())
}

/// Mac: la nuova `Luci3D.app` prende il posto di `bundle`; quella in uso diventa `….old`.
/// Se la copia non riesce, l'app di prima torna al suo posto.
fn install_bundle(package: &Path, bundle: &Path) -> Result<(), String> {
    let old = PathBuf::from(format!("{}.old", bundle.display()));
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(bundle, &old).map_err(|e| format!("l'app non si può sostituire ({e})"))?;
    // ditto copia anche tra dischi diversi e conserva firma e permessi
    let ok = Command::new("ditto").arg(package).arg(bundle).status().is_ok_and(|s| s.success());
    if !ok {
        let _ = std::fs::remove_dir_all(bundle);
        let _ = std::fs::rename(&old, bundle);
        return Err("copia della nuova app non riuscita".into());
    }
    Ok(())
}

/// App Mac in uso: `…/Luci3D.app` (l'exe è in `Contents/MacOS`).
fn running_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

/// Installa il pacchetto scaricato e avvia la versione nuova. Ritorna solo l'esito: con `Ok` il
/// programma va chiuso subito.
pub fn install_and_restart(package: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        let bundle = running_bundle().ok_or("il programma non è avviato da Luci3D.app")?;
        let parent = bundle.parent().ok_or("cartella dell'app non trovata")?;
        if !writable(parent) {
            return Err(format!("non si può scrivere in {}", parent.display()));
        }
        install_bundle(package, &bundle)?;
        Command::new("open").arg("-n").arg(&bundle).spawn().map_err(|e| format!("riavvio non riuscito ({e})"))?;
        return Ok(());
    }
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let install = current.parent().ok_or("cartella del programma non trovata")?;
    // Solo dalla cartella dello zip (con la guida accanto), non da quella di compilazione
    if !install.join("guida").is_dir() {
        return Err("il programma non è avviato dalla cartella dello zip".into());
    }
    if !writable(install) {
        return Err(format!("non si può scrivere in {}", install.display()));
    }
    install_into(package, install)?;
    quiet(Command::new(install.join(EXE))).spawn().map_err(|e| format!("riavvio non riuscito ({e})"))?;
    Ok(())
}

/// Cancella la copia della versione precedente lasciata da un aggiornamento.
pub fn cleanup_previous() {
    if cfg!(target_os = "macos") {
        if let Some(b) = running_bundle() {
            let _ = std::fs::remove_dir_all(format!("{}.old", b.display()));
        }
    } else if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        let _ = std::fs::remove_file(dir.join(format!("{EXE}.old")));
    }
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(TMP));
}

// ---------- stato e finestre ----------

struct Download {
    rx: Receiver<DownloadEvent>,
    release: Release,
    child: ChildSlot,
    done: u64,
    extracting: bool,
    /// Ultimi campioni (istante, byte) per la velocità media degli ultimi secondi
    samples: std::collections::VecDeque<(Instant, u64)>,
}

impl Download {
    /// Byte al secondo negli ultimi 3 s.
    fn speed(&self) -> Option<f64> {
        let (first, last) = (self.samples.front()?, self.samples.back()?);
        let seconds = last.0.duration_since(first.0).as_secs_f64();
        (seconds > 0.3).then(|| (last.1 - first.1) as f64 / seconds)
    }
}

/// Cosa la finestra chiede all'applicazione.
pub enum Request {
    /// Installare il pacchetto; con `save_first` salvare prima il progetto
    Install { package: PathBuf, save_first: bool },
}

/// Stato di verifica, download e finestre.
pub struct UpdateState {
    pub settings: Settings,
    check: Option<(Receiver<Result<Release, String>>, bool)>,
    download: Option<Download>,
    /// Versione nuova da proporre (finestra aperta)
    offer: Option<Release>,
    /// Pacchetto pronto, in attesa della scelta sul progetto non salvato
    pending: Option<PathBuf>,
    /// Esito da mostrare (finestra aperta)
    pub message: Option<String>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self { settings: Settings::load(), check: None, download: None, offer: None, pending: None, message: None }
    }
}

/// `12,3 MB`
fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0).replace('.', ",")
}

/// `1 min 20 s`, `45 s`
fn duration_text(seconds: f64) -> String {
    let s = seconds.round().max(1.0) as u64;
    if s >= 60 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
}

impl UpdateState {
    pub fn busy(&self) -> bool {
        self.check.is_some() || self.download.is_some()
    }

    /// Chiede a GitHub l'ultima versione; `manual` mostra anche l'esito se non c'è niente.
    pub fn check(&mut self, manual: bool) {
        if self.busy() {
            return;
        }
        let (tx, rx) = channel();
        let beta = self.settings.beta;
        std::thread::spawn(move || {
            let _ = tx.send(fetch_latest(beta));
        });
        self.check = Some((rx, manual));
        if manual {
            self.message = Some("Verifica in corso…".into());
        }
    }

    fn start_download(&mut self, release: Release) {
        let (tx, rx) = channel();
        let child: ChildSlot = Default::default();
        let (r, slot) = (release.clone(), child.clone());
        std::thread::spawn(move || {
            let result = download(&r, &tx, &slot);
            let _ = tx.send(DownloadEvent::Finished(result));
        });
        self.message = None;
        self.download = Some(Download { rx, release, child, done: 0, extracting: false, samples: Default::default() });
    }

    fn cancel_download(&mut self) {
        if let Some(d) = &self.download {
            if let Some(mut p) = d.child.lock().unwrap().take() {
                let _ = p.kill();
                let _ = p.wait();
            }
        }
    }

    /// Controlla verifica e download in corso; con il pacchetto pronto ritorna la richiesta
    /// d'installazione (subito, o dopo la scelta se il progetto ha modifiche non salvate).
    fn poll(&mut self, ctx: &egui::Context, dirty: bool) -> Option<Request> {
        if let Some((rx, manual)) = &self.check {
            let manual = *manual;
            match rx.try_recv() {
                Ok(result) => {
                    self.check = None;
                    let current = env!("CARGO_PKG_VERSION");
                    match result {
                        Ok(r) if is_newer(&r.version, current) && (manual || r.version != self.settings.skipped) => {
                            self.message = None;
                            self.offer = Some(r);
                        }
                        Ok(_) if manual => self.message = Some(format!("Hai già l'ultima versione ({current}).")),
                        Err(e) if manual => self.message = Some(format!("Verifica non riuscita: {e}.")),
                        Err(e) => tracing::info!("Verifica aggiornamenti: {e}"),
                        Ok(_) => {}
                    }
                }
                Err(_) => ctx.request_repaint_after(Duration::from_millis(200)),
            }
        }
        let mut finished = None;
        if let Some(d) = &mut self.download {
            while let Ok(event) = d.rx.try_recv() {
                match event {
                    DownloadEvent::Progress(done) => {
                        let now = Instant::now();
                        d.done = done;
                        d.samples.push_back((now, done));
                        while d.samples.front().is_some_and(|s| now.duration_since(s.0).as_secs_f64() > 3.0) {
                            d.samples.pop_front();
                        }
                    }
                    DownloadEvent::Extracting => d.extracting = true,
                    DownloadEvent::Finished(result) => finished = Some(result),
                }
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let Some(result) = finished {
            let release = self.download.take().map(|d| d.release);
            match result {
                Ok(package) if dirty => self.pending = Some(package),
                Ok(package) => return Some(Request::Install { package, save_first: false }),
                Err(e) if e == "annullato" => self.message = Some("Aggiornamento annullato.".into()),
                Err(e) => {
                    let v = release.map(|r| r.version).unwrap_or_default();
                    self.message = Some(format!("Aggiornamento a {v} non riuscito: {e}."));
                }
            }
        }
        None
    }

    /// Finestre: versione nuova, download, progetto non salvato, esiti.
    pub fn draw(&mut self, ctx: &egui::Context, dirty: bool) -> Option<Request> {
        let mut request = self.poll(ctx, dirty);
        let current = env!("CARGO_PKG_VERSION");
        if let Some(release) = self.offer.clone() {
            let mut close = false;
            egui::Window::new("Aggiornamento disponibile")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.label(format!(
                        "È disponibile Luci3D {}{} (questa è la {current}).",
                        release.version,
                        if release.beta { ", versione beta di prova" } else { "" }
                    ));
                    if !release.notes.is_empty() {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Novità").strong());
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            ui.label(&release.notes);
                        });
                    }
                    if !release.page_url.is_empty() {
                        ui.hyperlink_to("Pagina della versione", &release.page_url);
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Il programma scarica il pacchetto, sostituisce i suoi file e si riapre.").weak());
                    ui.horizontal(|ui| {
                        if ui.button("Aggiorna adesso").clicked() {
                            self.start_download(release.clone());
                            close = true;
                        }
                        if ui.button("Più tardi").clicked() {
                            close = true;
                        }
                        if ui.button("Salta questa versione").on_hover_text("Non avvisare più per questa versione all'avvio").clicked() {
                            self.settings.skipped = release.version.clone();
                            self.settings.save();
                            close = true;
                        }
                    });
                });
            if close {
                self.offer = None;
            }
        }
        if let Some(d) = &self.download {
            let mut cancel = false;
            egui::Window::new(format!("Aggiornamento a Luci3D {}", d.release.version))
                .id(egui::Id::new("finestra_download"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(380.0);
                    if d.extracting {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Estrazione dei file…");
                        });
                        return;
                    }
                    let total = d.release.size;
                    let fraction = if total > 0 { (d.done as f32 / total as f32).min(1.0) } else { 0.0 };
                    let amount = if total > 0 { format!("{} di {}", megabytes(d.done), megabytes(total)) } else { megabytes(d.done) };
                    ui.add(egui::ProgressBar::new(fraction).text(amount).animate(total == 0));
                    let detail = match d.speed() {
                        Some(s) if s > 0.0 => {
                            let rate = format!("{}/s", megabytes(s as u64));
                            if total > d.done {
                                format!("{rate}  ·  mancano circa {}", duration_text((total - d.done) as f64 / s))
                            } else {
                                rate
                            }
                        }
                        _ if d.done == 0 => "Collegamento a GitHub…".to_string(),
                        _ => "In attesa di dati…".to_string(),
                    };
                    ui.label(egui::RichText::new(detail).weak());
                    if ui.button("Annulla").clicked() {
                        cancel = true;
                    }
                });
            if cancel {
                self.cancel_download();
            }
        }
        if let Some(package) = self.pending.clone() {
            let mut done = false;
            egui::Window::new("Aggiornamento pronto")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("Il progetto ha modifiche non salvate. Il programma si chiude per aggiornarsi.");
                    ui.horizontal(|ui| {
                        if ui.button("Salva e aggiorna").clicked() {
                            request = Some(Request::Install { package: package.clone(), save_first: true });
                            done = true;
                        }
                        if ui.button("Aggiorna senza salvare").clicked() {
                            request = Some(Request::Install { package: package.clone(), save_first: false });
                            done = true;
                        }
                        if ui.button("Annulla").clicked() {
                            self.message = Some("Aggiornamento annullato.".into());
                            done = true;
                        }
                    });
                });
            if done {
                self.pending = None;
            }
        }
        if let Some(message) = self.message.clone() {
            let busy = self.busy();
            let mut open = true;
            egui::Window::new("Aggiornamenti")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if busy {
                            ui.spinner();
                        }
                        ui.label(&message);
                    });
                });
            if !open && !busy {
                self.message = None;
            }
        }
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versioni_confrontate_per_numero() {
        assert!(is_newer("v0.1.2", "0.1.1"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.1"));
        assert!(!is_newer("v0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        // Beta: prima della stabile con gli stessi numeri, dopo la stabile precedente
        assert!(is_newer("0.1.3-beta.1", "0.1.2"));
        assert!(is_newer("0.1.3", "0.1.3-beta.2"));
        assert!(!is_newer("0.1.3-beta.2", "0.1.3"));
        assert!(is_newer("v0.1.3-beta.2", "0.1.3-beta.1"));
        assert!(is_newer("0.1.3-beta.10", "0.1.3-beta.9"));
        assert!(!is_newer("0.1.3-beta.1", "0.1.3-beta.1"));
    }

    #[test]
    fn canale_beta_sceglie_la_piu_nuova() {
        let url = |v: &str| format!("https://github.com/matteo80/luci3d/releases/download/v{v}/Luci3D-v{v}-windows.zip");
        let rel = |v: &str, pre: bool, draft: bool| {
            serde_json::json!({"tag_name": format!("v{v}"), "prerelease": pre, "draft": draft,
                "assets": [{"name": format!("Luci3D-v{v}-windows.zip"), "size": 1, "browser_download_url": url(v)}]})
        };
        let list = serde_json::json!([rel("0.1.2", false, false), rel("0.1.3-beta.1", true, false), rel("0.1.3-beta.2", true, true)]);
        let r = newest(&list, "windows").unwrap();
        assert_eq!(r.version, "0.1.3-beta.1", "la bozza non conta");
        assert!(r.beta);
        let list = serde_json::json!([rel("0.1.3", false, false), rel("0.1.3-beta.1", true, false)]);
        assert_eq!(newest(&list, "windows").unwrap().version, "0.1.3");
    }

    #[test]
    fn sceglie_lo_zip_del_sistema() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"tag_name":"v0.2.0","html_url":"https://github.com/matteo80/luci3d/releases/tag/v0.2.0",
                "body":"- Uno\r\n- Due\r\n\r\n🤖 Generated\r\nhttps://x",
                "assets":[
                  {"name":"Luci3D-v0.2.0-mac.zip","size":100,"browser_download_url":"https://github.com/matteo80/luci3d/releases/download/v0.2.0/Luci3D-v0.2.0-mac.zip"},
                  {"name":"Luci3D-v0.2.0-windows.zip","size":200,"browser_download_url":"https://github.com/matteo80/luci3d/releases/download/v0.2.0/Luci3D-v0.2.0-windows.zip"}]}"#,
        )
        .unwrap();
        let w = parse_release(&v, "windows").unwrap();
        assert_eq!(w.version, "0.2.0");
        assert_eq!(w.size, 200);
        assert!(w.zip_url.ends_with("windows.zip"));
        assert_eq!(w.notes, "- Uno\n- Due");
        assert_eq!(parse_release(&v, "mac").unwrap().size, 100);
        // Zip non delle Release del progetto, o mancante
        let altro: serde_json::Value = serde_json::from_str(
            r#"{"tag_name":"v1","assets":[{"name":"x-windows.zip","browser_download_url":"https://example.com/x-windows.zip"}]}"#,
        )
        .unwrap();
        assert!(parse_release(&altro, "windows").is_err());
        assert!(parse_release(&altro, "mac").is_err());
        assert!(parse_release(&serde_json::json!({}), "windows").is_err());
    }

    #[test]
    fn impostazioni_lette_e_scritte() {
        let s = Settings { check_at_start: false, skipped: "0.2.0".into(), beta: true, theme: "palco".into(), ..Default::default() };
        assert_eq!(Settings::parse(&s.to_text()), s);
        let s = Settings {
            quality: crate::perf::Preset::Bassa.quality(),
            bench: Some(crate::perf::BenchResult { ui_ms: 4.5, r3d_ms: vec![3.0, 2.0, 1.0], choice: crate::perf::Preset::Bassa }),
            ..Default::default()
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        assert_eq!(Settings::parse(""), Settings::default());
        assert!(Settings::default().check_at_start);
    }

    #[test]
    fn misure_leggibili() {
        assert_eq!(megabytes(36_290_000), "34,6 MB");
        assert_eq!(duration_text(45.2), "45 s");
        assert_eq!(duration_text(80.0), "1 min 20 s");
        assert!(writable(&std::env::temp_dir()));
    }

    /// I file nuovi prendono il posto dei vecchi, l'exe in uso resta come `.old`; se la copia
    /// non riesce l'exe torna al suo posto.
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn installa_e_tiene_l_exe_vecchio() {
        let base = std::env::temp_dir().join("luci3d_test_aggiornamento");
        let _ = std::fs::remove_dir_all(&base);
        let (package, install) = (base.join("pacchetto").join("Luci3D"), base.join("installato"));
        std::fs::create_dir_all(package.join("guida")).unwrap();
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(package.join(EXE), "nuovo").unwrap();
        std::fs::write(package.join("guida").join("a.html"), "guida").unwrap();
        std::fs::write(install.join(EXE), "vecchio").unwrap();
        std::fs::write(install.join("mio.luci3d"), "resta").unwrap();

        assert_eq!(find_package(&base.join("pacchetto")), Some(package.clone()));
        install_into(&package, &install).unwrap();
        assert_eq!(std::fs::read_to_string(install.join(EXE)).unwrap(), "nuovo");
        assert_eq!(std::fs::read_to_string(install.join(format!("{EXE}.old"))).unwrap(), "vecchio");
        assert_eq!(std::fs::read_to_string(install.join("guida").join("a.html")).unwrap(), "guida");
        assert!(install.join("mio.luci3d").exists(), "gli altri file restano");

        // Pacchetto sparito a metà: l'exe in uso torna com'era
        std::fs::write(install.join(EXE), "in uso").unwrap();
        assert!(install_into(&base.join("non-c-e"), &install).is_err());
        assert_eq!(std::fs::read_to_string(install.join(EXE)).unwrap(), "in uso");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Verifica vera su GitHub (rete): `cargo test verifica_github -- --ignored --nocapture`;
    /// con `LUCI3D_SCARICA=1` scarica ed estrae anche lo zip.
    #[test]
    #[ignore]
    fn verifica_github() {
        let release = fetch_latest(std::env::var("LUCI3D_BETA").is_ok());
        println!("{release:?}");
        if let (Ok(r), true) = (&release, std::env::var("LUCI3D_SCARICA").is_ok()) {
            let (tx, rx) = channel();
            let result = download(r, &tx, &Default::default());
            let events: Vec<DownloadEvent> = rx.try_iter().collect();
            println!("{} eventi, ultimi {:?}", events.len(), &events[events.len().saturating_sub(2)..]);
            println!("pacchetto: {result:?}");
            assert!(result.is_ok());
        }
    }
}
