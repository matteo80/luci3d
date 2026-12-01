# Riepilogo di fine sessione
Data: 02/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, ultimo commit del lavoro 8870ed7; repo pubblico github.com/matteo80/luci3d)
Dove eravamo: Luci3D (Rust, egui/wgpu) programma offline luci e fumo a tempo con la base ed esporta un MIDI per il B.Beat, che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192). Stabile pubblicata: v0.1.2. Beta pubblicata: v0.1.3-beta.1 (pre-release) con il "Luci3D Player" ESP32. Si aspetta la prova dell'amico sul Mac.
Decisioni prese:
- Software nostro, non QLC+ (QLC+ non esporta MIDI). Mappa MIDI: nota = base + (banco−1)×8 + (scena−1); base 0 di default, da verificare col "MIDI di prova" (forse 36). Canale MIDI sopra la timeline.
- Niente editing dell'audio: l'audio è solo riferimento, la base la suona il B.Beat.
- Luci3D Player = ESP32 fai-da-te che sostituisce la centralina (MIDI dal B.Beat → DMX via cavo), scene caricate da Luci3D via USB (show.bin). Il programma deve funzionare con 192W, Player o entrambi (menu Dispositivo); con la sola 192W il MIDI resta identico. Con il Player il MIDI aggiunge CC 20/21 (BPM×10) e CC 22 (dissolvenza in decimi di s). Firmware senza librerie esterne (esp_dmx ha problemi coi core recenti): DMX su UART con break a 83333 baud.
- Aggiornamento automatico da GitHub (src/update.rs, schema di Dima3D ma con curl, Windows e Mac). Canale beta: versioni "x.y.z-beta.N" pubblicate come pre-release; le ricevono solo gli utenti con "Ricevi anche le versioni beta" (menu Aiuto). Gli zip devono contenere "windows"/"mac" nel nome.
- Versione unica in Cargo.toml (menu Aiuto, nome zip, Info.plist con i soli numeri).
- Mac dell'amico: MacBook Pro 2013, Catalina 10.15.8; build su GitHub Actions (macos-15-intel).
Cosa è stato fatto:
- Questa sessione: repo pubblico; niente console su Windows; icona; trasporto stile DAW in basso, barra di scorrimento e Adatta; aggiornamento automatico (provato su Windows: 0.1.0 → 0.1.1 con riavvio); Player (destinatario, dissolvenze, profilo 512 canali, show.bin, uscite Art-Net e USB, firmware, guida sez. 12 con schema); canale beta; script pubblica-release.sh (usato per v0.1.3-beta.1).
- Verifiche: 27 test passano (Windows e runner Mac); Art-Net provato dall'app con un ricevitore UDP; logica del firmware provata sul PC con Arduino/LittleFS finti (firmware/luci3d_player/test, MSVC): tutto ok; canali stabile/beta verificati su GitHub (stabile → 0.1.2, beta → 0.1.3-beta.1).
- NON provato: firmware compilato per ESP32 e su hardware vero; app e aggiornamento su un Mac vero; sketch Arduino di cattura; MIDI su B.Beat e centralina; reazione della 192W ai CC 20–22.
Da non rifare o non cambiare: non toccare la cattura Arduino (firmware/luci3d_cattura_dmx, src/capture.rs; nemmeno la frase con "→" nel suo pannello senza chiedere); niente auto-BPM; niente editing audio. Lo scaricamento di arduino-cli/core ESP32 è stato bloccato dai permessi: chiedere all'utente prima di riprovare. I 2 video della guida mostrano ancora il trasporto in alto.
File chiave: src/app.rs (interfaccia, trasporto, menu Dispositivo), src/ui/timeline.rs, src/update.rs, src/model/ (mod.rs Destination/dissolvenze, console.rs mappa MIDI e profilo Player), src/export/midi.rs, src/export/player.rs (show.bin e protocollo USB), src/output.rs (Art-Net, PlayerLink), firmware/luci3d_player/ (+ test/), pubblica-release.sh, note-release/, packaging/, .github/workflows/mac.yml, guida/Guida-Luci3D.html.
Prossimo step:
1. Raccogliere l'esito della prova dell'amico sul Mac (v0.1.2) e correggere gli errori.
2. Player: compilare il firmware per ESP32 (IDE Arduino dell'utente, o arduino-cli con permesso) e provarlo con l'hardware; poi rilasciare una stabile.
3. Elenco luci dell'utente → modelli .qxf (teste Lixada: prova del fader 3).
4. Verificare la nota base col MIDI di prova sul B.Beat; provare la cattura Arduino. Facoltativi: rifare i video, anteprima "come la vede la 192W", MIDI Clock, ENTTEC USB Pro.
Per pubblicare: versione in Cargo.toml, note in note-release/v<versione>.md, commit e push, poi ./pubblica-release.sh.

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
