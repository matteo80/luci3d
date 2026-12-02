# Riepilogo di fine sessione
Data: 02/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, ultimo commit del lavoro 9226c6c; repo pubblico github.com/matteo80/luci3d)
Dove eravamo: Luci3D (Rust, egui/wgpu) programma offline luci e fumo a tempo con la base ed esporta un MIDI per il B.Beat, che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192). Stabile v0.1.2; ultima beta v0.1.3-beta.4 pubblicata (la beta.3 non esiste: fermata prima di pubblicare). PRIORITÀ: la centralina 192W; l'utente prova l'hardware domenica 06/12/2026.
Decisioni prese:
- Software nostro, non QLC+. Mappa MIDI: nota = base + (banco−1)×8 + (scena−1); base 0 o 36 da verificare (ora anche con la scansione automatica). Niente editing audio, niente auto-BPM.
- Timeline a una corsia di richiami; con la 192W cambi istantanei (dissolvenza solo per il Player). Via MIDI la 192W richiama soltanto.
- Cattura/scansione: resta Arduino Uno + shield DMX sul DMX OUT, MIDI dal PC con un'interfaccia USB-MIDI (no shield MIDI, no Mega). Le shield DMX e MIDI usano entrambe D0/D1, cioè la stessa seriale dell'USB.
- Player (futuro, non prioritario): ESP32 formato Uno (Wemos D1 R32) + proto shield con MAX3485 a 3,3 V e 6N138 (le shield da 5 V no con l'ESP32). Gestione brani per nome con codice nascosto e Program Change, come deciso nelle sessioni precedenti.
- Grafica: 5 temi in Vista > Tema (Studio predefinito, Palco, Oceano, Club, Classico = aspetto originale), scelta salvata nelle impostazioni (chiave "tema" in aggiornamenti.txt). Niente tema chiaro: diversi colori sono fissati nel codice.
- Guida e video NON vanno rifatti per la grafica nuova ("il concetto non cambia"). Nella guida il pannello compare ancora come "Scansione automatica (USB-MIDI → centralina)"; nell'app ora è "(USB-MIDI)".
Cosa è stato fatto (questa sessione):
- Scansione automatica (src/scan.rs, midir): manda la nota di ogni scena, aspetta 3 letture DMX uguali (minimo 250 ms, massimo 4 s), salva; ricerca della base (note 0–7 poi 36–43); "Richiama B·S sulla centralina"; ripristino delle scene di prima. 5 test con centralina simulata OK. NON provata su hardware.
- Guida sez. 11 + video 3 (animazione illustrativa, generata con Python/PIL + ffmpeg; lo script era nello scratchpad, non nel repo).
- Tema (src/ui/theme.rs): Inter (assets/fonts, OFL; licenza copiata negli zip da pubblica-release.sh, mac.yml, compila-mac.sh), icone Phosphor in una famiglia "icons" separata (messe prima di Inter cancellano il testo), riquadri, sezioni.
- Screenshot di sviluppo senza clic sul desktop: LUCI3D_SCREENSHOT=file.png LUCI3D_TEMA=studio LUCI3D_POS=11 target/debug/luci3d.exe esempi/demo.luci3d. Il PNG si salva dopo 150 fotogrammi e l'app si chiude.
- 32 test passano; release beta.2 e beta.4 con zip Windows e Mac.
Da non rifare o non cambiare: non toccare la cattura Arduino (firmware/luci3d_cattura_dmx, src/capture.rs). Non modificare codice/versione mentre gira pubblica-release.sh (compila dalla stessa cartella). Il carattere classico non ha la freccia →: non usarla nei testi dell'interfaccia. arduino-cli/core ESP32 solo col permesso dell'utente. app.rs ha fine riga CRLF.
File chiave: src/scan.rs, src/ui/theme.rs, src/app.rs (pannelli, scan_ui/scan_step, menu Vista, screenshot_step/save_png), src/ui/timeline.rs, src/update.rs (Settings), src/model/console.rs (mappa MIDI), guida/Guida-Luci3D.html, pubblica-release.sh, note-release/.
Prossimo step:
1. Esito della prova di domenica: stato dell'Arduino, se "Richiama B·S" cambia la scena, cosa trova la ricerca della base, se il blackout resta attivo. Correggere di conseguenza.
2. Esito della prova dell'amico sul Mac e correzioni.
3. Elenco luci dell'utente → modelli .qxf (teste Lixada).
4. Più avanti: Player su ESP32 D1 R32 (mappare i GPIO sulla scheda acquistata).
Per pubblicare: versione in Cargo.toml, note in note-release/v<versione>.md, commit e push, poi ./pubblica-release.sh.

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
