//! Uscite DMX dal vivo: mentre si programma, le luci vere seguono l'anteprima.
//!
//! - **Art-Net** (UDP, porta 6454): va con qualsiasi nodo Art-Net → DMX (ENTTEC ODE, DMXking
//!   eDMX…) o con un ESP32 in rete.
//! - **Luci3D Player via USB**: lo stesso Player che dal vivo segue il MIDI; da qui riceve anche
//!   il file delle scene (`show.bin`). Protocollo in `export::player`.

use crate::export::player::{self, Msg, Parser};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const ARTNET_PORT: u16 = 6454;

/// Pacchetto ArtDmx (Art-Net 4) per un universo (al massimo 512 canali).
pub fn artdmx(universe: u16, sequence: u8, data: &[u8]) -> Vec<u8> {
    let mut d = data[..data.len().min(512)].to_vec();
    // La lunghezza deve essere pari, da 2 a 512
    if d.len() % 2 == 1 || d.is_empty() {
        d.push(0);
    }
    let mut v = Vec::with_capacity(18 + d.len());
    v.extend_from_slice(b"Art-Net\0");
    v.extend_from_slice(&0x5000u16.to_le_bytes()); // OpDmx
    v.extend_from_slice(&14u16.to_be_bytes()); // versione del protocollo
    v.push(sequence);
    v.push(0); // physical
    v.push((universe & 0xFF) as u8); // SubUni
    v.push(((universe >> 8) & 0x7F) as u8); // Net
    v.extend_from_slice(&(d.len() as u16).to_be_bytes());
    v.extend_from_slice(&d);
    v
}

pub struct ArtNet {
    socket: UdpSocket,
    target: SocketAddr,
    universe: u16,
    sequence: u8,
}

impl ArtNet {
    /// `host`: IP del nodo, oppure 255.255.255.255 / x.x.x.255 per la rete intera
    pub fn new(host: &str, universe: u16) -> Result<Self, String> {
        let ip: std::net::Ipv4Addr = host.trim().parse().map_err(|_| format!("indirizzo IP non valido: {host}"))?;
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("rete non disponibile: {e}"))?;
        let _ = socket.set_broadcast(true);
        socket.set_nonblocking(true).ok();
        Ok(Self { socket, target: SocketAddr::from((ip, ARTNET_PORT)), universe, sequence: 0 })
    }

    /// Manda i canali (oltre 512 nell'universo successivo).
    pub fn send(&mut self, dmx: &[u8]) -> Result<(), String> {
        for (k, chunk) in dmx.chunks(512).enumerate() {
            self.sequence = if self.sequence == 255 { 1 } else { self.sequence + 1 };
            let pkt = artdmx(self.universe + k as u16, self.sequence, chunk);
            self.socket.send_to(&pkt, self.target).map_err(|e| format!("invio Art-Net non riuscito: {e}"))?;
        }
        Ok(())
    }

    pub fn label(&self) -> String {
        format!("Art-Net verso {} universo {}", self.target.ip(), self.universe)
    }
}

/// Collegamento USB con il Luci3D Player.
pub struct PlayerLink {
    port: Box<dyn serialport::SerialPort>,
    name: String,
    parser: Parser,
    /// Risposta a INFO
    pub info: String,
}

impl PlayerLink {
    pub fn open(name: &str) -> Result<Self, String> {
        let port = serialport::new(name, player::BAUD)
            .timeout(Duration::from_millis(50))
            .open()
            .map_err(|e| format!("porta {name} non apribile: {e}"))?;
        let mut link = Self { port, name: name.to_string(), parser: Parser::default(), info: String::new() };
        // L'ESP32 si riavvia all'apertura della porta su molte schede: si riprova per 3 s
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) {
            link.write(&player::packet(Msg::Info, &[]))?;
            if let Some(d) = link.wait_reply(0x81, Duration::from_millis(400)) {
                link.info = String::from_utf8_lossy(&d).into_owned();
                return Ok(link);
            }
        }
        Err(format!("su {name} non risponde un Luci3D Player (firmware caricato? cavo dati?)"))
    }

    pub fn label(&self) -> String {
        format!("Player USB {} ({})", self.name, self.info)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        std::io::Write::write_all(&mut self.port, bytes).map_err(|e| format!("invio al Player non riuscito: {e}"))
    }

    /// Aspetta una risposta del tipo indicato
    fn wait_reply(&mut self, kind: u8, timeout: Duration) -> Option<Vec<u8>> {
        let t0 = Instant::now();
        let mut buf = [0u8; 256];
        while t0.elapsed() < timeout {
            match std::io::Read::read(&mut self.port, &mut buf) {
                Ok(n) if n > 0 => {
                    if let Some((_, d)) = self.parser.push(&buf[..n]).into_iter().find(|(k, _)| *k == kind) {
                        return Some(d);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Fotogramma DMX dal vivo
    pub fn send(&mut self, dmx: &[u8]) -> Result<(), String> {
        let pkt = player::packet(Msg::Frame, &dmx[..dmx.len().min(512)]);
        self.write(&pkt)
    }

    pub fn blackout(&mut self) -> Result<(), String> {
        self.write(&player::packet(Msg::Blackout, &[]))
    }

    pub fn note(&mut self, note: u8) -> Result<(), String> {
        self.write(&player::packet(Msg::Note, &[note.min(127)]))
    }

    /// Carica show.bin; `progress` riceve la frazione inviata (0–1).
    pub fn upload(&mut self, show: &[u8], progress: &dyn Fn(f32)) -> Result<(), String> {
        self.write(&player::packet(Msg::ShowBegin, &(show.len() as u32).to_le_bytes()))?;
        if self.wait_reply(0x83, Duration::from_secs(3)).is_none_or(|d| d.first() != Some(&0)) {
            return Err("il Player non accetta il file (memoria piena?)".into());
        }
        for (i, chunk) in show.chunks(player::CHUNK).enumerate() {
            self.write(&player::packet(Msg::ShowData, chunk))?;
            match self.wait_reply(0x84, Duration::from_secs(2)) {
                Some(d) if d.first() == Some(&0) => {}
                Some(_) => return Err("il Player ha rifiutato un pezzo del file".into()),
                None => return Err("il Player non risponde durante il caricamento".into()),
            }
            progress(((i + 1) * player::CHUNK).min(show.len()) as f32 / show.len() as f32);
        }
        self.write(&player::packet(Msg::ShowEnd, &[]))?;
        match self.wait_reply(0x85, Duration::from_secs(5)) {
            Some(d) if d.first() == Some(&0) => Ok(()),
            Some(_) => Err("il Player ha trovato il file rovinato: riprova".into()),
            None => Err("il Player non ha confermato la fine del caricamento".into()),
        }
    }
}

/// Uscita dal vivo scelta
pub enum Live {
    ArtNet(ArtNet),
    Player(PlayerLink),
}

impl Live {
    pub fn send(&mut self, dmx: &[u8]) -> Result<(), String> {
        match self {
            Live::ArtNet(a) => a.send(dmx),
            Live::Player(p) => p.send(dmx),
        }
    }
    pub fn label(&self) -> String {
        match self {
            Live::ArtNet(a) => a.label(),
            Live::Player(p) => p.label(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacchetto_artdmx() {
        let p = artdmx(0x0123, 7, &[10, 20, 30]);
        assert_eq!(&p[..8], b"Art-Net\0");
        assert_eq!(&p[8..10], &[0x00, 0x50]);
        assert_eq!(&p[10..12], &[0, 14]);
        assert_eq!(p[12], 7);
        assert_eq!(p[14], 0x23);
        assert_eq!(p[15], 0x01);
        assert_eq!(&p[16..18], &[0, 4], "lunghezza resa pari");
        assert_eq!(&p[18..], &[10, 20, 30, 0]);
        assert_eq!(artdmx(0, 1, &[0; 600]).len(), 18 + 512);
    }

    /// Art-Net vero su localhost: il pacchetto arriva intero.
    #[test]
    fn artnet_su_localhost() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let port = rx.local_addr().unwrap().port();
        let mut a = ArtNet::new("127.0.0.1", 1).unwrap();
        a.target.set_port(port);
        a.send(&[1, 2, 3, 4]).unwrap();
        let mut buf = [0u8; 600];
        let n = rx.recv(&mut buf).unwrap();
        assert_eq!(n, 18 + 4);
        assert_eq!(buf[14], 1);
        assert_eq!(&buf[18..22], &[1, 2, 3, 4]);
    }
}
