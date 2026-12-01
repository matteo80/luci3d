# Luci3D

Programmazione **offline** di luci e fumo per la centralina DMX 192 W.
Si lavora su una timeline a battute, sopra l'audio del brano, con l'anteprima del palco.
Il risultato è un **file MIDI** che il B.Beat riproduce insieme alla base: dalla sua MIDI OUT
richiama le scene memorizzate sulla centralina.

## Come funziona
1. **Scene.** Sulla centralina si programmano le scene coi fader (PROGRAM 3 s, banco/scena…).
   In Luci3D si copiano gli stessi valori nel pannello di sinistra: tasto Scanner 1–12, fader 1–16.
   Si può anche fare il contrario, cioè programmarle qui e riportarle sulla centralina con
   *File > Scheda di programmazione*, da stampare.
2. **Palco.** Schede *3D* (trascina per ruotare, tasto destro per spostare, rotella per lo zoom,
   camere Pubblico/Dall'alto/Lato/Regia, cursore *Foschia*), *Vista frontale* e *Pianta*
   (nelle viste 2D le luci si spostano trascinandole).
3. **Luci.** Nel pannello di destra si aggiungono le luci col loro indirizzo DMX
   (di solito una per tasto Scanner: 1, 17, 33…) e si spostano trascinandole sul palco.
   Per i modelli reali: **Cerca modello nella libreria…** (2.437 modelli di QLC+ e Open Fixture Library,
   inclusi offline, con **Controlla aggiornamenti** / **Aggiorna** da internet)
   legge i canali esatti e i valori (es. dimmer 8–134, strobo 135–239). Vedi `fixtures/LEGGIMI.txt`.
4. **Brano.** *File > Carica audio*: in un progetto nuovo BPM e battuta 1 si rilevano da soli
   (oppure tasto **Auto**). Se il valore è il doppio o la metà si usano **×2** / **÷2**; a mano: campo BPM o **Tap**.
   Per spostare la battuta 1: pausa sul primo battere e tasto **Qui**.
5. **Richiami.** Si clicca sulla corsia dei cue per inserire la scena selezionata.
   In alternativa, mentre il brano suona, si premono i tasti **1–8** (scene del banco), **B** (blackout) o **Invio**.
6. **Esportazione.** *File > Esporta MIDI (tipo 0)* genera il .mid da caricare nel progetto del B.Beat.
   Il tick 0 del MIDI coincide con l'inizio dell'audio.

Scorciatoie: Spazio play/pausa · Canc elimina il cue · frecce sx/dx lo spostano · Ctrl+S salva ·
tasto destro su un cue lo elimina · Ctrl+rotella zoom.

## Mappa MIDI (da verificare una volta)
Ogni scena è un semitono dopo la precedente: nota = base + (banco−1)×8 + (scena−1),
come risulta dagli appunti (B1·S1 = "1 DO", B2·S1 = "1 SOL#", B4·S1 = "3 DO").
Chase 1–6 = note 120–125, blackout = 126. **Base predefinita: nota 0**, cioè la mappa standard
di queste centraline. Si cambia in *Profilo centralina e mappa MIDI* (pannello di destra).

Per verificarla: *File > MIDI di prova* → caricarlo sul B.Beat → B1·S1 a battuta 1, B1·S2 a battuta 2…
Se le scene non corrispondono, si corregge la base (es. 36 se la tastiera Alesis era all'ottava standard).

## Compilare
- Windows: `cargo build --release` → `target\release\luci3d.exe`
- Mac (offline): MacBook Pro Retina 13" 2013, macOS 10.15.8: compatibile (la 3D usa Metal, Intel HD 4000).
  `sh compila-mac.sh` (usa `vendor.tar.gz`; servono Rust e `xcode-select --install`).
  Se si aggiungono librerie, rigenerare il pacchetto con `prepara-vendor.cmd`.

Esempio: `esempi/demo.luci3d` (click a 120 BPM, 4 PAR, testa mobile, fumo).

## Leggere le scene già salvate nella centralina
La centralina non ha uscita dati né Wi-Fi: la "W" indica il trasmettitore **DMX senza fili a 2,4 GHz**
verso i ricevitori delle luci. Strade possibili:
1. **A mano** (subito): si richiama ogni scena e si ricopiano i fader nel pannello Scene.
2. **Con Arduino Uno + shield DMX keyestudio** (fatto): sketch in `firmware/luci3d_cattura_dmx`.
   - Caricare lo sketch con il ponticello **EN tolto**; poi ponticelli: EN, Slave, TX-io, RX-uart
     (da verificare sulla scheda).
   - Cavo DMX: uscita DMX della centralina → XLR d'ingresso della shield. Arduino via USB al computer.
   - In Luci3D, pannello Scene > *Cattura dalla centralina*: scegli la porta, **Collega**.
     Il palco mostra in tempo reale cosa esce dalla centralina. Richiami una scena sulla centralina,
     poi **Cattura** (tasto C): i 192 valori finiscono nella scena e si passa alla successiva.
3. **MIDI dump**: alcune centraline di questa famiglia inviano la memoria in SysEx. Da verificare sul
   manuale; se la nostra lo fa, il dump si registra dalla MIDI OUT della centralina.
