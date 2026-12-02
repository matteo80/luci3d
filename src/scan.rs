//! Scansione automatica delle scene della centralina.
//!
//! Luci3D richiama ogni scena via MIDI (interfaccia USB-MIDI del PC → MIDI IN della centralina)
//! e salva quello che l'Arduino di cattura legge sul DMX OUT. Così tutte le scene entrano nel
//! progetto senza premere tasti. Prima, se richiesto, prova a scoprire la nota di banco 1 ·
//! scena 1 (0 o 36): manda le note di un banco e guarda se il DMX cambia.

use crate::model::console::{ConsoleProfile, Trigger};
use std::time::{Duration, Instant};

/// Durata della nota mandata alla centralina
pub const NOTE_LEN: Duration = Duration::from_millis(60);
/// Attesa minima dopo la nota prima di fidarsi dei valori
pub const MIN_WAIT: Duration = Duration::from_millis(250);
/// Fotogrammi uguali di fila perché la scena si consideri caricata (l'Arduino ne manda 25 al s)
pub const STABLE_FRAMES: u32 = 3;
/// Oltre questo tempo si salva quello che c'è (per esempio con il Fade Time alzato)
pub const TIMEOUT: Duration = Duration::from_secs(4);
/// Note base provate dal rilevamento, in ordine
pub const DETECT_BASES: [u8; 2] = [0, 36];

// ---------- uscita MIDI dal vivo ----------

pub fn midi_ports() -> Vec<String> {
    let Ok(out) = midir::MidiOutput::new("Luci3D") else {
        return Vec::new();
    };
    out.ports().iter().filter_map(|p| out.port_name(p).ok()).collect()
}

/// Porta MIDI del PC aperta in uscita (verso il MIDI IN della centralina)
pub struct MidiOut {
    conn: midir::MidiOutputConnection,
    pub name: String,
}

impl MidiOut {
    pub fn open(name: &str) -> Result<Self, String> {
        let out = midir::MidiOutput::new("Luci3D").map_err(|e| format!("MIDI: {e}"))?;
        let port = out
            .ports()
            .into_iter()
            .find(|p| out.port_name(p).ok().as_deref() == Some(name))
            .ok_or_else(|| format!("Porta MIDI «{name}» non trovata"))?;
        let conn = out.connect(&port, "Luci3D").map_err(|e| format!("Porta MIDI {name}: {e}"))?;
        Ok(Self { conn, name: name.to_string() })
    }

    pub fn note_on(&mut self, channel: u8, note: u8, velocity: u8) -> Result<(), String> {
        let st = 0x90 | (channel.clamp(1, 16) - 1);
        self.conn.send(&[st, note & 0x7F, velocity.clamp(1, 127)]).map_err(|e| format!("Invio MIDI: {e}"))
    }

    pub fn note_off(&mut self, channel: u8, note: u8) -> Result<(), String> {
        let st = 0x80 | (channel.clamp(1, 16) - 1);
        self.conn.send(&[st, note & 0x7F, 0]).map_err(|e| format!("Invio MIDI: {e}"))
    }
}

// ---------- logica della scansione (senza hardware, provabile) ----------

#[derive(Debug, PartialEq)]
pub enum Action {
    NoteOn(u8),
    NoteOff(u8),
    /// Nota base trovata dal rilevamento
    Base(u8),
    /// Valori da salvare nella scena; `settled` = falso se scaduto il tempo con valori ancora in movimento
    Save { bank: u8, scene: u8, values: Vec<u8>, settled: bool },
    Finished(String),
    Failed(String),
}

enum Stage {
    /// Prova della base `DETECT_BASES[base_idx]`: note già mandate e fotogrammi visti
    Detect { base_idx: usize, sent: u8, seen: Vec<Vec<u8>> },
    Scenes,
}

struct Wait {
    note: u8,
    sent: Instant,
    off_sent: bool,
    last_count: u64,
    last: Option<Vec<u8>>,
    stable: u32,
}

pub struct Scan {
    profile: ConsoleProfile,
    banks: (u8, u8),
    stage: Stage,
    plan: Vec<(u8, u8, u8)>,
    idx: usize,
    wait: Option<Wait>,
    /// Valori DMX all'avvio: servono al rilevamento per capire se una nota ha cambiato qualcosa
    reference: Option<Vec<u8>>,
    unsettled: Vec<String>,
    skipped: usize,
    done: bool,
}

impl Scan {
    /// `banks`: primo e ultimo banco da scansionare. `detect`: prima cerca la nota base.
    pub fn new(profile: ConsoleProfile, banks: (u8, u8), detect: bool, reference: Option<Vec<u8>>) -> Self {
        let mut s = Self {
            profile,
            banks,
            stage: Stage::Scenes,
            plan: Vec::new(),
            idx: 0,
            wait: None,
            reference,
            unsettled: Vec::new(),
            skipped: 0,
            done: false,
        };
        if detect {
            s.stage = Stage::Detect { base_idx: 0, sent: 0, seen: Vec::new() };
        } else {
            s.build_plan();
        }
        s
    }

    fn build_plan(&mut self) {
        self.plan.clear();
        self.skipped = 0;
        for bank in self.banks.0..=self.banks.1 {
            for scene in 1..=self.profile.scenes_per_bank {
                match self.profile.note_for(Trigger::Scene { bank, scene }) {
                    Some(n) => self.plan.push((bank, scene, n)),
                    None => self.skipped += 1,
                }
            }
        }
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// (fatte, totali, descrizione del passo in corso)
    pub fn progress(&self) -> (usize, usize, String) {
        match &self.stage {
            Stage::Detect { base_idx, sent, .. } => {
                let b = DETECT_BASES[*base_idx];
                (0, 1, format!("Cerco la nota base: provo {b}–{} ({}/8)", b + 7, sent))
            }
            Stage::Scenes => {
                let label = self.plan.get(self.idx).map(|(b, s, n)| format!("B{b}·S{s} (nota {n})")).unwrap_or_default();
                (self.idx, self.plan.len(), label)
            }
        }
    }

    /// Da chiamare spesso (ogni 20–50 ms). `count` = fotogrammi ricevuti finora dall'Arduino,
    /// `frame` = ultimi valori (None se non c'è segnale DMX).
    pub fn tick(&mut self, now: Instant, count: u64, frame: Option<&[u8]>) -> Vec<Action> {
        let mut out = Vec::new();
        if self.done {
            return out;
        }
        if self.reference.is_none() {
            self.reference = frame.map(|f| f.to_vec());
        }
        let Some(w) = &mut self.wait else {
            let note = match &self.stage {
                Stage::Detect { base_idx, sent, .. } => DETECT_BASES[*base_idx] + *sent,
                Stage::Scenes => match self.plan.get(self.idx) {
                    Some(p) => p.2,
                    None => return self.finish(),
                },
            };
            out.push(Action::NoteOn(note));
            self.wait = Some(Wait { note, sent: now, off_sent: false, last_count: count, last: None, stable: 0 });
            return out;
        };

        let elapsed = now.saturating_duration_since(w.sent);
        if !w.off_sent && elapsed >= NOTE_LEN {
            w.off_sent = true;
            out.push(Action::NoteOff(w.note));
        }
        if count != w.last_count {
            w.last_count = count;
            if let Some(f) = frame {
                if elapsed >= MIN_WAIT && w.last.as_deref() == Some(f) {
                    w.stable += 1;
                } else {
                    w.stable = 0;
                }
                w.last = Some(f.to_vec());
            }
        }
        let settled = w.stable >= STABLE_FRAMES;
        if !settled && elapsed < TIMEOUT {
            return out;
        }
        if !w.off_sent {
            out.push(Action::NoteOff(w.note));
        }
        let w = self.wait.take().unwrap();
        let Some(values) = w.last else {
            self.done = true;
            out.push(Action::Failed("Nessun segnale DMX dall'Arduino durante la scansione: controlla il cavo DMX".into()));
            return out;
        };

        match &mut self.stage {
            Stage::Detect { base_idx, sent, seen } => {
                seen.push(values);
                *sent += 1;
                if *sent < self.profile.scenes_per_bank.max(1) {
                    return out;
                }
                let reference = self.reference.as_ref();
                let responded = seen.iter().any(|v| Some(v) != reference) || seen.windows(2).any(|p| p[0] != p[1]);
                if responded {
                    let base = DETECT_BASES[*base_idx];
                    self.profile.midi.scene_note_base = base;
                    out.push(Action::Base(base));
                    self.stage = Stage::Scenes;
                    self.build_plan();
                } else if *base_idx + 1 < DETECT_BASES.len() {
                    self.stage = Stage::Detect { base_idx: *base_idx + 1, sent: 0, seen: Vec::new() };
                } else {
                    self.done = true;
                    out.push(Action::Failed(format!(
                        "La centralina non risponde né alle note 0–7 né alle 36–43. Controlla: cavo MIDI nel MIDI IN, \
                         canale MIDI della centralina = {}, blackout spento, banco 1 con scene diverse tra loro.",
                        self.profile.midi.channel
                    )));
                }
            }
            Stage::Scenes => {
                let (bank, scene, _) = self.plan[self.idx];
                if !settled {
                    self.unsettled.push(format!("B{bank}·S{scene}"));
                }
                out.push(Action::Save { bank, scene, values, settled });
                self.idx += 1;
                if self.idx >= self.plan.len() {
                    out.extend(self.finish());
                }
            }
        }
        out
    }

    fn finish(&mut self) -> Vec<Action> {
        self.done = true;
        let mut msg = format!("Scansione finita: {} scene salvate (banchi {}–{})", self.plan.len(), self.banks.0, self.banks.1);
        if self.skipped > 0 {
            msg += &format!(", {} non raggiungibili via MIDI", self.skipped);
        }
        if !self.unsettled.is_empty() {
            msg += &format!(". Valori ancora in movimento (Fade Time alzato?): {}", self.unsettled.join(", "));
        }
        vec![Action::Finished(msg)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Centralina finta: risponde alle note a partire da `base`, ogni scena ha valori propri.
    struct Fake {
        base: u8,
        frame: Vec<u8>,
        count: u64,
    }

    impl Fake {
        fn scene_values(note: u8) -> Vec<u8> {
            let mut v = vec![0u8; 192];
            v[(note % 192) as usize] = 255;
            v
        }
        fn apply(&mut self, a: &Action) {
            if let Action::NoteOn(n) = a {
                if *n >= self.base && *n < self.base + 120 {
                    self.frame = Self::scene_values(*n - self.base);
                }
            }
        }
    }

    fn run(base: u8, detect: bool, banks: (u8, u8)) -> (Vec<Action>, Vec<(u8, u8, Vec<u8>)>) {
        let mut fake = Fake { base, frame: vec![0; 192], count: 0 };
        let mut scan = Scan::new(ConsoleProfile::default(), banks, detect, Some(fake.frame.clone()));
        let t0 = Instant::now();
        let mut log = Vec::new();
        let mut saved = Vec::new();
        // 40 ms tra un fotogramma e l'altro, come l'Arduino
        for i in 0..20_000u64 {
            let now = t0 + Duration::from_millis(i * 40);
            fake.count += 1;
            for a in scan.tick(now, fake.count, Some(&fake.frame)) {
                fake.apply(&a);
                if let Action::Save { bank, scene, values, .. } = &a {
                    saved.push((*bank, *scene, values.clone()));
                }
                log.push(a);
            }
            if scan.is_done() {
                break;
            }
        }
        (log, saved)
    }

    #[test]
    fn salva_ogni_scena_con_i_suoi_valori() {
        let (log, saved) = run(0, false, (1, 2));
        assert_eq!(saved.len(), 16);
        assert_eq!(saved[0], (1, 1, Fake::scene_values(0)));
        assert_eq!(saved[9], (2, 2, Fake::scene_values(9)));
        assert!(matches!(log.last(), Some(Action::Finished(_))));
        assert_eq!(log.iter().filter(|a| matches!(a, Action::NoteOff(_))).count(), 16);
    }

    #[test]
    fn trova_la_base_36() {
        let (log, saved) = run(36, true, (1, 1));
        assert!(log.contains(&Action::Base(36)));
        assert_eq!(saved.len(), 8);
        assert_eq!(saved[7], (1, 8, Fake::scene_values(7)));
    }

    #[test]
    fn trova_la_base_0() {
        let (log, _) = run(0, true, (1, 1));
        assert!(log.contains(&Action::Base(0)));
    }

    #[test]
    fn centralina_muta() {
        let (log, saved) = run(100, true, (1, 1));
        assert!(saved.is_empty());
        assert!(matches!(log.last(), Some(Action::Failed(_))));
    }

    #[test]
    fn senza_segnale_si_ferma() {
        let mut scan = Scan::new(ConsoleProfile::default(), (1, 1), false, None);
        let t0 = Instant::now();
        let mut last = Vec::new();
        for i in 0..200u64 {
            last = scan.tick(t0 + Duration::from_millis(i * 40), 0, None);
            if scan.is_done() {
                break;
            }
        }
        assert!(matches!(last.last(), Some(Action::Failed(_))));
    }
}
