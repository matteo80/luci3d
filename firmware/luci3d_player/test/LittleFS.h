// LittleFS finto, in memoria (vedi prova.cpp).
#pragma once
#include <map>
#include <memory>
#include <string>
#include "Arduino.h"

typedef std::shared_ptr<std::vector<uint8_t>> Data;

class File {
  Data d;
  size_t p = 0;
  bool isOpen = false;

 public:
  File() {}
  explicit File(Data x) : d(x), isOpen(true) {}
  explicit operator bool() const { return isOpen; }
  size_t size() { return d->size(); }
  size_t read(uint8_t *b, size_t n) {
    n = min(n, d->size() - min(p, d->size()));
    memcpy(b, d->data() + p, n);
    p += n;
    return n;
  }
  size_t write(const uint8_t *b, size_t n) {
    d->insert(d->end(), b, b + n);
    return n;
  }
  bool seek(uint32_t x) { p = x; return true; }
  size_t position() { return p; }
  void close() { isOpen = false; }
};

struct LittleFSClass {
  std::map<std::string, Data> files;
  bool begin(bool) { return true; }
  File open(const char *path, const char *mode) {
    if (mode[0] == 'w') {
      files[path] = std::make_shared<std::vector<uint8_t>>();
      return File(files[path]);
    }
    auto it = files.find(path);
    return it == files.end() ? File() : File(it->second);
  }
  bool exists(const char *path) { return files.count(path) > 0; }
  bool remove(const char *path) { return files.erase(path) > 0; }
  bool rename(const char *a, const char *b) {
    auto it = files.find(a);
    if (it == files.end()) return false;
    files[b] = it->second;
    files.erase(a);
    return true;
  }
  size_t totalBytes() { return 1400000; }
  size_t usedBytes() {
    size_t n = 0;
    for (auto &f : files) n += f.second->size();
    return n;
  }
};
extern LittleFSClass LittleFS;
