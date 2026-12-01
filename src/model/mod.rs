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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salva_e_ricarica() {
        let mut p = Project::default();
        p.scene_mut(1, 2).values[0] = 200;
        p.cues.push(Cue { beat: 4.0, trigger: Trigger::Scene { bank: 1, scene: 2 } });
        p.cues.push(Cue { beat: 8.0, trigger: Trigger::Blackout });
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
}
