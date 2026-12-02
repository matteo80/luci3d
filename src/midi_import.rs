//! Lettura di un file MIDI (per esempio quello usato sul B.Beat) per rimettere i richiami sulla timeline.
//!
//! Le note del canale scelto diventano richiami con la mappa della centralina (l'inverso
//! dell'esportazione). Il tick 0 del file è l'inizio dell'audio, come nei file che esporta Luci3D.

use crate::model::console::{ConsoleProfile, Trigger};
use crate::model::tempo::{TempoChange, TempoMap};
use crate::model::Cue;
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

pub struct MidiFile {
    pub ppq: u16,
    /// Cambi di tempo (tick, bpm) in ordine; il primo è al tick 0
    pub tempos: Vec<(u64, f64)>,
    /// Quarti per battuta dal segno di tempo iniziale, se c'è
    pub beats_per_bar: Option<u32>,
    /// Note suonate: (tick, canale 1–16, nota)
    pub notes: Vec<(u64, u8, u8)>,
    /// Marker del file: (tick, testo)
    pub markers: Vec<(u64, String)>,
}

pub fn read(bytes: &[u8]) -> Result<MidiFile, String> {
    let smf = Smf::parse(bytes).map_err(|e| format!("file MIDI non valido ({e})"))?;
    let ppq = match smf.header.timing {
        Timing::Metrical(t) => t.as_int().max(1),
        Timing::Timecode(..) => return Err("file MIDI con tempo SMPTE: non supportato".into()),
    };
    let mut tempos = Vec::new();
    let mut sig = None;
    let mut notes = Vec::new();
    let mut markers = Vec::new();
    for track in &smf.tracks {
        let mut tick = 0u64;
        for e in track {
            tick += e.delta.as_int() as u64;
            match e.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    // al millesimo: i microsecondi del file danno 140,00014 invece di 140
                    let bpm = 60_000_000.0 / us.as_int().max(1) as f64;
                    tempos.push((tick, (bpm * 1000.0).round() / 1000.0));
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(num, den_pow, ..)) if sig.is_none() && tick == 0 => {
                    // Quarti per battuta: 4/4 = 4, 3/4 = 3, 6/8 = 3, 2/2 = 4
                    let q = num as u32 * 4;
                    let d = 1u32 << den_pow.min(6);
                    if q % d == 0 && q / d > 0 {
                        sig = Some(q / d);
                    }
                }
                TrackEventKind::Meta(MetaMessage::Marker(t)) => {
                    let s = String::from_utf8_lossy(t).trim().to_string();
                    if !s.is_empty() {
                        markers.push((tick, s));
                    }
                }
                TrackEventKind::Midi { channel, message: MidiMessage::NoteOn { key, vel } } if vel.as_int() > 0 => {
                    notes.push((tick, channel.as_int() + 1, key.as_int()));
                }
                _ => {}
            }
        }
    }
    tempos.sort_by_key(|t| t.0);
    if tempos.first().is_none_or(|t| t.0 > 0) {
        tempos.insert(0, (0, 120.0)); // valore predefinito dello standard MIDI
    }
    // A parità di tick vale l'ultimo cambio
    tempos.dedup_by(|b, a| {
        if a.0 == b.0 {
            a.1 = b.1;
            true
        } else {
            false
        }
    });
    notes.sort_by_key(|n| n.0);
    notes.dedup();
    markers.sort_by_key(|m| m.0);
    Ok(MidiFile { ppq, tempos, beats_per_bar: sig, notes, markers })
}

/// Risultato della conversione delle note in richiami
#[derive(Debug, Default)]
pub struct Converted {
    pub cues: Vec<Cue>,
    /// Note che la mappa non conosce: (nota, quante volte)
    pub unknown: Vec<(u8, usize)>,
}

impl MidiFile {
    /// Canali che hanno note: (canale 1–16, quante note)
    pub fn channels(&self) -> Vec<(u8, usize)> {
        let mut v: Vec<(u8, usize)> = Vec::new();
        for n in &self.notes {
            match v.iter_mut().find(|c| c.0 == n.1) {
                Some(c) => c.1 += 1,
                None => v.push((n.1, 1)),
            }
        }
        v.sort_by_key(|c| c.0);
        v
    }

    pub fn beat_of(&self, tick: u64) -> f64 {
        tick as f64 / self.ppq as f64
    }

    /// Mappa del tempo del file: battito 0 all'inizio (0 s)
    pub fn tempo_map(&self, beats_per_bar: u32) -> TempoMap {
        TempoMap {
            bpm: self.tempos[0].1,
            offset_s: 0.0,
            beats_per_bar: self.beats_per_bar.unwrap_or(beats_per_bar),
            changes: self.tempos[1..].iter().map(|&(t, bpm)| TempoChange { beat: self.beat_of(t), bpm }).collect(),
        }
    }

    /// Secondi dall'inizio del file
    pub fn tick_to_sec(&self, tick: u64) -> f64 {
        self.tempo_map(4).beat_to_sec(self.beat_of(tick))
    }

    /// Note del canale indicato → richiami; `beat` converte il tick nella posizione sulla timeline
    pub fn convert(&self, channel: u8, console: &ConsoleProfile, beat: impl Fn(u64) -> f64) -> Converted {
        let mut out = Converted::default();
        for &(tick, ch, note) in &self.notes {
            if ch != channel {
                continue;
            }
            match console.trigger_for(note) {
                Some(t) => out.cues.push(Cue::new(beat(tick), t)),
                None => match out.unknown.iter_mut().find(|u| u.0 == note) {
                    Some(u) => u.1 += 1,
                    None => out.unknown.push((note, 1)),
                },
            }
        }
        out.unknown.sort_by_key(|u| u.0);
        out
    }

    /// Quante note del canale la mappa non riconosce, con la base indicata
    pub fn unknown_with_base(&self, channel: u8, console: &ConsoleProfile, base: u8) -> usize {
        let mut c = console.clone();
        c.midi.scene_note_base = base;
        self.notes.iter().filter(|n| n.1 == channel && c.trigger_for(n.2).is_none()).count()
    }
}

/// Riepilogo dei richiami: "12 scene, 2 blackout, 1 chase"
pub fn summary(cues: &[Cue]) -> String {
    let (mut s, mut b, mut c) = (0, 0, 0);
    for cue in cues {
        match cue.trigger {
            Trigger::Scene { .. } => s += 1,
            Trigger::Blackout => b += 1,
            Trigger::Chase { .. } => c += 1,
        }
    }
    let mut parts = vec![format!("{s} scene")];
    if b > 0 {
        parts.push(format!("{b} blackout"));
    }
    if c > 0 {
        parts.push(format!("{c} chase"));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::midi::{build, SmfType};
    use crate::model::Project;

    /// Quello che Luci3D esporta, reimportato, torna uguale
    #[test]
    fn esporta_e_reimporta() {
        let mut p = Project::default();
        p.tempo.bpm = 100.0;
        p.tempo.changes.push(TempoChange { beat: 16.0, bpm: 140.0 });
        p.console.midi.channel = 3;
        p.console.midi.scene_note_base = 36;
        p.cues.push(Cue::new(0.0, Trigger::Scene { bank: 1, scene: 1 }));
        p.cues.push(Cue::new(4.5, Trigger::Scene { bank: 3, scene: 7 }));
        p.cues.push(Cue::new(20.0, Trigger::Chase { n: 2 }));
        p.cues.push(Cue::new(24.0, Trigger::Blackout));
        for ty in [SmfType::Single, SmfType::Multi] {
            let (bytes, _) = build(&p, ty);
            let f = read(&bytes).unwrap();
            assert_eq!(f.channels(), vec![(3, 4)]);
            let tm = f.tempo_map(4);
            assert_eq!(tm.bpm, 100.0);
            assert_eq!(tm.changes, p.tempo.changes);
            let c = f.convert(3, &p.console, |t| f.beat_of(t));
            assert!(c.unknown.is_empty());
            assert_eq!(c.cues, p.cues);
            // Con la base sbagliata le note delle scene non tornano
            assert_eq!(f.unknown_with_base(3, &p.console, 36), 0);
            // Posizione per secondi su un'altra mappa del tempo
            let sec = f.tick_to_sec(f.notes[1].0);
            assert!((sec - p.tempo.beat_to_sec(4.5)).abs() < 1e-6);
        }
        assert_eq!(summary(&p.cues), "2 scene, 1 blackout, 1 chase");
    }
}
