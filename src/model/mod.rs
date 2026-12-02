//! Dati del progetto: tempo, centralina, scene, fixture e cue sulla timeline.

pub mod console;
pub mod fixture;
pub mod qlc;
pub mod tempo;

use console::{ConsoleProfile, Trigger};
use fixture::Fixture;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tempo::TempoMap;

/// Copia di una scena memorizzata sulla centralina
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Scene {
    pub bank: u8,
    pub scene: u8,
    #[serde(default)]
    pub name: String,
    /// Valori dei canali 1..N (N = canali della centralina)
    pub values: Vec<u8>,
}

/// Contenuto di un chase, solo per l'anteprima (sulla centralina la velocità dipende dal fader Speed)
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Chase {
    pub n: u8,
    /// Passi: (banco, scena)
    pub steps: Vec<(u8, u8)>,
    /// Durata di ogni passo in quarti
    pub step_beats: f64,
}

/// Un richiamo sulla timeline
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cue {
    /// Posizione in quarti dal battito 0 (battuta 1)
    pub beat: f64,
    pub trigger: Trigger,
    /// Dissolvenza verso questo richiamo, in secondi (solo Luci3D Player; la 192W la ignora)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_s: f32,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Cue {
    pub fn new(beat: f64, trigger: Trigger) -> Self {
        Self { beat, trigger, fade_s: 0.0 }
    }
}

/// A chi è destinato il progetto dal vivo
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Destination {
    /// Centralina DMX 192W: scene programmate a mano, richiamate via MIDI
    #[default]
    Console,
    /// Luci3D Player (ESP32): scene caricate da Luci3D, dissolvenze, chase a tempo
    Player,
    /// Lo stesso file MIDI per tutte e due
    Both,
}

impl Destination {
    pub fn label(self) -> &'static str {
        match self {
            Destination::Console => "Centralina 192W",
            Destination::Player => "Luci3D Player",
            Destination::Both => "Entrambi",
        }
    }
    pub fn player(self) -> bool {
        self != Destination::Console
    }
    pub fn console(self) -> bool {
        self != Destination::Player
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub beat: f64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub title: String,
    /// Percorso dell'audio di riferimento (relativo al file di progetto se possibile)
    #[serde(default)]
    pub audio: Option<String>,
    pub tempo: TempoMap,
    pub console: ConsoleProfile,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub chases: Vec<Chase>,
    #[serde(default)]
    pub fixtures: Vec<Fixture>,
    #[serde(default)]
    pub cues: Vec<Cue>,
    #[serde(default)]
    pub sections: Vec<Section>,
    /// Dimensioni del palco in metri: larghezza, altezza, profondità
    #[serde(default = "default_stage")]
    pub stage: [f32; 3],
    /// Centralina, Luci3D Player o entrambi
    #[serde(default)]
    pub destination: Destination,
}

fn default_stage() -> [f32; 3] {
    [8.0, 4.0, 5.0]
}

impl Default for Project {
    fn default() -> Self {
        Self {
            title: "Nuovo brano".into(),
            audio: None,
            tempo: TempoMap::default(),
            console: ConsoleProfile::default(),
            scenes: Vec::new(),
            chases: Vec::new(),
            fixtures: Vec::new(),
            cues: Vec::new(),
            sections: Vec::new(),
            stage: default_stage(),
            destination: Destination::Console,
        }
    }
}

pub const PROJECT_EXT: &str = "luci3d";

impl Project {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("Lettura: {e}"))?;
        let mut p: Project = toml::from_str(&text).map_err(|e| format!("File non valido: {e}"))?;
        p.normalize();
        Ok(p)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| format!("Conversione: {e}"))?;
        std::fs::write(path, text).map_err(|e| format!("Scrittura: {e}"))
    }

    /// Mette in ordine i dati dopo un caricamento o una modifica
    pub fn normalize(&mut self) {
        let n = self.console.total_channels();
        for s in &mut self.scenes {
            s.values.resize(n, 0);
        }
        self.sort_cues();
    }

    pub fn sort_cues(&mut self) {
        self.cues.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        self.sections.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }

    /// Percorso assoluto dell'audio, risolto rispetto al file di progetto
    pub fn audio_path(&self, project_file: Option<&Path>) -> Option<PathBuf> {
        let a = PathBuf::from(self.audio.as_ref()?);
        if a.is_absolute() {
            return Some(a);
        }
        Some(project_file.and_then(|p| p.parent()).map(|d| d.join(&a)).unwrap_or(a))
    }

    pub fn scene(&self, bank: u8, scene: u8) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.bank == bank && s.scene == scene)
    }

    /// Scena (creata vuota se manca) da modificare
    pub fn scene_mut(&mut self, bank: u8, scene: u8) -> &mut Scene {
        let n = self.console.total_channels();
        if let Some(i) = self.scenes.iter().position(|s| s.bank == bank && s.scene == scene) {
            return &mut self.scenes[i];
        }
        self.scenes.push(Scene { bank, scene, name: String::new(), values: vec![0; n] });
        self.scenes.sort_by_key(|s| (s.bank, s.scene));
        let i = self.scenes.iter().position(|s| s.bank == bank && s.scene == scene).unwrap();
        &mut self.scenes[i]
    }

    pub fn chase(&self, n: u8) -> Option<&Chase> {
        self.chases.iter().find(|c| c.n == n)
    }

    /// Richiamo da mandare alla centralina durante il Play: `last` è il battito del fotogramma
    /// precedente (None alla partenza). Alla partenza o dopo un salto indietro si manda il richiamo
    /// attivo; poi l'ultimo dei richiami superati dalla testina.
    pub fn cue_to_send(&self, last: Option<f64>, beat: f64) -> Option<Trigger> {
        let eps = 1e-9;
        let from = match last {
            Some(l) if beat >= l - eps => l,
            _ => return self.cues.iter().rev().find(|c| c.beat <= beat + eps).map(|c| c.trigger),
        };
        self.cues.iter().rev().find(|c| c.beat > from + eps && c.beat <= beat + eps).map(|c| c.trigger)
    }

    /// Valori DMX in uscita al battito indicato (anteprima) e il cue attivo
    pub fn dmx_at(&self, beat: f64) -> (Vec<u8>, Option<&Cue>) {
        let n = self.console.total_channels();
        let cue = self.cues.iter().rev().find(|c| c.beat <= beat + 1e-9);
        let Some(cue) = cue else { return (vec![0; n], None) };
        let values = match cue.trigger {
            Trigger::Scene { bank, scene } => self.scene(bank, scene).map(|s| s.values.clone()),
            Trigger::Blackout => None,
            Trigger::Chase { n: cn } => self.chase(cn).and_then(|c| {
                if c.steps.is_empty() {
                    return None;
                }
                let step = ((beat - cue.beat) / c.step_beats.max(0.0625)).floor() as usize % c.steps.len();
                let (b, s) = c.steps[step];
                self.scene(b, s).map(|s| s.values.clone())
            }),
        };
        let mut v = values.unwrap_or_else(|| vec![0; n]);
        v.resize(n, 0);
        (v, Some(cue))
    }

    /// Come `dmx_at`, con le dissolvenze dei cue (come le fa il Luci3D Player): durante la
    /// dissolvenza i valori passano in modo lineare da quelli in uscita al momento del cue a quelli nuovi.
    pub fn dmx_at_faded(&self, beat: f64) -> (Vec<u8>, Option<&Cue>) {
        let (target, cue) = self.dmx_at(beat);
        let Some(c) = cue else { return (target, None) };
        if c.fade_s <= 0.0 {
            return (target, cue);
        }
        let elapsed = self.tempo.beat_to_sec(beat) - self.tempo.beat_to_sec(c.beat);
        let k = (elapsed / c.fade_s as f64).clamp(0.0, 1.0);
        if k >= 1.0 {
            return (target, cue);
        }
        // Stato appena prima del cue (a sua volta può essere a metà di una dissolvenza)
        let (from, _) = self.dmx_at_faded(c.beat - 1e-6);
        let v = target
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                let f = from.get(i).copied().unwrap_or(0) as f64;
                (f + (t as f64 - f) * k).round() as u8
            })
            .collect();
        (v, cue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salva_e_ricarica() {
        let mut p = Project::default();
        p.scene_mut(1, 2).values[0] = 200;
        p.cues.push(Cue::new(4.0, Trigger::Scene { bank: 1, scene: 2 }));
        p.cues.push(Cue::new(8.0, Trigger::Blackout));
        p.fixtures.push(Fixture {
            name: "PAR 1".into(),
            address: 1,
            roles: vec![fixture::Role::Dimmer],
            pos: [0.0, 3.0, 0.0],
            aim: [0.0, 45.0],
            ..Default::default()
        });
        let dir = std::env::temp_dir().join("luci3d_test_progetto.luci3d");
        p.save(&dir).unwrap();
        let q = Project::load(&dir).unwrap();
        assert_eq!(p, q);
        assert_eq!(q.dmx_at(5.0).0[0], 200);
        assert_eq!(q.dmx_at(9.0).0[0], 0);
        assert_eq!(q.dmx_at(1.0).1, None);
    }

    #[test]
    fn richiami_durante_il_play() {
        let mut p = Project::default();
        let s = |scene| Trigger::Scene { bank: 1, scene };
        p.cues.push(Cue::new(0.0, s(1)));
        p.cues.push(Cue::new(4.0, s(2)));
        p.cues.push(Cue::new(4.5, s(3)));
        assert_eq!(p.cue_to_send(None, -1.0), None); // prima del primo richiamo
        assert_eq!(p.cue_to_send(None, 2.0), Some(s(1))); // partenza a metà: quello attivo
        assert_eq!(p.cue_to_send(Some(2.0), 3.9), None);
        assert_eq!(p.cue_to_send(Some(3.9), 4.0), Some(s(2)));
        assert_eq!(p.cue_to_send(Some(4.0), 4.1), None); // già mandato
        assert_eq!(p.cue_to_send(Some(3.0), 5.0), Some(s(3))); // due superati insieme: l'ultimo
        assert_eq!(p.cue_to_send(Some(5.0), 1.0), Some(s(1))); // salto indietro
    }

    #[test]
    fn dissolvenze() {
        let mut p = Project::default(); // 120 BPM: un quarto = 0,5 s
        p.scene_mut(1, 1).values[0] = 200;
        p.scene_mut(1, 2).values[0] = 100;
        p.cues.push(Cue::new(0.0, Trigger::Scene { bank: 1, scene: 1 }));
        p.cues.push(Cue { fade_s: 2.0, ..Cue::new(4.0, Trigger::Scene { bank: 1, scene: 2 }) });
        assert_eq!(p.dmx_at_faded(3.9).0[0], 200);
        assert_eq!(p.dmx_at_faded(4.0).0[0], 200);
        assert_eq!(p.dmx_at_faded(6.0).0[0], 150); // 1 s su 2: metà strada
        assert_eq!(p.dmx_at_faded(8.0).0[0], 100);
        // Senza dissolvenze uguale a dmx_at
        assert_eq!(p.dmx_at(6.0).0[0], 100);
        // Dissolvenza che parte a metà di un'altra
        p.cues.push(Cue { fade_s: 2.0, ..Cue::new(6.0, Trigger::Blackout) });
        assert_eq!(p.dmx_at_faded(6.0).0[0], 150);
        assert_eq!(p.dmx_at_faded(8.0).0[0], 75);
        assert_eq!(p.dmx_at_faded(10.0).0[0], 0);
    }
}
