// Luci3D Player - firmware per ESP32 (DevKitC / ESP32-WROOM-32)
//
// Prende il posto della centralina DMX: riceve dal B.Beat le note MIDI (le stesse del file
// esportato da Luci3D) e manda alle luci il DMX delle scene caricate da Luci3D via USB.
// Funziona anche come interfaccia USB -> DMX: mentre si programma, Luci3D manda i fotogrammi
// e le luci vere seguono l'anteprima.
//
// Arduino IDE: scheda "ESP32 Dev Module" (pacchetto esp32 di Espressif, versione 2.x o 3.x).
// Schema partizioni: uno con spazio per i file, es. "Default 4MB with spiffs" (LittleFS lo usa).
// Nessuna libreria esterna.
//
// COLLEGAMENTI (vedi la guida per lo schema):
//   GPIO17 (TX DMX)  -> DI del modulo RS485 a 3,3 V (MAX3485 / SP3485)
//   GPIO4            -> DE e RE del modulo (alto = trasmette)
//   modulo A / B     -> XLR pin 3 (+) / pin 2 (-), GND -> pin 1
//   GPIO16 (RX MIDI) <- 6N138 pin 6 (pull-up 1 kΩ a 3,3 V); 6N138 pin 8 a 5 V, pin 5 a GND;
//                       DIN pin 4 -> 220 Ω -> 6N138 pin 2, DIN pin 5 -> pin 3, 1N4148 tra pin 3 (anodo) e 2
//   GPIO18 (MIDI THRU, facoltativo) -> 10 Ω -> pin 5 della DIN THRU; 3,3 V -> 33 Ω -> pin 4
//   GPIO0  = tasto BOOT della scheda: blackout / ripresa
//   GPIO2  = LED della scheda: lampo a ogni nota MIDI; lampeggio lento = scene da caricare
//
// PROTOCOLLO E FILE: vedi src/export/player.rs in Luci3D (show.bin versione 1).

#include <Arduino.h>
#include <FS.h>
#include <LittleFS.h>
#include <vector>

// ---------- piedini ----------
const int PIN_DMX_TX = 17;
const int PIN_DMX_RX_UNUSED = 25;  // non collegato: evita i piedini 9/10 della flash
const int PIN_DMX_DE = 4;
const int PIN_MIDI_RX = 16;
const int PIN_MIDI_THRU = 18;
const int PIN_BUTTON = 0;
const int PIN_LED = 2;

const char *SHOW_PATH = "/show.bin";
const char *TMP_PATH = "/show.tmp";
const char *FW_VERSION = "1";
const uint32_t USB_BAUD = 921600;
const uint16_t MAX_CH = 512;
const uint32_t LIVE_TIMEOUT_MS = 2000;
const size_t HEADER_LEN = 13 + 128 * 3;
const uint16_t NO_SCENE = 0xFFFF;

// ---------- show caricato ----------
struct Chase {
  uint16_t stepX100;  // durata del passo in centesimi di quarto
  std::vector<uint16_t> steps;
};
struct Show {
  bool ok = false;
  uint16_t channels = 0;
  uint8_t midiChannel = 1;  // 1-16
  uint16_t bpmX10 = 1200;
  uint16_t nScenes = 0;
  uint8_t kind[128];
  uint16_t idx[128];
  uint32_t sceneOffset = HEADER_LEN;
  std::vector<Chase> chases;
} show;
File showFile;

// ---------- uscita DMX (condivisa con il task che trasmette) ----------
uint8_t dmxOut[MAX_CH];
portMUX_TYPE dmxMux = portMUX_INITIALIZER_UNLOCKED;

// ---------- motore ----------
uint8_t fromBuf[MAX_CH], toBuf[MAX_CH], curBuf[MAX_CH];
uint32_t fadeStart = 0, fadeMs = 0;
int chaseActive = -1;
uint32_t chaseStepStart = 0;
uint16_t chaseStep = 0;
uint16_t bpmX10 = 1200;
uint8_t pendingFadeTenths = 0;
uint8_t bpmHi = 0;
bool blackoutHeld = false;
uint32_t liveUntil = 0;
uint32_t ledOffAt = 0;

// ---------- DMX ----------

// Trasmette un pacchetto: break (byte 0 a 83333 baud = 108 µs basso + 24 µs alto),
// poi start code e 512 canali a 250000 baud 8N2. Circa 40 pacchetti al secondo.
void dmxTask(void *) {
  static uint8_t frame[MAX_CH + 1];
  for (;;) {
    portENTER_CRITICAL(&dmxMux);
    memcpy(frame + 1, dmxOut, MAX_CH);
    portEXIT_CRITICAL(&dmxMux);
    frame[0] = 0;
    Serial1.flush();
    Serial1.updateBaudRate(83333);
    Serial1.write((uint8_t)0);
    Serial1.flush();
    Serial1.updateBaudRate(250000);
    Serial1.write(frame, sizeof(frame));
    Serial1.flush();
    vTaskDelay(1);
  }
}

void publish(const uint8_t *v) {
  portENTER_CRITICAL(&dmxMux);
  memcpy(dmxOut, v, MAX_CH);
  portEXIT_CRITICAL(&dmxMux);
}

// ---------- show.bin ----------

uint16_t rd16(File &f) {
  uint8_t b[2] = {0, 0};
  f.read(b, 2);
  return b[0] | (b[1] << 8);
}

// Controlla file e somma; con ok carica intestazione, tabella e chase
bool loadShow(const char *path, Show &s) {
  File f = LittleFS.open(path, "r");
  if (!f) return false;
  size_t len = f.size();
  if (len < HEADER_LEN + 2) { f.close(); return false; }
  // Somma di controllo
  uint16_t sum = 0;
  uint8_t buf[256];
  size_t left = len - 2;
  while (left > 0) {
    size_t n = f.read(buf, min(left, sizeof(buf)));
    if (n == 0) { f.close(); return false; }
    for (size_t i = 0; i < n; i++) sum += buf[i];
    left -= n;
  }
  if (rd16(f) != sum) { f.close(); return false; }
  f.seek(0);
  uint8_t h[13];
  f.read(h, 13);
  if (memcmp(h, "L3DS", 4) != 0 || h[4] != 1) { f.close(); return false; }
  Show n;
  n.channels = min<uint16_t>(h[5] | (h[6] << 8), MAX_CH);
  n.midiChannel = h[7];
  n.bpmX10 = h[8] | (h[9] << 8);
  n.nScenes = h[10] | (h[11] << 8);
  uint8_t nChases = h[12];
  for (int i = 0; i < 128; i++) {
    uint8_t t[3];
    f.read(t, 3);
    n.kind[i] = t[0];
    n.idx[i] = t[1] | (t[2] << 8);
  }
  n.sceneOffset = HEADER_LEN;
  uint32_t chaseOffset = HEADER_LEN + (uint32_t)n.nScenes * (h[5] | (h[6] << 8));
  f.seek(chaseOffset);
  for (int c = 0; c < nChases; c++) {
    Chase ch;
    ch.stepX100 = rd16(f);
    uint8_t ns = 0;
    f.read(&ns, 1);
    for (int k = 0; k < ns; k++) ch.steps.push_back(rd16(f));
    n.chases.push_back(ch);
  }
  bool good = (size_t)f.position() == len - 2;
  f.close();
  if (!good) return false;
  n.ok = true;
  s = n;
  return true;
}

void openShow() {
  if (showFile) showFile.close();
  show.ok = false;
  if (loadShow(SHOW_PATH, show)) {
    showFile = LittleFS.open(SHOW_PATH, "r");
    bpmX10 = show.bpmX10;
  }
}

// Valori di una scena (indice nel file); NO_SCENE o errore = tutto a zero
void readScene(uint16_t i, uint8_t *out) {
  memset(out, 0, MAX_CH);
  if (!show.ok || i == NO_SCENE || i >= show.nScenes || !showFile) return;
  showFile.seek(show.sceneOffset + (uint32_t)i * show.channels);
  showFile.read(out, show.channels);
}

// ---------- motore: note, dissolvenze, chase ----------

void startFade(const uint8_t *target, uint32_t ms) {
  memcpy(fromBuf, curBuf, MAX_CH);
  memcpy(toBuf, target, MAX_CH);
  fadeStart = millis();
  fadeMs = ms;
}

uint32_t chaseStepMs() {
  if (chaseActive < 0) return 0;
  uint32_t ms = (uint32_t)show.chases[chaseActive].stepX100 * 600000UL / ((uint32_t)max<uint16_t>(bpmX10, 10) * 100UL);
  return max<uint32_t>(ms, 20);
}

void handleNote(uint8_t note) {
  if (!show.ok || note > 127) return;
  uint8_t kind = show.kind[note];
  if (kind == 0) return;
  uint32_t fade = (uint32_t)pendingFadeTenths * 100;
  pendingFadeTenths = 0;
  static uint8_t target[MAX_CH];
  chaseActive = -1;
  if (kind == 1) {
    readScene(show.idx[note], target);
  } else if (kind == 2 && show.idx[note] < show.chases.size() && !show.chases[show.idx[note]].steps.empty()) {
    chaseActive = show.idx[note];
    chaseStep = 0;
    chaseStepStart = millis();
    readScene(show.chases[chaseActive].steps[0], target);
  } else {
    memset(target, 0, MAX_CH);  // blackout
  }
  startFade(target, fade);
  digitalWrite(PIN_LED, HIGH);
  ledOffAt = millis() + 60;
}

void doBlackout() {
  static uint8_t zero[MAX_CH];
  memset(zero, 0, MAX_CH);
  chaseActive = -1;
  startFade(zero, 0);
}

// Calcola curBuf (dissolvenza in corso, passo del chase) e lo pubblica
void engine() {
  uint32_t now = millis();
  if (chaseActive >= 0) {
    uint32_t step = chaseStepMs();
    if (now - chaseStepStart >= step) {
      chaseStepStart += step;
      if (now - chaseStepStart > step) chaseStepStart = now;  // recupero dopo una pausa lunga
      Chase &c = show.chases[chaseActive];
      chaseStep = (chaseStep + 1) % c.steps.size();
      static uint8_t target[MAX_CH];
      readScene(c.steps[chaseStep], target);
      startFade(target, 0);
    }
  }
  if (fadeMs == 0 || now - fadeStart >= fadeMs) {
    memcpy(curBuf, toBuf, MAX_CH);
  } else {
    uint32_t k = ((now - fadeStart) << 10) / fadeMs;  // 0..1024
    for (int i = 0; i < MAX_CH; i++) {
      int a = fromBuf[i], b = toBuf[i];
      curBuf[i] = a + (((b - a) * (int)k) >> 10);
    }
  }
  if ((int32_t)(liveUntil - now) > 0) return;  // Luci3D manda i fotogrammi dal vivo
  if (blackoutHeld) {
    static uint8_t zero[MAX_CH];
    publish(zero);
  } else {
    publish(curBuf);
  }
}

// ---------- MIDI ----------

uint8_t midiStatus = 0, midiData[2], midiCount = 0;

void midiByte(uint8_t b) {
  Serial2.write(b);  // MIDI THRU
  if (b >= 0xF8) return;  // tempo reale (clock, start, stop): non interrompe il running status
  if (b & 0x80) {
    midiStatus = (b < 0xF0) ? b : 0;
    midiCount = 0;
    return;
  }
  if (midiStatus == 0) return;
  midiData[midiCount++] = b;
  uint8_t type = midiStatus & 0xF0;
  uint8_t ch = (midiStatus & 0x0F) + 1;
  uint8_t need = (type == 0xC0 || type == 0xD0) ? 1 : 2;
  if (midiCount < need) return;
  midiCount = 0;
  if (!show.ok || ch != show.midiChannel) return;
  if (type == 0x90 && midiData[1] > 0) {
    handleNote(midiData[0]);
  } else if (type == 0xB0) {
    if (midiData[0] == 20) bpmHi = midiData[1];
    else if (midiData[0] == 21) bpmX10 = max<uint16_t>((bpmHi << 7) | midiData[1], 10);
    else if (midiData[0] == 22) pendingFadeTenths = midiData[1];
  }
}

// ---------- USB ----------

uint8_t rx[1100];
size_t rxLen = 0;
File upFile;
uint32_t upExpected = 0, upReceived = 0;

void sendPacket(uint8_t type, const uint8_t *d, size_t n) {
  uint8_t h[5] = {0xA5, 0x5A, type, (uint8_t)(n & 0xFF), (uint8_t)(n >> 8)};
  uint8_t sum = 0;
  for (size_t i = 0; i < n; i++) sum += d[i];
  Serial.write(h, 5);
  if (n) Serial.write(d, n);
  Serial.write(sum);
}

void reply(uint8_t type, uint8_t status) { sendPacket(type, &status, 1); }

void handlePacket(uint8_t type, const uint8_t *d, size_t n) {
  switch (type) {
    case 0x01: {  // INFO
      char s[96];
      int len = snprintf(s, sizeof(s), "Luci3D Player %s canali=%u scene=%u", FW_VERSION,
                         show.ok ? show.channels : 0, show.ok ? show.nScenes : 0);
      sendPacket(0x81, (const uint8_t *)s, len);
      break;
    }
    case 0x02: {  // FRAME dal vivo
      static uint8_t f[MAX_CH];
      memset(f, 0, MAX_CH);
      memcpy(f, d, min<size_t>(n, MAX_CH));
      publish(f);
      liveUntil = millis() + LIVE_TIMEOUT_MS;
      break;
    }
    case 0x03: {  // inizio caricamento
      if (n < 4) { reply(0x83, 1); break; }
      upExpected = d[0] | (d[1] << 8) | (d[2] << 16) | ((uint32_t)d[3] << 24);
      upReceived = 0;
      if (upFile) upFile.close();
      LittleFS.remove(TMP_PATH);
      size_t freeBytes = LittleFS.totalBytes() - LittleFS.usedBytes();
      size_t current = LittleFS.exists(SHOW_PATH) ? LittleFS.open(SHOW_PATH, "r").size() : 0;
      if (upExpected + 4096 > freeBytes + current) { reply(0x83, 2); break; }
      upFile = LittleFS.open(TMP_PATH, "w");
      reply(0x83, upFile ? 0 : 1);
      break;
    }
    case 0x04: {  // pezzo del file
      bool ok = upFile && upReceived + n <= upExpected && upFile.write(d, n) == n;
      if (ok) upReceived += n;
      reply(0x84, ok ? 0 : 1);
      break;
    }
    case 0x05: {  // fine caricamento
      if (upFile) upFile.close();
      Show test;
      if (upReceived != upExpected || !loadShow(TMP_PATH, test)) {
        LittleFS.remove(TMP_PATH);
        reply(0x85, 1);
        break;
      }
      if (showFile) showFile.close();
      LittleFS.remove(SHOW_PATH);
      LittleFS.rename(TMP_PATH, SHOW_PATH);
      openShow();
      doBlackout();
      reply(0x85, show.ok ? 0 : 1);
      break;
    }
    case 0x06:  // prova nota
      if (n >= 1) {
        liveUntil = 0;
        handleNote(d[0]);
      }
      break;
    case 0x07:  // blackout
      liveUntil = 0;
      doBlackout();
      break;
  }
}

// Pacchetto: A5 5A tipo len_lo len_hi dati... somma8
void usbBytes() {
  while (Serial.available()) {
    uint8_t b = Serial.read();
    if (rxLen == 0 && b != 0xA5) continue;
    if (rxLen == 1 && b != 0x5A) { rxLen = (b == 0xA5) ? 1 : 0; continue; }
    rx[rxLen++] = b;
    if (rxLen >= 5) {
      size_t n = rx[3] | (rx[4] << 8);
      if (n > sizeof(rx) - 6) { rxLen = 0; continue; }
      if (rxLen == 6 + n) {
        uint8_t sum = 0;
        for (size_t i = 0; i < n; i++) sum += rx[5 + i];
        if (sum == rx[5 + n]) handlePacket(rx[2], rx + 5, n);
        rxLen = 0;
      }
    }
  }
}

// ---------- avvio e ciclo ----------

void setup() {
  pinMode(PIN_LED, OUTPUT);
  pinMode(PIN_BUTTON, INPUT_PULLUP);
  pinMode(PIN_DMX_DE, OUTPUT);
  digitalWrite(PIN_DMX_DE, HIGH);  // il modulo RS485 trasmette sempre

  Serial.setRxBufferSize(4096);
  Serial.begin(USB_BAUD);
  Serial1.begin(250000, SERIAL_8N2, PIN_DMX_RX_UNUSED, PIN_DMX_TX);
  Serial2.begin(31250, SERIAL_8N1, PIN_MIDI_RX, PIN_MIDI_THRU);

  memset(dmxOut, 0, sizeof(dmxOut));
  memset(curBuf, 0, sizeof(curBuf));
  memset(toBuf, 0, sizeof(toBuf));
  if (!LittleFS.begin(true)) {
    // Memoria non utilizzabile: il Player funziona solo come uscita USB dal vivo
  }
  openShow();
  xTaskCreatePinnedToCore(dmxTask, "dmx", 4096, nullptr, 2, nullptr, 0);
}

void loop() {
  usbBytes();
  while (Serial2.available()) midiByte(Serial2.read());

  // Tasto BOOT: blackout / ripresa
  static bool lastBtn = true;
  static uint32_t btnAt = 0;
  bool btn = digitalRead(PIN_BUTTON);
  if (btn != lastBtn && millis() - btnAt > 50) {
    btnAt = millis();
    lastBtn = btn;
    if (!btn) blackoutHeld = !blackoutHeld;
  }

  engine();
  if (ledOffAt && (int32_t)(millis() - ledOffAt) >= 0) {
    digitalWrite(PIN_LED, LOW);
    ledOffAt = 0;
  }
  // LED che lampeggia lento: nessun show.bin valido (scene ancora da caricare)
  if (!show.ok && !ledOffAt) digitalWrite(PIN_LED, (millis() / 500) % 2);
}
