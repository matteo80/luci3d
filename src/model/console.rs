//! Profilo della centralina DMX 192 e della sua mappa MIDI.
//!
//! Le centraline a 192 canali tipo "DMX Operator 192" (12 tasti Scanner × 16 canali,
//! 30 banchi × 8 scene, 6 chase) via MIDI richiamano solo scene, chase e blackout memorizzati.
//! La mappa predefinita è quella tipica di queste centraline: note 0–119 = banchi 1–15 × scene 1–8,
//! 120–125 = chase 1–6, 126 = blackout. Va verificata sul manuale o provando con la tastiera:
//! tutti i valori sono modificabili e salvati nel progetto.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MidiMap {
    /// Canale MIDI 1–16 impostato sulla centralina (tasto MIDI/ADD)
    pub channel: u8,
    /// Nota di banco 1 / scena 1
    pub scene_note_base: u8,
    /// Quanti banchi sono raggiungibili via MIDI
    pub banks_via_midi: u8,
    /// Nota del chase 1 (i successivi seguono)
    pub chase_note_base: u8,
    pub blackout_note: u8,
    pub velocity: u8,
    /// Durata della nota in sedicesimi (1 = un sedicesimo)
    pub note_len_16th: u8,
    /// Eccezioni: (banco, scena, nota) che sostituiscono la formula
    #[serde(default)]
    pub overrides: Vec<(u8, u8, u8)>,
}

impl Default for MidiMap {
    fn default() -> Self {
        Self {
            channel: 1,
            scene_note_base: 0,
            banks_via_midi: 15,
            chase_note_base: 120,
            blackout_note: 126,
            velocity: 127,
            note_len_16th: 1,
            overrides: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ConsoleProfile {
    pub name: String,
    pub scanners: u8,
    pub channels_per_scanner: u8,
    pub banks: u8,
    pub scenes_per_bank: u8,
    pub chases: u8,
    pub midi: MidiMap,
}

impl Default for ConsoleProfile {
    fn default() -> Self {
        Self {
            name: "DMX 192 W (tipo DMX Operator 192)".into(),
            scanners: 12,
            channels_per_scanner: 16,
            banks: 30,
            scenes_per_bank: 8,
            chases: 6,
            midi: MidiMap::default(),
        }
    }
}

impl ConsoleProfile {
    /// Luci3D Player (ESP32): un universo DMX intero, 32 "scanner" da 16 canali.
    /// Banchi, scene, chase e mappa MIDI restano quelli della 192W, così lo stesso file MIDI
    /// va bene per tutte e due.
    pub fn player() -> Self {
        Self { name: PLAYER_NAME.into(), scanners: 32, ..Self::default() }
    }
    pub fn is_player(&self) -> bool {
        self.name == PLAYER_NAME
    }
}

pub const PLAYER_NAME: &str = "Luci3D Player (ESP32)";

/// Cosa richiama un cue sulla centralina
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "tipo")]
pub enum Trigger {
    Scene { bank: u8, scene: u8 },
    Chase { n: u8 },
    Blackout,
}

impl Trigger {
    pub fn label(&self) -> String {
        match self {
            Trigger::Scene { bank, scene } => format!("B{bank}·S{scene}"),
            Trigger::Chase { n } => format!("Chase {n}"),
            Trigger::Blackout => "Blackout".into(),
        }
    }
}

impl ConsoleProfile {
    pub fn total_channels(&self) -> usize {
        self.scanners as usize * self.channels_per_scanner as usize
    }

    /// Nota MIDI (0–127) che richiama il trigger, se la centralina lo raggiunge via MIDI
    pub fn note_for(&self, t: Trigger) -> Option<u8> {
        let m = &self.midi;
        let n: i32 = match t {
            Trigger::Scene { bank, scene } => {
                if let Some(o) = m.overrides.iter().find(|o| o.0 == bank && o.1 == scene) {
                    return Some(o.2.min(127));
                }
                if bank == 0 || scene == 0 || bank > m.banks_via_midi || scene > self.scenes_per_bank {
                    return None;
                }
                m.scene_note_base as i32
                    + (bank as i32 - 1) * self.scenes_per_bank as i32
                    + (scene as i32 - 1)
            }
            Trigger::Chase { n } => {
                if n == 0 || n > self.chases {
                    return None;
                }
                m.chase_note_base as i32 + n as i32 - 1
            }
            Trigger::Blackout => m.blackout_note as i32,
        };
        (0..=127).contains(&n).then_some(n as u8)
    }

    /// Cosa richiama una nota MIDI (l'inverso di `note_for`). Prima le eccezioni, poi blackout
    /// e chase (impostati a mano nel profilo), infine le scene della formula.
    pub fn trigger_for(&self, note: u8) -> Option<Trigger> {
        let m = &self.midi;
        if let Some(o) = m.overrides.iter().find(|o| o.2 == note) {
            return Some(Trigger::Scene { bank: o.0, scene: o.1 });
        }
        if note == m.blackout_note {
            return Some(Trigger::Blackout);
        }
        if note >= m.chase_note_base && (note - m.chase_note_base) < self.chases {
            return Some(Trigger::Chase { n: note - m.chase_note_base + 1 });
        }
        let spb = self.scenes_per_bank.max(1);
        let rel = note.checked_sub(m.scene_note_base)?;
        let t = Trigger::Scene { bank: rel / spb + 1, scene: rel % spb + 1 };
        (self.note_for(t) == Some(note)).then_some(t)
    }

    /// Nome della nota come negli appunti scritti sulla tastiera: "1 DO", "2 SIb"…
    /// L'ottava 1 è quella del DO da cui parte banco 1 · scena 1.
    pub fn note_name(&self, note: u8) -> String {
        const NAMES: [&str; 12] = ["DO", "DO#", "RE", "MIb", "MI", "FA", "FA#", "SOL", "SOL#", "LA", "SIb", "SI"];
        let base_c = (self.midi.scene_note_base / 12) as i32 * 12;
        let oct = (note as i32 - base_c).div_euclid(12) + 1;
        format!("{oct} {}", NAMES[(note % 12) as usize])
    }

    /// Scanner (1-based) e fader (1-based) di un canale DMX (1-based)
    pub fn scanner_fader(&self, channel: usize) -> (usize, usize) {
        let c = self.channels_per_scanner.max(1) as usize;
        ((channel - 1) / c + 1, (channel - 1) % c + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mappa_predefinita() {
        let p = ConsoleProfile::default();
        assert_eq!(p.note_for(Trigger::Scene { bank: 1, scene: 1 }), Some(0));
        assert_eq!(p.note_for(Trigger::Scene { bank: 2, scene: 3 }), Some(10));
        assert_eq!(p.note_for(Trigger::Scene { bank: 15, scene: 8 }), Some(119));
        assert_eq!(p.note_for(Trigger::Scene { bank: 16, scene: 1 }), None);
        assert_eq!(p.note_for(Trigger::Chase { n: 6 }), Some(125));
        assert_eq!(p.note_for(Trigger::Blackout), Some(126));
        assert_eq!(p.scanner_fader(17), (2, 1));
        // Come negli appunti: B1·S8 = 1 SOL, B2·S1 = 1 SOL#, B2·S5 = 2 DO, B4·S1 = 3 DO
        let n = |b, s| p.note_name(p.note_for(Trigger::Scene { bank: b, scene: s }).unwrap());
        assert_eq!(n(1, 8), "1 SOL");
        assert_eq!(n(2, 1), "1 SOL#");
        assert_eq!(n(2, 5), "2 DO");
        assert_eq!(n(3, 8), "2 SI");
        assert_eq!(n(4, 1), "3 DO");
    }

    #[test]
    fn nota_e_ritorno() {
        for base in [0u8, 36] {
            let mut p = ConsoleProfile::default();
            p.midi.scene_note_base = base;
            for note in 0..=127u8 {
                if let Some(t) = p.trigger_for(note) {
                    assert_eq!(p.note_for(t), Some(note), "base {base}, nota {note}");
                }
            }
            assert_eq!(p.trigger_for(base + 10), Some(Trigger::Scene { bank: 2, scene: 3 }));
            assert_eq!(p.trigger_for(126), Some(Trigger::Blackout));
            assert_eq!(p.trigger_for(121), Some(Trigger::Chase { n: 2 }));
        }
        let mut p = ConsoleProfile::default();
        p.midi.scene_note_base = 36;
        assert_eq!(p.trigger_for(35), None);
    }

    #[test]
    fn eccezioni() {
        let mut p = ConsoleProfile::default();
        p.midi.overrides.push((20, 1, 101));
        assert_eq!(p.note_for(Trigger::Scene { bank: 20, scene: 1 }), Some(101));
    }
}
