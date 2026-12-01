# Riepilogo di fine sessione
Data: 01/12/2026

Continuo un lavoro iniziato in un'altra chat. Ecco il punto della situazione:

Cartella: D:\Progetti AI\dmx (git, branch main, ultimo commit 97dbfca, repo pubblico github.com/matteo80/luci3d, release v0.1.1)
Dove eravamo: Luci3D (Rust, egui/wgpu) serve a programmare offline luci e fumo a tempo con la base ed esportare un MIDI per il B.Beat (M-Live), che dal vivo richiama le scene della centralina "DMX Wireless 192W" (layout DMX Operator 192: 12 Scanner × 16 ch, 30 banchi × 8 scene, 6 chase). La v0.1.0 è pubblicata con l'app Mac e lo zip Windows; si aspetta la prova dell'amico sul suo Mac.
Decisioni prese:
- Software nostro, non QLC+: QLC+ non esporta MIDI e vuole un'interfaccia USB-DMX.
- Via MIDI la centralina richiama solo scene, chase e blackout: le scene restano programmate sulla centralina e il programma ne tiene una copia per l'anteprima.
- Mappa MIDI: nota = base + (banco−1)×8 + (scena−1). Gli appunti dell'utente confermano il passo di un semitono; la base è 0 di default, da verificare col "MIDI di prova" (forse 36).
- Libreria luci: QLC+ (1.781 modelli, Apache) e Open Fixture Library (656, MIT) inclusi in fixtures/. Gli aggiornamenti si scaricano con il curl di sistema nella cartella utente, così sul Mac non si tocca la firma dell'app.
- Cattura delle scene: Arduino Uno + shield DMX keyestudio (sketch in firmware/).
- L'Arduino ibrido MIDI→DMX è solo un'idea: l'utente ha chiesto di non prepararlo.
- Rilevamento BPM automatico: l'utente ha detto che non è prioritario; non investirci altro tempo.
- Mac dell'amico: MacBook Pro 13" 2013, Catalina 10.15.8, Intel HD 4000. Build su GitHub Actions (macos-15-intel), con versione minima 10.15 verificata.
Cosa è stato fatto:
- Funzioni: timeline con audio e BPM, editor scene, vista 3D e 2D (supporto americana/asta/pavimento), import .qxf con ricerca nella libreria e aggiornamenti, export MIDI tipo 0/1, MIDI di prova, scheda HTML, cattura Arduino, guida HTML con 12 foto annotate e 2 video (guida/video).
- Verifiche: 15 test passano su Windows e sul runner Mac; test di rete delle librerie riuscito.
- NON provato: l'app su un Mac vero, lo sketch Arduino (non compilato: manca l'IDE Arduino su questo PC), il MIDI su B.Beat e centralina vera.
Da non rifare o non cambiare: niente lavoro sull'auto-BPM; non preparare l'ibrido Arduino MIDI→DMX; gli script del tutorial e dei video sono nella scratchpad temporanea, quindi potrebbero non esserci più.
File chiave: src/app.rs (interfaccia), src/model/ (dati, console.rs per la mappa MIDI, qlc.rs per l'import), src/view3d/, src/export/midi.rs, src/library.rs (aggiornamento librerie), src/capture.rs + firmware/luci3d_cattura_dmx (Arduino), .github/workflows/mac.yml (build Mac), guida/Guida-Luci3D.html, dist/ (zip delle release, ignorato da git).
Prossimo step:
1. Raccogliere l'esito della prova dell'amico sul Mac e correggere gli eventuali errori (con foto o log del Terminale).
2. L'utente manderà l'elenco completo delle luci: abbinare ogni luce al modello .qxf giusto (per le teste Lixada fare la prova del fader 3: "RGBW LED Mini Moving Head" oppure "Mini Wash RGBW").
3. Verificare la nota base col MIDI di prova sul B.Beat.
4. Provare la cattura delle scene con Arduino.

Leggi i file chiave che ti servono e poi prosegui dal prossimo step.
