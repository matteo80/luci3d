# Riepilogo di fine sessione
Data: 05/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, ultimo commit del lavoro 7b6f92c, già pushato; repo pubblico github.com/matteo80/luci3d)
Dove eravamo: Luci3D (Rust, egui/wgpu) programma offline luci e fumo a tempo con la base ed esporta un MIDI per il B.Beat, che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192). Stabile v0.1.2. Ultima beta v0.1.3-beta.9 pubblicata (pre-release, zip Windows 20 MB e Mac 28 MB verificati con gh release view). La beta.3 non esiste. PRIORITÀ: la centralina 192W; l'utente prova l'hardware domenica 06/12/2026.
Decisioni prese:
- Software nostro, non QLC+. Mappa MIDI: nota = base + (banco−1)×8 + (scena−1). Niente editing audio, niente auto-BPM.
- Cattura/scansione: Arduino Uno + shield DMX sul DMX OUT, MIDI dal PC con interfaccia USB-MIDI. Player futuro su ESP32 Wemos D1 R32 + proto shield (MAX3485 a 3,3 V, 6N138).
- 5 temi (Vista > Tema, Studio predefinito); colonna sinistra solo Richiami + Scena; cattura e scansione nella finestra del menu Centralina.
- Guida e video NON si rifanno per grafica/layout; per funzioni nuove bastano paragrafi brevi. L'utente vuole anteprime (screenshot) prima delle release grafiche.
- Vsync spento (AutoNoVsync, latenza 1). Tetto fotogrammi ora da Settings.quality.fps (sleep all'inizio di update()).
- Prestazioni (src/perf.rs): livelli Alta (100%, MSAA 4, 60 fps, dettaglio 28), Media (75%, 4, 40, 20), Bassa (60%, 1, 30, 12). Prova automatica al primo avvio (sceglie il livello più alto entro BUDGET = 20% di un core), salvata nelle impostazioni (qualita_3d, prova_prestazioni). Finestra Vista > Prestazioni con cursori, misuratore, "Esegui la prova".
Cosa è stato fatto (beta.9): perf.rs + finestra Prestazioni + prova al primo avvio; forma d'onda timeline in cache (WaveKey); corretto test prova_completa (40 test OK); corretti accenti in doppia codifica ("QualitÃ") in app.rs/update.rs/timeline.rs; paragrafo "Prestazioni: se il computer scalda" nella guida (sezione 9); note in note-release/v0.1.3-beta.9.md. CPU sul PC (demo, Alta): ferma 0%, Play 26% (beta.8: 30%). NON verificati: finestrella della prova al primo avvio (lo screenshot la salta), aspetto del 3D a Media/Bassa, Mac, portatile dell'utente.
Da non rifare o non cambiare: non toccare la cattura Arduino (firmware/luci3d_cattura_dmx, src/capture.rs). Non modificare codice/versione mentre gira pubblica-release.sh. Niente freccia → nei testi dell'interfaccia. arduino-cli/core ESP32 solo col permesso dell'utente. app.rs, main.rs, view3d/mod.rs, perf.rs e la guida hanno fine riga CRLF; scrivere sempre in UTF-8 (ieri sera gli accenti si sono rovinati: controllare con grep 'Ã'). NON interrogare a ripetizione l'API anonima di GitHub; usare gh autenticato. La cartella foto/ (video personali) è in .gitignore: mai pubblicarla. Il file impostazioni reale dell'utente non va toccato per le prove: usare LUCI3D_NO_PROVA=1.
File chiave: src/perf.rs (Quality, Preset, Bench, choose, BUDGET), src/app.rs (update(), bench_step, perf_window, transport_ui, timeline_panel, send_now, midi_play_step, scan_ui), src/view3d/mod.rs e scene.rs, src/update.rs (Settings), src/ui/timeline.rs, guida/Guida-Luci3D.html, pubblica-release.sh, note-release/.
Misurare la CPU: avviare target/release/luci3d.exe esempi/demo.luci3d da PowerShell con LUCI3D_NO_PROVA=1, confrontare TotalProcessorTime su 10 s; Play con SendKeys(' ') dopo AppActivate. Schermate: LUCI3D_SCREENSHOT=file.png LUCI3D_TEMA=studio LUCI3D_POS=11 [LUCI3D_PRESTAZIONI=1] [LUCI3D_CENTRALINA=1] [LUCI3D_MIDI=file.mid].
Prossimo step:
1. Esito della prova di domenica 06/12: scansione e base trovata, "Manda alla centralina", Play sulla centralina, blackout. Correggere di conseguenza.
2. Sentire se portatile e Mac dell'amico scaldano meno con la beta.9. Se scalda ancora (richiesta dell'utente: "riduci qualche altra cosa"): livello Bassa più basso (es. 3D 50%, 24 fps, fasci più semplici), risoluzione 3D ridotta su Retina, 3D a meno fps dell'interfaccia. Provare e mostrare screenshot prima di pubblicare.
3. File MIDI reale del B.Beat da provare con Importa MIDI; elenco luci → modelli .qxf; più avanti Player su ESP32.
Per pubblicare: versione in Cargo.toml, note in note-release/v<versione>.md, commit e push, poi ./pubblica-release.sh (in background).

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
