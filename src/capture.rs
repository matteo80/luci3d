//! Cattura delle scene dalla centralina tramite Arduino + shield DMX
//! (sketch in firmware/luci3d_cattura_dmx). Arduino manda i canali via USB a 250000 baud:
//! 0xA5 0x5A N_alto N_basso [N byte] somma&0xFF   (N = 0: nessun segnale DMX).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const BAUD: u32 = 250_000;

/// Riconosce i pacchetti nel flusso di byte
#[derive(Default)]
pub struct Parser {
    buf: Vec<u8>,
}

#[derive(Debug, PartialEq)]
pub enum Packet {
    Frame(Vec<u8>),
    NoSignal,
}

impl Parser {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            // Allinea all'intestazione
            match self.buf.windows(2).position(|w| w == [0xA5, 0x5A]) {
                Some(0) => {}
                Some(i) => {
                    self.buf.drain(..i);
                }
                None => {
                    let keep = usize::from(self.buf.last() == Some(&0xA5));
                    let n = self.buf.len();
                    self.buf.drain(..n - keep);
                    break;
                }
            }
            if self.buf.len() < 4 {
                break;
            }
            let n = ((self.buf[2] as usize) << 8) | self.buf[3] as usize;
            if n > 512 {
                self.buf.drain(..2); // intestazione falsa
                continue;
            }
            if self.buf.len() < 4 + n + 1 {
                break;
            }
            let data = &self.buf[4..4 + n];
            let sum = data.iter().fold(0u8, |a, b| a.wrapping_add(*b));
            if sum == self.buf[4 + n] {
                out.push(if n == 0 { Packet::NoSignal } else { Packet::Frame(data.to_vec()) });
                self.buf.drain(..4 + n + 1);
            } else {
                self.buf.drain(..2);
            }
        }
        out
    }
}

#[derive(Default)]
pub struct Shared {
    pub frame: Vec<u8>,
    pub last_frame: Option<Instant>,
    pub no_signal: bool,
    pub frames: u64,
    pub error: Option<String>,
}

/// Collegamento attivo con Arduino (thread di lettura)
pub struct Capture {
    pub port: String,
    pub shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

pub fn ports() -> Vec<String> {
    let mut v: Vec<String> = serialport::available_ports()
        .map(|l| l.into_iter().map(|p| p.port_name).collect())
        .unwrap_or_default();
    // Sul Mac ogni porta compare due volte: si usa la "cu."
    v.retain(|p| !p.starts_with("/dev/tty."));
    v
}

impl Capture {
    pub fn open(port: &str) -> Result<Self, String> {
        let mut sp = serialport::new(port, BAUD)
            .timeout(Duration::from_millis(200))
            .open()
            .map_err(|e| format!("Porta {port}: {e}"))?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (sh, st) = (shared.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut parser = Parser::default();
            let mut buf = [0u8; 1024];
            while !st.load(Ordering::Relaxed) {
                match sp.read(&mut buf) {
                    Ok(n) if n > 0 => {
                        for p in parser.push(&buf[..n]) {
                            let mut s = sh.lock().unwrap();
                            match p {
                                Packet::Frame(f) => {
                                    s.frame = f;
                                    s.last_frame = Some(Instant::now());
                                    s.no_signal = false;
                                    s.frames += 1;
                                }
                                Packet::NoSignal => s.no_signal = true,
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(e) => {
                        sh.lock().unwrap().error = Some(format!("Lettura interrotta: {e}"));
                        break;
                    }
                }
            }
        });
        Ok(Self { port: port.to_string(), shared, stop })
    }

    /// Ultimi valori ricevuti, se recenti (meno di 1 s)
    pub fn current(&self) -> Option<Vec<u8>> {
        let s = self.shared.lock().unwrap();
        match s.last_frame {
            Some(t) if t.elapsed() < Duration::from_secs(1) && !s.no_signal => Some(s.frame.clone()),
            _ => None,
        }
    }

    /// Testo di stato per l'interfaccia
    pub fn status(&self) -> (bool, String) {
        let s = self.shared.lock().unwrap();
        if let Some(e) = &s.error {
            return (false, e.clone());
        }
        match s.last_frame {
            Some(t) if t.elapsed() < Duration::from_secs(1) && !s.no_signal => {
                let lit = s.frame.iter().filter(|&&v| v > 0).count();
                (true, format!("Segnale DMX ok · {lit} canali accesi"))
            }
            _ if s.no_signal => (false, "Arduino collegato, ma nessun segnale DMX: controlla cavo e ponticelli".into()),
            _ => (false, "In attesa di dati da Arduino… (sketch caricato? ponticello EN inserito?)".into()),
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(data: &[u8]) -> Vec<u8> {
        let mut v = vec![0xA5, 0x5A, (data.len() >> 8) as u8, data.len() as u8];
        v.extend_from_slice(data);
        v.push(data.iter().fold(0u8, |a, b| a.wrapping_add(*b)));
        v
    }

    #[test]
    fn riconosce_i_pacchetti_anche_spezzati() {
        let mut data = vec![0u8; 192];
        data[0] = 255;
        data[191] = 0xA5; // un byte uguale all'intestazione dentro i dati
        let mut stream = vec![1, 2, 0xA5]; // spazzatura iniziale
        stream.extend(packet(&data));
        stream.extend(packet(&[]));
        let mut bad = packet(&data);
        bad[10] ^= 1; // somma sbagliata: va scartato
        stream.extend(bad);
        stream.extend(packet(&data));

        let mut p = Parser::default();
        let mut got = Vec::new();
        for chunk in stream.chunks(7) {
            got.extend(p.push(chunk));
        }
        assert_eq!(got, vec![Packet::Frame(data.clone()), Packet::NoSignal, Packet::Frame(data)]);
    }
}
