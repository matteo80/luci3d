// Prova della logica del firmware sul PC, con Arduino e LittleFS finti (Arduino.h, LittleFS.h).
// Non prova l'hardware (DMX elettrico, MIDI, USB), ma tutto il resto: protocollo USB,
// caricamento e controllo di show.bin, note MIDI, BPM e dissolvenze via CC, chase, modo dal vivo.
//
// Windows (MSVC), dalla cartella firmware/luci3d_player/test:
//   cl /nologo /EHsc /std:c++17 /I. prova.cpp /Fe:prova.exe
//   prova.exe show.bin        (show.bin creato da: LUCI3D_SHOW_OUT=... cargo test scrivi_show_di_prova -- --ignored)

#include "Arduino.h"
uint32_t g_millis = 1000;
HardwareSerial Serial, Serial1, Serial2;
#include "LittleFS.h"
LittleFSClass LittleFS;

#include "../luci3d_player.ino"

#include <fstream>
#include <iterator>

static int failures = 0;
#define CHECK(cond)                                                     \
  do {                                                                  \
    if (!(cond)) {                                                      \
      printf("FALLITO riga %d: %s\n", __LINE__, #cond);                 \
      failures++;                                                       \
    }                                                                   \
  } while (0)

std::vector<uint8_t> packet(uint8_t type, const std::vector<uint8_t> &d) {
  std::vector<uint8_t> v = {0xA5, 0x5A, type, (uint8_t)(d.size() & 0xFF), (uint8_t)(d.size() >> 8)};
  uint8_t sum = 0;
  for (auto b : d) { v.push_back(b); sum += b; }
  v.push_back(sum);
  return v;
}

// Manda un pacchetto via "USB", fa girare il firmware, ritorna le risposte (tipo, primo byte)
std::vector<std::pair<uint8_t, std::vector<uint8_t>>> usb(uint8_t type, const std::vector<uint8_t> &d) {
  auto p = packet(type, d);
  Serial.in.insert(Serial.in.end(), p.begin(), p.end());
  Serial.out.clear();
  loop();
  std::vector<std::pair<uint8_t, std::vector<uint8_t>>> r;
  auto &o = Serial.out;
  size_t i = 0;
  while (i + 6 <= o.size()) {
    size_t n = o[i + 3] | (o[i + 4] << 8);
    r.push_back({o[i + 2], std::vector<uint8_t>(o.begin() + i + 5, o.begin() + i + 5 + n)});
    i += 6 + n;
  }
  return r;
}

void midi(std::vector<uint8_t> bytes) {
  Serial2.in.insert(Serial2.in.end(), bytes.begin(), bytes.end());
  loop();
}

void run(uint32_t ms) {
  for (uint32_t t = 0; t < ms; t += 5) {
    g_millis += 5;
    loop();
  }
}

int main(int argc, char **argv) {
  if (argc < 2) { printf("uso: prova show.bin\n"); return 2; }
  std::ifstream f(argv[1], std::ios::binary);
  std::vector<uint8_t> showBin((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
  CHECK(showBin.size() > HEADER_LEN);

  setup();
  CHECK(!show.ok);
  CHECK(Serial.baud == 921600 && Serial2.baud == 31250);

  // INFO senza scene
  auto r = usb(0x01, {});
  CHECK(r.size() == 1 && r[0].first == 0x81);
  printf("INFO: %.*s\n", (int)r[0].second.size(), (const char *)r[0].second.data());

  // Caricamento: inizio, pezzi da 1024, fine
  uint32_t len = showBin.size();
  r = usb(0x03, {(uint8_t)len, (uint8_t)(len >> 8), (uint8_t)(len >> 16), (uint8_t)(len >> 24)});
  CHECK(r.size() == 1 && r[0].first == 0x83 && r[0].second[0] == 0);
  for (size_t i = 0; i < len; i += 1024) {
    std::vector<uint8_t> chunk(showBin.begin() + i, showBin.begin() + min<size_t>(i + 1024, len));
    r = usb(0x04, chunk);
    CHECK(r.size() == 1 && r[0].first == 0x84 && r[0].second[0] == 0);
  }
  r = usb(0x05, {});
  CHECK(r.size() == 1 && r[0].first == 0x85 && r[0].second[0] == 0);
  CHECK(show.ok && show.channels == 512 && show.midiChannel == 3 && show.nScenes == 2);
  r = usb(0x01, {});
  printf("INFO: %.*s\n", (int)r[0].second.size(), (const char *)r[0].second.data());

  // File rovinato: rifiutato, restano le scene di prima
  {
    auto bad = showBin;
    bad[HEADER_LEN] ^= 1;
    uint32_t n = bad.size();
    usb(0x03, {(uint8_t)n, (uint8_t)(n >> 8), (uint8_t)(n >> 16), (uint8_t)(n >> 24)});
    for (size_t i = 0; i < n; i += 1024)
      usb(0x04, std::vector<uint8_t>(bad.begin() + i, bad.begin() + min<size_t>(i + 1024, n)));
    r = usb(0x05, {});
    CHECK(r.size() == 1 && r[0].second[0] == 1);
    CHECK(show.ok && show.nScenes == 2);
  }

  // Nota sul canale sbagliato (1): ignorata
  midi({0x90, 0, 100});
  run(10);
  CHECK(dmxOut[0] == 0);
  // B1·S1 = nota 0 sul canale 3
  midi({0x92, 0, 100});
  run(10);
  CHECK(dmxOut[0] == 255);
  // Dissolvenza di 1 s (CC 22 = 10) verso B2·S3 = nota 10, con running status
  midi({0xB2, 22, 10, 0x92, 10, 100});
  run(500);
  printf("a meta' dissolvenza: %d (atteso circa 177)\n", dmxOut[0]);
  CHECK(dmxOut[0] > 165 && dmxOut[0] < 190);
  run(600);
  CHECK(dmxOut[0] == 100 && dmxOut[511] == 7);
  // La dissolvenza vale solo per una nota
  midi({0x92, 0, 100});
  run(10);
  CHECK(dmxOut[0] == 255);
  // Nota off e velocity 0: ignorate
  midi({0x82, 10, 0, 0x92, 10, 0});
  run(10);
  CHECK(dmxOut[0] == 255);

  // Chase 2 = nota 121: passo di 1 quarto. A 120 BPM = 500 ms; BPM 60 via CC 20/21 (600 = 4*128+88)
  midi({0x92, 121, 100});
  run(10);
  CHECK(dmxOut[0] == 255);
  run(500);
  CHECK(dmxOut[0] == 100);
  run(500);
  CHECK(dmxOut[0] == 255);
  midi({0xB2, 20, 4, 0xB2, 21, 88});
  CHECK(bpmX10 == 600);
  run(600);
  CHECK(dmxOut[0] == 255);  // a 60 BPM il passo dura 1 s
  run(500);
  CHECK(dmxOut[0] == 100);

  // Blackout = nota 126; tempo reale (clock F8) in mezzo non disturba
  midi({0x92, 0xF8, 126, 100});
  run(10);
  CHECK(dmxOut[0] == 0);
  CHECK(chaseActive == -1);

  // MIDI THRU: tutto quello che entra esce
  CHECK(!Serial2.out.empty() && Serial2.out.back() == 100);

  // Dal vivo: il fotogramma va subito in uscita; dopo 2 s torna a seguire il MIDI
  std::vector<uint8_t> frame(512, 0);
  frame[0] = 42;
  frame[300] = 9;
  usb(0x02, frame);
  CHECK(dmxOut[0] == 42 && dmxOut[300] == 9);
  midi({0x92, 0, 100});
  run(100);
  CHECK(dmxOut[0] == 42);  // il MIDI non scavalca il modo dal vivo
  run(2000);
  CHECK(dmxOut[0] == 255);

  // Prova nota e blackout da USB
  usb(0x06, {10});
  run(10);
  CHECK(dmxOut[0] == 100);
  usb(0x07, {});
  run(10);
  CHECK(dmxOut[0] == 0);

  // Pacchetto con somma sbagliata: ignorato
  auto bad = packet(0x06, {0});
  bad.back() ^= 0xFF;
  Serial.in.insert(Serial.in.end(), bad.begin(), bad.end());
  run(10);
  CHECK(dmxOut[0] == 0);

  // Riavvio: le scene restano in memoria
  setup();
  CHECK(show.ok && show.nScenes == 2);

  printf("%s (%d errori)\n", failures ? "PROVA FALLITA" : "PROVA RIUSCITA", failures);
  return failures ? 1 : 0;
}
