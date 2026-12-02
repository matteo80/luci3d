# Riepilogo di fine sessione
Data: 02/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, ultimo commit del lavoro d4655eb, già pushato; repo pubblico github.com/matteo80/luci3d)
Dove eravamo: Luci3D (Rust, egui/wgpu) programma offline luci e fumo a tempo con la base ed esporta un MIDI per il B.Beat, che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192). Stabile v0.1.2; ultima beta v0.1.3-beta.7 pubblicata (zip Windows e Mac verificati). La beta.3 non esiste. PRIORITÀ: la centralina 192W; l'utente prova l'hardware domenica 06/12/2026.
Decisioni prese:
- Software nostro, non QLC+. Mappa MIDI: nota = base + (banco−1)×8 + (scena−1). Niente editing audio, niente auto-BPM.
- Cattura/scansione: Arduino Uno + shield DMX sul DMX OUT, MIDI dal PC con interfaccia USB-MIDI. Player futuro su ESP32 Wemos D1 R32 + proto shield (MAX3485 a 3,3 V, 6N138).
- 5 temi (Vista > Tema, Studio predefinito); colonna sinistra solo Richiami + Scena; cattura e scansione nella finestra del menu Centralina.
- Guida e video NON si rifanno per grafica/layout; per funzioni nuove bastano paragrafi brevi nella guida. L'utente vuole anteprime (screenshot) prima delle release grafiche.
- Vsync spento come su Dima3D (richiesta utente): PresentMode::AutoNoVsync, latenza 1, ridisegno continuo limitato a ~120 fps (costante FRAME in app.rs).
Cosa è stato fatto (questa sessione):
- Prova dell'utente (video, Mac con beta vecchia): "Richiama B1·S2" mandava nota 1 e la scena cambiava, primo indizio di base 0 (non confermato). Il Play non pilotava le luci perché allora non mandava MIDI; il palco 3D era buio perché le scene del progetto non avevano valori.
- beta.6: Annulla/Ripeti (src/history.rs, copie del progetto registrate a gesto finito; frecce in alto, Ctrl+Z/Ctrl+Y). File > Importa MIDI (src/midi_import.rs + ConsoleProfile::trigger_for): canale, base 0/36, tempo e marker dal file. "Play sulla centralina" (Project::cue_to_send, midi_play_step). Guida: tre paragrafi.
- beta.7: vsync spento; tasto "Manda alla centralina" nel riquadro Richiami (send_now), visibile con l'uscita MIDI collegata.
- 36 test OK. Importazione e Annulla verificati nell'app con un MIDI finto; invio MIDI su hardware NON provato; effetto del vsync spento NON verificato dall'utente.
- GitHub era in guasto parziale: l'elenco delle release ritardava (beta.6 e beta.7 comparse in ritardo). La beta.6 è stata cancellata e ricreata con gli stessi zip.
Da non rifare o non cambiare: non toccare la cattura Arduino (firmware/luci3d_cattura_dmx, src/capture.rs). Non modificare codice/versione mentre gira pubblica-release.sh. Niente freccia → nei testi dell'interfaccia. arduino-cli/core ESP32 solo col permesso dell'utente. app.rs, main.rs e la guida hanno fine riga CRLF (le modifiche passano da script Python che le conservano). NON interrogare a ripetizione l'API anonima di GitHub: 60 richieste l'ora condivise con la linea dell'utente (ho bloccato il suo controllo aggiornamenti per un'ora); usare gh autenticato. La cartella foto/ (video personali) è in .gitignore: mai pubblicarla.
File chiave: src/app.rs (pannelli, undo_redo, open_midi/midi_window, send_now, midi_play_step, scan_ui/scan_step, console_window), src/history.rs, src/midi_import.rs, src/scan.rs (MidiOut, scansione), src/model/mod.rs (cue_to_send), src/model/console.rs (note_for/trigger_for), src/main.rs (opzioni wgpu), src/ui/theme.rs, src/update.rs, guida/Guida-Luci3D.html, pubblica-release.sh, note-release/.
Variabili per le schermate di sviluppo: LUCI3D_SCREENSHOT=file.png LUCI3D_TEMA=studio LUCI3D_POS=11 [LUCI3D_CENTRALINA=1] [LUCI3D_MIDI=file.mid] [LUCI3D_USCITA_MIDI=1] target/debug/luci3d.exe esempi/demo.luci3d
Prossimo step:
1. Sentire se con la beta.7 il trascinamento delle finestre va bene (era su Windows o Mac? non chiarito).
2. Il file MIDI reale del B.Beat che l'utente metterà nella cartella: provarlo con Importa MIDI (canale, base, note fuori mappa).
3. Esito della prova di domenica 06/12: scansione e base trovata, "Manda alla centralina", Play sulla centralina, blackout. Correggere di conseguenza.
4. Esito sul Mac dell'amico (aggiornare alla beta.7), elenco luci → modelli .qxf, più avanti Player su ESP32.
Per pubblicare: versione in Cargo.toml, note in note-release/v<versione>.md, commit e push, poi ./pubblica-release.sh (in background; se fallisce il caricamento, gli zip restano in dist/ e basta rifare gh release create).

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
