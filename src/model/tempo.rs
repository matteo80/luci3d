//! Mappa del tempo: converte battiti (quarti) ↔ secondi dell'audio.
//!
//! Il battito 0 è il primo quarto della battuta 1 e cade a `offset_s` secondi dall'inizio
//! dell'audio. Prima del battito 0 vale il BPM iniziale (pre-roll con battiti negativi).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TempoChange {
    /// Battito (in quarti, dal battito 0) da cui vale il nuovo tempo
    pub beat: f64,
    pub bpm: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TempoMap {
    pub bpm: f64,
    /// Secondi dell'audio in cui cade il battito 0 (battuta 1, quarto 1)
    pub offset_s: f64,
    /// Quarti per battuta (tempo in chiave n/4)
    pub beats_per_bar: u32,
    #[serde(default)]
    pub changes: Vec<TempoChange>,
}

impl Default for TempoMap {
    fn default() -> Self {
        Self { bpm: 120.0, offset_s: 0.0, beats_per_bar: 4, changes: Vec::new() }
    }
}

impl TempoMap {
    /// Segmenti (battito iniziale, bpm) ordinati, il primo parte da -∞ (rappresentato da 0)
    fn segments(&self) -> Vec<(f64, f64)> {
        let mut segs = vec![(0.0, self.bpm.max(1.0))];
        let mut ch: Vec<_> = self.changes.iter().filter(|c| c.beat > 0.0).cloned().collect();
        ch.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        for c in ch {
            segs.push((c.beat, c.bpm.max(1.0)));
        }
        segs
    }

    pub fn beat_to_sec(&self, beat: f64) -> f64 {
        let segs = self.segments();
        if beat <= 0.0 {
            return self.offset_s + beat * 60.0 / segs[0].1;
        }
        let mut t = self.offset_s;
        for (i, &(start, bpm)) in segs.iter().enumerate() {
            let end = segs.get(i + 1).map(|s| s.0).unwrap_or(f64::INFINITY);
            if beat <= end {
                return t + (beat - start) * 60.0 / bpm;
            }
            t += (end - start) * 60.0 / bpm;
        }
        t
    }

    pub fn sec_to_beat(&self, sec: f64) -> f64 {
        let segs = self.segments();
        let rel = sec - self.offset_s;
        if rel <= 0.0 {
            return rel * segs[0].1 / 60.0;
        }
        let mut t = 0.0;
        for (i, &(start, bpm)) in segs.iter().enumerate() {
            let end = segs.get(i + 1).map(|s| s.0).unwrap_or(f64::INFINITY);
            let dur = (end - start) * 60.0 / bpm;
            if rel <= t + dur {
                return start + (rel - t) * bpm / 60.0;
            }
            t += dur;
        }
        0.0
    }

    /// BPM in vigore al battito indicato
    pub fn bpm_at(&self, beat: f64) -> f64 {
        self.segments().iter().rev().find(|s| beat >= s.0).map(|s| s.1).unwrap_or(self.bpm)
    }

    /// Cambi di tempo effettivi (battito, bpm), compreso quello iniziale
    pub fn tempo_points(&self) -> Vec<(f64, f64)> {
        self.segments()
    }

    /// "battuta.quarto" leggibile (1-based)
    pub fn bar_beat_label(&self, beat: f64) -> String {
        let bpb = self.beats_per_bar.max(1) as f64;
        let bar = (beat / bpb).floor();
        let q = beat - bar * bpb;
        let frac = q - q.floor();
        if frac.abs() < 1e-6 {
            format!("{}.{}", bar as i64 + 1, q.floor() as i64 + 1)
        } else {
            format!("{}.{}+{:.2}", bar as i64 + 1, q.floor() as i64 + 1, frac)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andata_e_ritorno_tempo_costante() {
        let m = TempoMap { bpm: 120.0, offset_s: 0.5, beats_per_bar: 4, changes: vec![] };
        assert!((m.beat_to_sec(0.0) - 0.5).abs() < 1e-9);
        assert!((m.beat_to_sec(4.0) - 2.5).abs() < 1e-9);
        assert!((m.beat_to_sec(-1.0) - 0.0).abs() < 1e-9);
        for b in [-1.0, 0.0, 3.3, 100.0] {
            assert!((m.sec_to_beat(m.beat_to_sec(b)) - b).abs() < 1e-9);
        }
    }

    #[test]
    fn cambi_di_tempo() {
        let m = TempoMap {
            bpm: 120.0,
            offset_s: 0.0,
            beats_per_bar: 4,
            changes: vec![TempoChange { beat: 8.0, bpm: 60.0 }],
        };
        assert!((m.beat_to_sec(8.0) - 4.0).abs() < 1e-9);
        assert!((m.beat_to_sec(10.0) - 6.0).abs() < 1e-9);
        assert!((m.sec_to_beat(6.0) - 10.0).abs() < 1e-9);
        assert_eq!(m.bpm_at(9.0), 60.0);
        assert_eq!(m.bar_beat_label(9.0), "3.2");
    }
}
