//! Esportazione dei cue in un file MIDI standard (SMF) per il B.Beat o un DAW.
//!
//! Il tick 0 coincide con l'inizio dell'audio: così, partendo insieme, audio e MIDI restano a tempo.
//! Se il battito 0 non cade a 0 s, la griglia MIDI è spostata della stessa quantità
//! (le battute nel DAW possono quindi non coincidere con quelle del brano).

use crate::model::Project;
use midly::num::{u15, u24, u28, u4, u7};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

pub const PPQ: u16 = 480;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmfType {
    /// Una sola traccia (la più compatibile)
    Single,
    /// Traccia tempo + traccia luci
    Multi,
}

#[derive(Debug, Default)]
pub struct ExportReport {
    pub notes: usize,
    /// Cue non esportati perché la centralina non li raggiunge via MIDI
    pub skipped: Vec<String>,
}

/// Evento con tempo assoluto in tick
struct Abs<'a> {
    tick: u64,
    /// ordine a parità di tick: meta, note off, note on
    order: u8,
    kind: TrackEventKind<'a>,
}

fn to_track(mut evs: Vec<Abs<'_>>) -> Vec<TrackEvent<'_>> {
    evs.sort_by_key(|e| (e.tick, e.order));
    let mut out = Vec::with_capacity(evs.len() + 1);
    let mut last = 0u64;
    for e in evs {
        out.push(TrackEvent { delta: u28::new((e.tick - last) as u32), kind: e.kind });
        last = e.tick;
    }
    out.push(TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) });
    out
}

pub fn build(project: &Project, ty: SmfType) -> (Vec<u8>, ExportReport) {
    let tm = &project.tempo;
    // Battito del progetto che corrisponde al tick 0 (inizio audio)
    let origin = tm.sec_to_beat(0.0);
    let tick_of = |beat: f64| -> u64 { ((beat - origin) * PPQ as f64).round().max(0.0) as u64 };

    let mut tempo_evs = Vec::new();
    for (i, (beat, bpm)) in tm.tempo_points().into_iter().enumerate() {
        let tick = if i == 0 { 0 } else { tick_of(beat) };
        let us = (60_000_000.0 / bpm).round().clamp(1.0, 16_777_215.0) as u32;
        tempo_evs.push(Abs { tick, order: 0, kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us))) });
    }
    tempo_evs.push(Abs {
        tick: 0,
        order: 0,
        kind: TrackEventKind::Meta(MetaMessage::TimeSignature(tm.beats_per_bar.clamp(1, 255) as u8, 2, 24, 8)),
    });

    let mut report = ExportReport::default();
    let m = &project.console.midi;
    let ch = u4::new(m.channel.clamp(1, 16) - 1);
    let len = (PPQ as u64 / 4) * m.note_len_16th.max(1) as u64;
    let mut note_evs = Vec::new();
    let mut cues = project.cues.clone();
    cues.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    for (i, cue) in cues.iter().enumerate() {
        let Some(note) = project.console.note_for(cue.trigger) else {
            report.skipped.push(format!("{} a {}", cue.trigger.label(), tm.bar_beat_label(cue.beat)));
            continue;
        };
        let on = tick_of(cue.beat);
        // La nota non deve sovrapporsi al cue successivo
        let next = cues.get(i + 1).map(|c| tick_of(c.beat)).unwrap_or(u64::MAX);
        let off = (on + len).min(next.max(on + 1));
        let key = u7::new(note);
        note_evs.push(Abs {
            tick: on,
            order: 2,
            kind: TrackEventKind::Midi {
                channel: ch,
                message: MidiMessage::NoteOn { key, vel: u7::new(m.velocity.clamp(1, 127)) },
            },
        });
        note_evs.push(Abs {
            tick: off,
            order: 1,
            kind: TrackEventKind::Midi { channel: ch, message: MidiMessage::NoteOff { key, vel: u7::new(0) } },
        });
        report.notes += 1;
    }

    let name: &[u8] = b"Luci DMX";
    let smf = match ty {
        SmfType::Single => {
            let mut all = tempo_evs;
            all.push(Abs { tick: 0, order: 0, kind: TrackEventKind::Meta(MetaMessage::TrackName(name)) });
            all.extend(note_evs);
            Smf { header: Header::new(Format::SingleTrack, Timing::Metrical(u15::new(PPQ))), tracks: vec![to_track(all)] }
        }
        SmfType::Multi => {
            note_evs.push(Abs { tick: 0, order: 0, kind: TrackEventKind::Meta(MetaMessage::TrackName(name)) });
            Smf {
                header: Header::new(Format::Parallel, Timing::Metrical(u15::new(PPQ))),
                tracks: vec![to_track(tempo_evs), to_track(note_evs)],
            }
        }
    };
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes).expect("scrittura in memoria");
    (bytes, report)
}

/// Progetto di prova: richiama in sequenza le scene dei banchi indicati, una ogni battuta a 120 BPM,
/// poi il blackout. Serve a verificare la mappa MIDI con il B.Beat e la centralina.
pub fn test_project(base: &Project, banks: u8) -> Project {
    use crate::model::console::Trigger;
    let mut p = Project { console: base.console.clone(), ..Default::default() };
    p.title = "Prova mappa MIDI".into();
    let mut beat = 0.0;
    for bank in 1..=banks {
        for scene in 1..=p.console.scenes_per_bank {
            p.cues.push(crate::model::Cue { beat, trigger: Trigger::Scene { bank, scene } });
            beat += 4.0;
        }
    }
    p.cues.push(crate::model::Cue { beat, trigger: Trigger::Blackout });
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::console::Trigger;
    use crate::model::Cue;

    fn notes(bytes: &[u8]) -> Vec<(u64, bool, u8, u8)> {
        let smf = Smf::parse(bytes).unwrap();
        let mut v = Vec::new();
        for t in &smf.tracks {
            let mut tick = 0u64;
            for e in t {
                tick += e.delta.as_int() as u64;
                if let TrackEventKind::Midi { channel, message } = e.kind {
                    match message {
                        MidiMessage::NoteOn { key, .. } => v.push((tick, true, key.as_int(), channel.as_int())),
                        MidiMessage::NoteOff { key, .. } => v.push((tick, false, key.as_int(), channel.as_int())),
                        _ => {}
                    }
                }
            }
        }
        v
    }

    #[test]
    fn esporta_e_rilegge() {
        let mut p = Project::default();
        p.tempo.bpm = 120.0;
        p.tempo.offset_s = 0.5; // un quarto a 120 bpm
        p.console.midi.channel = 2;
        p.cues.push(Cue { beat: 0.0, trigger: Trigger::Scene { bank: 1, scene: 1 } });
        p.cues.push(Cue { beat: 4.0, trigger: Trigger::Scene { bank: 2, scene: 3 } });
        p.cues.push(Cue { beat: 4.1, trigger: Trigger::Blackout });
        p.cues.push(Cue { beat: 8.0, trigger: Trigger::Scene { bank: 30, scene: 1 } });
        for ty in [SmfType::Single, SmfType::Multi] {
            let (bytes, rep) = build(&p, ty);
            assert_eq!(rep.notes, 3);
            assert_eq!(rep.skipped.len(), 1);
            let n = notes(&bytes);
            assert_eq!(n[0], (480, true, 0, 1));
            assert_eq!(n[1], (600, false, 0, 1));
            assert!(n.contains(&(2400, true, 10, 1)));
            // nota accorciata per non sovrapporsi al blackout
            assert!(n.contains(&(2448, false, 10, 1)));
            assert!(n.contains(&(2448, true, 126, 1)));
        }
    }
}
