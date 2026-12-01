//! Luci3D Player (ESP32, firmware in `firmware/luci3d_player`): file delle scene (`show.bin`),
//! messaggi MIDI in più e protocollo USB.
//!
//! Il Player prende il posto della centralina: riceve dal B.Beat le stesse note MIDI e manda il
//! DMX alle luci. Le scene non si programmano a mano: Luci3D le scrive in `show.bin` e le carica
//! via USB. Il file contiene già la tabella nota → azione, così il firmware non deve conoscere la
//! mappa MIDI della centralina.
//!
//! ## show.bin (versione 1, numeri little endian)
//! ```text
//! 0    "L3DS"
//! 4    u8   versione = 1
//! 5    u16  canali per scena (≤ 512)
//! 7    u8   canale MIDI 1–16
//! 8    u16  BPM × 10 (tempo iniziale del brano, per i chase)
//! 10   u16  numero di scene
//! 12   u8   numero di chase
//! 13   128 × (u8 tipo, u16 indice)   tabella delle note: tipo 0 niente, 1 scena, 2 chase, 3 blackout
//! 397  scene: numero × canali byte
//! …    chase: u16 durata passo in centesimi di quarto, u8 passi, passi × u16 indice scena (0xFFFF = tutto a 0)
//! …    u16  somma di tutti i byte precedenti (mod 65536)
//! ```
//!
//! ## MIDI in più (solo se il destinatario include il Player)
//! - CC 20 e CC 21: BPM × 10 (parte alta e bassa a 7 bit), all'inizio e a ogni cambio di tempo.
//! - CC 22: dissolvenza in decimi di secondo (0–127), subito prima della nota a cui si riferisce.
//!
//! ## Protocollo USB (921600 baud)
//! Pacchetto: `A5 5A tipo len_lo len_hi dati… somma8(dati)`. Le risposte del Player hanno il tipo
//! con il bit 0x80 acceso. Vedi [`Msg`].

use crate::model::console::Trigger;
use crate::model::Project;

pub const MAGIC: &[u8; 4] = b"L3DS";
pub const VERSION: u8 = 1;
pub const HEADER_LEN: usize = 13 + 128 * 3;
pub const CC_BPM_HI: u8 = 20;
pub const CC_BPM_LO: u8 = 21;
pub const CC_FADE: u8 = 22;
pub const BAUD: u32 = 921_600;
/// Dati per pacchetto durante il caricamento di show.bin
pub const CHUNK: usize = 1024;
/// Indice di scena che vale "tutto a zero"
pub const NO_SCENE: u16 = 0xFFFF;

/// Tipi di pacchetto del protocollo USB
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Msg {
    /// Chiede chi è: risposta testo "Luci3D Player <versione> canali=<n> scene=<n>"
    Info = 0x01,
    /// Fotogramma DMX dal vivo (canali 1..n): il Player lo manda subito alle luci.
    /// Dopo 2 s senza fotogrammi torna a seguire il MIDI.
    Frame = 0x02,
    /// Inizio del caricamento: u32 lunghezza del file; risposta 0x83 con u8 esito
    ShowBegin = 0x03,
    /// Pezzo del file (al massimo CHUNK byte); risposta 0x84 con u8 esito
    ShowData = 0x04,
    /// Fine del caricamento; risposta 0x85 con u8 esito (0 = ok, il Player usa le scene nuove)
    ShowEnd = 0x05,
    /// Prova: come una nota MIDI ricevuta (u8 nota)
    Note = 0x06,
    /// Blackout immediato
    Blackout = 0x07,
}

/// Pacchetto del protocollo USB
pub fn packet(kind: Msg, data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= u16::MAX as usize);
    let mut v = Vec::with_capacity(data.len() + 6);
    v.extend_from_slice(&[0xA5, 0x5A, kind as u8, data.len() as u8, (data.len() >> 8) as u8]);
    v.extend_from_slice(data);
    v.push(data.iter().fold(0u8, |s, b| s.wrapping_add(*b)));
    v
}

/// Lettura dei pacchetti di risposta del Player (stesso formato).
#[derive(Default)]
pub struct Parser {
    buf: Vec<u8>,
}

impl Parser {
    /// Aggiunge i byte ricevuti e ritorna i pacchetti completi (tipo, dati) con somma giusta.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<(u8, Vec<u8>)> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.windows(2).position(|w| w == [0xA5, 0x5A]) else {
                let keep = usize::from(self.buf.last() == Some(&0xA5));
                self.buf.drain(..self.buf.len() - keep);
                break;
            };
            self.buf.drain(..start);
            if self.buf.len() < 5 {
                break;
            }
            let len = self.buf[3] as usize | (self.buf[4] as usize) << 8;
            if self.buf.len() < 6 + len {
                break;
            }
            let data = self.buf[5..5 + len].to_vec();
            let sum = data.iter().fold(0u8, |s, b| s.wrapping_add(*b));
            if sum == self.buf[5 + len] {
                out.push((self.buf[2], data));
                self.buf.drain(..6 + len);
            } else {
                self.buf.drain(..2);
            }
        }
        out
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct ShowReport {
    pub scenes: usize,
    pub chases: usize,
    /// Note MIDI che richiamano qualcosa
    pub notes: usize,
    /// Scene richiamate ma non definite nel progetto (sul Player danno tutto a zero)
    pub empty: Vec<String>,
}

/// File delle scene per il Player, dal progetto.
pub fn show_bin(p: &Project) -> (Vec<u8>, ShowReport) {
    let con = &p.console;
    let channels = con.total_channels().min(512);
    let mut rep = ShowReport::default();
    let scenes: Vec<_> = p.scenes.iter().filter(|s| s.values.iter().any(|&v| v > 0) || !s.name.is_empty()).collect();
    let scene_idx = |bank: u8, scene: u8| -> u16 {
        scenes.iter().position(|s| s.bank == bank && s.scene == scene).map(|i| i as u16).unwrap_or(NO_SCENE)
    };
    let chases: Vec<_> = (1..=con.chases).filter_map(|n| p.chase(n)).filter(|c| !c.steps.is_empty()).collect();

    // Tabella delle note
    let mut table = [(0u8, 0u16); 128];
    for bank in 1..=con.banks {
        for scene in 1..=con.scenes_per_bank {
            let t = Trigger::Scene { bank, scene };
            if let Some(n) = con.note_for(t) {
                let i = scene_idx(bank, scene);
                table[n as usize] = if i == NO_SCENE { (3, 0) } else { (1, i) };
            }
        }
    }
    for n in 1..=con.chases {
        if let Some(note) = con.note_for(Trigger::Chase { n }) {
            table[note as usize] = match chases.iter().position(|c| c.n == n) {
                Some(i) => (2, i as u16),
                None => (3, 0),
            };
        }
    }
    if let Some(n) = con.note_for(Trigger::Blackout) {
        table[n as usize] = (3, 0);
    }
    // Scene usate nel brano ma vuote
    for c in &p.cues {
        if let Trigger::Scene { bank, scene } = c.trigger {
            let label = c.trigger.label();
            if scene_idx(bank, scene) == NO_SCENE && !rep.empty.contains(&label) {
                rep.empty.push(label);
            }
        }
    }

    let mut v = Vec::new();
    v.extend_from_slice(MAGIC);
    v.push(VERSION);
    v.extend_from_slice(&(channels as u16).to_le_bytes());
    v.push(con.midi.channel.clamp(1, 16));
    v.extend_from_slice(&((p.tempo.bpm * 10.0).round().clamp(1.0, 65535.0) as u16).to_le_bytes());
    v.extend_from_slice(&(scenes.len() as u16).to_le_bytes());
    v.push(chases.len() as u8);
    for (kind, idx) in table {
        v.push(kind);
        v.extend_from_slice(&idx.to_le_bytes());
    }
    debug_assert_eq!(v.len(), HEADER_LEN);
    for s in &scenes {
        let mut vals = s.values.clone();
        vals.resize(channels, 0);
        v.extend_from_slice(&vals);
    }
    for c in &chases {
        v.extend_from_slice(&((c.step_beats * 100.0).round().clamp(1.0, 65535.0) as u16).to_le_bytes());
        v.push(c.steps.len().min(255) as u8);
        for &(b, s) in c.steps.iter().take(255) {
            v.extend_from_slice(&scene_idx(b, s).to_le_bytes());
        }
    }
    let sum = v.iter().fold(0u16, |s, &b| s.wrapping_add(b as u16));
    v.extend_from_slice(&sum.to_le_bytes());
    rep.scenes = scenes.len();
    rep.chases = chases.len();
    rep.notes = table.iter().filter(|t| t.0 != 0).count();
    (v, rep)
}

/// Lettura di show.bin (per i test e per controllare un file): canali, tabella, scene.
#[cfg(test)]
pub struct Show {
    pub channels: usize,
    pub midi_channel: u8,
    pub bpm: f64,
    pub table: Vec<(u8, u16)>,
    pub scenes: Vec<Vec<u8>>,
    pub chases: Vec<(f64, Vec<u16>)>,
}

#[cfg(test)]
pub fn parse_show(d: &[u8]) -> Result<Show, String> {
    if d.len() < HEADER_LEN + 2 || &d[..4] != MAGIC || d[4] != VERSION {
        return Err("non è un show.bin".into());
    }
    let (body, tail) = d.split_at(d.len() - 2);
    let sum = body.iter().fold(0u16, |s, &b| s.wrapping_add(b as u16));
    if sum != u16::from_le_bytes([tail[0], tail[1]]) {
        return Err("somma di controllo sbagliata".into());
    }
    let u16_at = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
    let channels = u16_at(5) as usize;
    let n_scenes = u16_at(10) as usize;
    let n_chases = d[12] as usize;
    let table = (0..128).map(|i| (d[13 + i * 3], u16_at(14 + i * 3))).collect();
    let mut pos = HEADER_LEN;
    let mut scenes = Vec::new();
    for _ in 0..n_scenes {
        scenes.push(d[pos..pos + channels].to_vec());
        pos += channels;
    }
    let mut chases = Vec::new();
    for _ in 0..n_chases {
        let step = u16_at(pos) as f64 / 100.0;
        let n = d[pos + 2] as usize;
        pos += 3;
        let steps = (0..n).map(|k| u16_at(pos + k * 2)).collect();
        pos += n * 2;
        chases.push((step, steps));
    }
    if pos != body.len() {
        return Err("lunghezza sbagliata".into());
    }
    Ok(Show { channels, midi_channel: d[7], bpm: u16_at(8) as f64 / 10.0, table, scenes, chases })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::console::ConsoleProfile;
    use crate::model::{Chase, Cue};

    #[test]
    fn show_bin_completo() {
        let mut p = Project { console: ConsoleProfile::player(), ..Default::default() };
        p.tempo.bpm = 128.0;
        p.console.midi.channel = 3;
        p.scene_mut(1, 1).values[0] = 255;
        p.scene_mut(2, 3).values[511] = 7;
        p.scene_mut(5, 5); // vuota: non entra
        p.chases.push(Chase { n: 2, steps: vec![(1, 1), (2, 3), (9, 9)], step_beats: 0.5 });
        p.cues.push(Cue::new(0.0, Trigger::Scene { bank: 1, scene: 1 }));
        p.cues.push(Cue::new(4.0, Trigger::Scene { bank: 4, scene: 4 }));
        let (bin, rep) = show_bin(&p);
        assert_eq!(rep.scenes, 2);
        assert_eq!(rep.chases, 1);
        assert_eq!(rep.empty, vec!["B4·S4".to_string()]);
        let s = parse_show(&bin).unwrap();
        assert_eq!(s.channels, 512);
        assert_eq!(s.midi_channel, 3);
        assert_eq!(s.bpm, 128.0);
        assert_eq!(s.scenes[0][0], 255);
        assert_eq!(s.scenes[1][511], 7);
        // Note: B1·S1 = 0, B2·S3 = 10, chase 2 = 121, blackout = 126, B4·S4 (vuota) = blackout
        assert_eq!(s.table[0], (1, 0));
        assert_eq!(s.table[10], (1, 1));
        assert_eq!(s.table[121], (2, 0));
        assert_eq!(s.table[120], (3, 0), "chase 1 senza passi: blackout");
        assert_eq!(s.table[126], (3, 0));
        assert_eq!(s.table[27], (3, 0));
        assert_eq!(s.table[127], (0, 0));
        assert_eq!(s.chases, vec![(0.5, vec![0, 1, NO_SCENE])]);
        // File rovinato
        let mut bad = bin.clone();
        bad[HEADER_LEN] ^= 1;
        assert!(parse_show(&bad).is_err());
    }

    /// show.bin di prova per il test del firmware sul PC (firmware/luci3d_player/test):
    /// `LUCI3D_SHOW_OUT=percorso cargo test scrivi_show_di_prova -- --ignored`
    #[test]
    #[ignore]
    fn scrivi_show_di_prova() {
        let mut p = Project { console: ConsoleProfile::player(), ..Default::default() };
        p.tempo.bpm = 120.0;
        p.console.midi.channel = 3;
        p.scene_mut(1, 1).values[0] = 255;
        p.scene_mut(2, 3).values[0] = 100;
        p.scene_mut(2, 3).values[511] = 7;
        p.chases.push(Chase { n: 2, steps: vec![(1, 1), (2, 3)], step_beats: 1.0 });
        let (bin, _) = show_bin(&p);
        std::fs::write(std::env::var("LUCI3D_SHOW_OUT").expect("LUCI3D_SHOW_OUT"), bin).unwrap();
    }

    #[test]
    fn pacchetti_andata_e_ritorno() {
        let a = packet(Msg::Frame, &[1, 2, 255]);
        assert_eq!(a, vec![0xA5, 0x5A, 0x02, 3, 0, 1, 2, 255, 2]);
        let mut p = Parser::default();
        let mut stream = vec![0x00, 0xA5];
        stream.extend_from_slice(&a[1..]);
        stream.extend_from_slice(&packet(Msg::Info, b"ciao"));
        // diviso in due pezzi a metà pacchetto
        let (x, y) = stream.split_at(6);
        let mut got = p.push(x);
        got.extend(p.push(y));
        assert_eq!(got, vec![(0x02, vec![1, 2, 255]), (0x01, b"ciao".to_vec())]);
        // somma sbagliata: scartato
        let mut bad = packet(Msg::Note, &[60]);
        *bad.last_mut().unwrap() ^= 0xFF;
        assert!(p.push(&bad).is_empty());
    }
}
