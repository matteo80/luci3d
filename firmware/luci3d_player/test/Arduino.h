// Versione finta di Arduino per provare la logica del firmware sul PC (vedi prova.cpp).
#pragma once
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>
using std::max;
using std::min;

#define HIGH 1
#define LOW 0
#define OUTPUT 1
#define INPUT_PULLUP 2
#define SERIAL_8N1 1
#define SERIAL_8N2 2

extern uint32_t g_millis;
inline uint32_t millis() { return g_millis; }
inline void pinMode(int, int) {}
inline void digitalWrite(int, int) {}
inline int digitalRead(int) { return 1; }

struct HardwareSerial {
  std::vector<uint8_t> in, out;
  size_t pos = 0;
  unsigned long baud = 0;
  void begin(unsigned long b, int = 0, int = 0, int = 0) { baud = b; }
  void setRxBufferSize(size_t) {}
  void updateBaudRate(unsigned long b) { baud = b; }
  int available() { return (int)(in.size() - pos); }
  int read() { return in[pos++]; }
  size_t write(uint8_t b) { out.push_back(b); return 1; }
  size_t write(const uint8_t *d, size_t n) { out.insert(out.end(), d, d + n); return n; }
  void flush() {}
};
extern HardwareSerial Serial, Serial1, Serial2;

typedef int portMUX_TYPE;
#define portMUX_INITIALIZER_UNLOCKED 0
#define portENTER_CRITICAL(x)
#define portEXIT_CRITICAL(x)
inline void vTaskDelay(int) {}
inline int xTaskCreatePinnedToCore(void (*)(void *), const char *, int, void *, int, void *, int) { return 1; }
