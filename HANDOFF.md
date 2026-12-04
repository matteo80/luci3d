# Riepilogo di fine sessione
Data: 04/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, ultimo commit del lavoro e930198, già pushato; repo pubblico github.com/matteo80/luci3d)
Dove eravamo: Luci3D (Rust, egui/wgpu) programma offline luci e fumo a tempo con la base ed esporta un MIDI per il B.Beat, che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192). Stabile v0.1.2. La v0.1.3-beta.8 era IN PUBBLICAZIONE a fine sessione (pubblica-release.sh lanciato, arrivato a test/compilazione Windows): verificare con `gh release view v0.1.3-beta.8 -R matteo80/luci3d` che esista con i due zip; se manca, gli zip sono in dist/ e basta rifare gh release create. La beta.3 non esiste. PRIORITÀ: la centralina 192W; l'utente prova l'hardware domenica 06/12/2026.
Decisioni prese:
- Software nostro, non QLC+. Mappa MIDI: nota = base + (banco−1)×8 + (scena−1). Niente editing audio, niente auto-BPM.
- Cattura/scansione: Arduino Uno + shield DMX sul DMX OUT, MIDI dal PC con interfaccia USB-MIDI. Player futuro su ESP32 Wemos D1 R32 + proto shield (MAX3485 a 3,3 V, 6N138).
- 5 temi (Vista > Tema, Studio predefinito); colonna sinistra solo Richiami + Scena; cattura e scansione nella finestra del menu Centralina.
- Guida e video NON si rifanno per grafica/layout; per funzioni nuove bastano paragrafi brevi. L'utente vuole anteprime (screenshot) prima delle release grafiche.
- Vsync spento (richiesta utente, come Dima3D): AutoNoVsync, latenza 1. Tetto fotogrammi: FRAME = 16 ms (60 fps) in app.rs, applicato con sleep all'inizio di update() (frame_start), perché request_repaint_after da solo non bastava: durante il Play le animazioni egui portavano a ~310 fps.
Cosa è stato fatto (questa sessione, beta.8):
- Utente e amico (Mac) segnalavano CPU alta/calore. Misurato sul PC (release, demo, vista 3D): da ferma 98% di un core, in Play 99%. Dopo: ferma 0-1%, Play 30%.
- Cause corrette: da ferma la vista 3D si animava sempre se c'era una macchina del fumo; ora solo se fog > 0.01 o strobo acceso (calcolato dal dmx corrente). Renderer3D (src/view3d/mod.rs, campo `last`) salta il disegno GPU se uniform e vertici sono identici.
- Incluse nella beta.8 le modifiche UI rimaste in sospeso: barra di trasporto dentro il pannello timeline (transport_ui), colonna Luci con ScrollArea::both e combo preset che si restringe.
- 36 test OK, schermata controllata (3D corretto). NON verificato su Mac né sul portatile dell'utente; trascinamento finestre col tetto 60 fps non verificato.
Da non rifare o non cambiare: non toccare la cattura Arduino (firmware/luci3d_cattura_dmx, src/capture.rs). Non modificare codice/versione mentre gira pubblica-release.sh. Niente freccia → nei testi dell'interfaccia. arduino-cli/core ESP32 solo col permesso dell'utente. app.rs, main.rs, view3d/mod.rs e la guida hanno fine riga CRLF (modifiche via script Python che le conservano). NON interrogare a ripetizione l'API anonima di GitHub (60 richieste/ora condivise con la linea dell'utente); usare gh autenticato. La cartella foto/ (video personali) è in .gitignore: mai pubblicarla.
File chiave: src/app.rs (FRAME, update(), pannelli, transport_ui, timeline_panel, send_now, midi_play_step, scan_ui/scan_step), src/view3d/mod.rs e scene.rs (rendering 3D), src/history.rs, src/midi_import.rs, src/scan.rs, src/model/mod.rs, src/model/console.rs, src/main.rs (opzioni wgpu), guida/Guida-Luci3D.html, pubblica-release.sh, note-release/.
Misurare la CPU: avviare target/release/luci3d.exe esempi/demo.luci3d da PowerShell e confrontare TotalProcessorTime su 10 s; Play con SendKeys(' ') dopo AppActivate. Schermate: LUCI3D_SCREENSHOT=file.png LUCI3D_TEMA=studio LUCI3D_POS=11 [LUCI3D_CENTRALINA=1] [LUCI3D_MIDI=file.mid] [LUCI3D_USCITA_MIDI=1].
Prossimo step:
1. Verificare che la release v0.1.3-beta.8 sia uscita con zip Windows e Mac.
2. Sentire se sul portatile e sul Mac dell'amico scalda meno; se il Mac scalda ancora, ridurre la risoluzione del 3D su Retina (MSAA 4x a 2x pixel).
3. Esito della prova di domenica 06/12: scansione e base trovata, "Manda alla centralina", Play sulla centralina, blackout. Correggere di conseguenza.
4. File MIDI reale del B.Beat da provare con Importa MIDI; elenco luci → modelli .qxf; più avanti Player su ESP32.
Per pubblicare: versione in Cargo.toml, note in note-release/v<versione>.md, commit e push, poi ./pubblica-release.sh (in background).

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
