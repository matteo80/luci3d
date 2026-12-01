# Riepilogo di fine sessione
Data: 01/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, repo pubblico github.com/matteo80/luci3d, ultima release v0.1.2)
Dove eravamo: Luci3D (Rust, egui/wgpu) serve a programmare offline luci e fumo a tempo con la base ed esportare un MIDI per il B.Beat (M-Live), che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192: 12 Scanner × 16 ch, 30 banchi × 8 scene, 6 chase). La v0.1.2 è pubblicata con l'app Mac e lo zip Windows; si aspetta la prova dell'amico sul suo Mac.
Decisioni prese:
- Software nostro, non QLC+: QLC+ non esporta MIDI e vuole un'interfaccia USB-DMX.
- Via MIDI la centralina richiama solo scene, chase e blackout: le scene restano programmate sulla centralina e il programma ne tiene una copia per l'anteprima.
- Mappa MIDI: nota = base + (banco−1)×8 + (scena−1). La base è 0 di default, da verificare col "MIDI di prova" (forse 36). Il canale MIDI si sceglie sopra la timeline o nel pannello Profilo.
- Libreria luci: QLC+ e Open Fixture Library inclusi in fixtures/, aggiornabili con il curl di sistema nella cartella utente.
- Cattura delle scene: Arduino Uno + shield DMX keyestudio (firmware/luci3d_cattura_dmx). NON va toccata.
- Niente editing dell'audio: l'audio è solo riferimento, la base la suona il B.Beat.
- Dispositivo live: l'utente vuole un "Luci3D Player" fai-da-te con ESP32 (MIDI dal B.Beat → DMX via cavo alle luci), con le scene caricate da Luci3D via USB. Il programma deve funzionare sia con la centralina 192W sia con il Player. Piano in C:\Users\matte\.claude\plans\soft-gathering-teapot-of-403d737b-eca1-446a-93a0-26ed528aaa2a.md (Parte B, fasi B0–B4).
- Rilevamento BPM automatico: non prioritario.
- Mac dell'amico: MacBook Pro 13" 2013, Catalina 10.15.8. Build su GitHub Actions (macos-15-intel), minimo 10.15.
- Versione: unica fonte Cargo.toml (menu Aiuto, Info.plist via PlistBuddy, nome zip). Icona generata da packaging/icona/genera.py.
- Release: si pubblicano con ./pubblica-release.sh (versione da Cargo.toml; con "-beta.N" diventa pre-release, la ricevono solo gli utenti con "Ricevi anche le versioni beta"; note in note-release/v<versione>.md). Zip Windows costruito dallo script in dist/ (cartella Luci3D/ con exe, LEGGIMI, guida, esempi, firmware, fixtures); zip Mac = artifact del workflow. Gli asset devono contenere "windows"/"mac" nel nome: l'aggiornamento automatico li sceglie così.
Cosa è stato fatto:
- Funzioni: timeline con audio e BPM, editor scene, vista 3D e 2D, import .qxf con libreria, export MIDI, MIDI di prova, scheda HTML, cattura Arduino, guida HTML con foto e 2 video.
- Questa sessione: repo pubblico; niente console su Windows (v0.1.1); icona e versione; trasporto stile DAW in basso, barra di scorrimento e Adatta nella timeline, canale MIDI sopra la timeline; aggiornamento automatico da GitHub (src/update.rs, ripreso da Dima3D ma con curl, Windows e Mac) (v0.1.2).
- Luci3D Player (parte B, fasi B0–B1 + firmware): destinatario (menu Dispositivo), dissolvenza per cue, profilo 512 canali, show.bin (src/export/player.rs), uscite dal vivo Art-Net e Player USB (src/output.rs), firmware ESP32 in firmware/luci3d_player (senza librerie), guida sezione 12 con schema. Art-Net provato dall'app con un ricevitore UDP; logica del firmware provata sul PC (firmware/luci3d_player/test, compilare con MSVC: vedi prova.cpp).
- Verifiche: 26 test passano su Windows e sul runner Mac; aggiornamento provato su Windows (copia 0.1.0 → v0.1.1 pubblicata, riavvio automatico).
- NON provato: il firmware su un ESP32 vero (non compilato per ESP32: lo scaricamento di arduino-cli è stato bloccato dai permessi, va chiesto all'utente), l'app e l'aggiornamento su un Mac vero, lo sketch Arduino, il MIDI su B.Beat e centralina vera. I 2 video della guida mostrano ancora il trasporto in alto.
File chiave: src/app.rs (interfaccia e trasporto), src/ui/timeline.rs, src/update.rs, src/model/ (console.rs mappa MIDI), src/export/midi.rs, src/library.rs, src/capture.rs, .github/workflows/mac.yml, guida/Guida-Luci3D.html, dist/.
Prossimo step:
1. Raccogliere l'esito della prova dell'amico sul Mac (v0.1.2) e correggere gli eventuali errori.
2. Player: compilare il firmware per ESP32 (Arduino IDE o arduino-cli, con il permesso dell'utente) e provarlo con l'hardware; poi pubblicare una release con le funzioni del Player.
3. Elenco luci dell'utente → modelli .qxf (teste Lixada: prova del fader 3).
4. Verificare la nota base col MIDI di prova sul B.Beat; provare la cattura Arduino.

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
