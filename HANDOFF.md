# Riepilogo di fine sessione
Data: 02/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, ultimo commit del lavoro 8870ed7; repo pubblico github.com/matteo80/luci3d)
Dove eravamo: Luci3D (Rust, egui/wgpu) programma offline luci e fumo a tempo con la base ed esporta un MIDI per il B.Beat, che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192). Stabile v0.1.2, beta v0.1.3-beta.1 (con Luci3D Player ESP32). Questa sessione: solo spiegazioni e decisioni, nessuna modifica al codice. PRIORITÀ ATTUALE: la centralina 192W; il Player ESP32 è rimandato (l'utente non ha ancora l'hardware, potrà costruirlo e provarlo con una sola luce, una sua testa Lixada).
Decisioni prese:
- Software nostro, non QLC+. Mappa MIDI: nota = base + (banco−1)×8 + (scena−1); base 0 di default, da verificare col "MIDI di prova" (forse 36). Niente editing audio, niente auto-BPM.
- Timeline: una sola corsia di richiami (ogni richiamo = scena intera, 192 canali), nessuna riga per luce. Con la 192W i cambi sono istantanei (la dissolvenza c'è solo dal fader Fade Time della centralina); il campo dissolvenza per richiamo vale solo per il Player (CC 22). Movimenti teste = scene con Pan/Tilt diversi, chase, canale Speed della testa, programmi interni.
- Via MIDI la 192W richiama soltanto; le scene si programmano coi fader (aiuti: Scheda di programmazione HTML, cattura Arduino).
- Player, futuro (deciso, non prioritario): un file di scene per brano salvato sul Player col NOME del brano; codice numerico nascosto assegnato da Luci3D al primo caricamento via USB (stesso nome = stesso codice, altrimenti primo libero, mai rinumerato), salvato nel progetto; il MIDI del brano inizia con Program Change (+ Bank Select oltre 128) = codice, solo se il destinatario include il Player (file per la 192W identico). Gestione sempre da Luci3D. Strada SysEx scartata per ora (il manuale B.Beat pag. 11 dice che trasmette i SysEx dei MIDI file, ma limiti non provati). Possibile microSD in futuro, non necessaria.
- Aggiornamento automatico da GitHub con canale beta (pre-release "x.y.z-beta.N"); versione unica in Cargo.toml. Mac dell'amico: MacBook Pro 2013, Catalina; build su GitHub Actions (macos-15-intel).
Cosa è stato fatto: questa sessione un video dimostrativo (timeline, dissolvenza, teste) mandato al telefono, non salvato nel repo. In precedenza: 27 test passano (Windows e runner Mac); Art-Net provato con un ricevitore UDP; logica firmware provata sul PC (firmware/luci3d_player/test). NON provato: firmware compilato per ESP32 e su hardware; app e aggiornamento su un Mac vero; sketch Arduino di cattura; MIDI su B.Beat e centralina; reazione della 192W a CC e Program Change; comportamento del blackout (forse resta attivo come interruttore).
Da non rifare o non cambiare: non toccare la cattura Arduino (firmware/luci3d_cattura_dmx, src/capture.rs). Scaricare arduino-cli/core ESP32 solo col permesso dell'utente. Automazione del desktop dell'utente (clic simulati per video): solo cercando la finestra per titolo e controllando il primo piano prima di ogni clic (la prima volta i clic erano finiti nell'app Claude). I 2 video della guida mostrano ancora il trasporto in alto.
File chiave: src/app.rs (interfaccia, editor scene, timeline bar, menu Dispositivo), src/ui/timeline.rs, src/model/mod.rs (Cue.fade_s, Destination, dmx_at_faded), src/model/console.rs (mappa MIDI), src/export/midi.rs, src/export/player.rs (show.bin, CC 20–22, USB), firmware/luci3d_player/luci3d_player.ino, guida/Guida-Luci3D.html (sez. 12 componenti Player), pubblica-release.sh, note-release/.
Prossimo step:
1. Centralina: l'utente carica il "MIDI di prova" sul B.Beat e riferisce: nota base (0 o 36) e se dopo il blackout la scena successiva riaccende le luci; correggere di conseguenza.
2. Esito della prova dell'amico sul Mac (v0.1.2) e correzioni.
3. Elenco luci dell'utente → modelli .qxf (teste Lixada: prova del fader 3).
4. Più avanti, con l'hardware: compilare e provare il firmware Player con una luce, poi la gestione più brani per nome descritta sopra.
Per pubblicare: versione in Cargo.toml, note in note-release/v<versione>.md, commit e push, poi ./pubblica-release.sh.

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
