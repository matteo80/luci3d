//! Corpi luce (fixture) posizionati sul palco e significato dei loro canali DMX.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Role {
    Dimmer,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Strobe,
    Pan,
    Tilt,
    Fog,
    /// Pan/Tilt fini (16 bit)
    PanFine,
    TiltFine,
    /// Velocità dei motori pan/tilt
    Speed,
    /// Colori o salti di colore preimpostati
    Macro,
    /// Programmi automatici / attivazione a suono
    Program,
    Reset,
    Other,
}

impl Role {
    pub const ALL: [Role; 17] = [
        Role::Dimmer,
        Role::Red,
        Role::Green,
        Role::Blue,
        Role::White,
        Role::Amber,
        Role::Strobe,
        Role::Pan,
        Role::Tilt,
        Role::Fog,
        Role::PanFine,
        Role::TiltFine,
        Role::Speed,
        Role::Macro,
        Role::Program,
        Role::Reset,
        Role::Other,
    ];

    pub fn short(&self) -> &'static str {
        match self {
            Role::Dimmer => "Dim",
            Role::Red => "R",
            Role::Green => "G",
            Role::Blue => "B",
            Role::White => "W",
            Role::Amber => "A",
            Role::Strobe => "Strb",
            Role::Pan => "Pan",
            Role::Tilt => "Tilt",
            Role::Fog => "Fumo",
            Role::PanFine => "PanF",
            Role::TiltFine => "TiltF",
            Role::Speed => "Vel",
            Role::Macro => "Macro",
            Role::Program => "Prog",
            Role::Reset => "Reset",
            Role::Other => "—",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fixture {
    pub name: String,
    /// Primo canale DMX (1-based)
    pub address: u16,
    pub roles: Vec<Role>,
    /// Posizione sul palco in metri: x (sinistra→destra), y (altezza), z (fondo→proscenio)
    pub pos: [f32; 3],
    /// Direzione a riposo: rotazione orizzontale e inclinazione verso il basso, in gradi
    #[serde(default)]
    pub aim: [f32; 2],
    /// Modello e modalità (se importato da QLC+)
    #[serde(default)]
    pub model: String,
    /// Nomi dei canali (se importato), mostrati sotto i fader
    #[serde(default)]
    pub channel_names: Vec<String>,
    /// Fasce di valori per canale (es. dimmer 8–134, strobo 135–239): vuoto = lineare
    #[serde(default)]
    pub caps: Vec<Vec<Cap>>,
    /// Escursione di pan e tilt in gradi
    #[serde(default = "default_pan")]
    pub pan_max: f32,
    #[serde(default = "default_tilt")]
    pub tilt_max: f32,
    /// Come è montata: americana, asta o pavimento (Auto = dall'altezza)
    #[serde(default)]
    pub mount: Mount,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Mount {
    /// Americana sopra 1,2 m, altrimenti a terra
    #[default]
    Auto,
    Truss,
    Stand,
    Floor,
}

impl Mount {
    pub const ALL: [Mount; 4] = [Mount::Auto, Mount::Truss, Mount::Stand, Mount::Floor];
    pub fn label(&self) -> &'static str {
        match self {
            Mount::Auto => "Automatico",
            Mount::Truss => "Americana",
            Mount::Stand => "Asta (treppiede)",
            Mount::Floor => "Pavimento",
        }
    }
}

impl Fixture {
    /// Supporto effettivo (Auto risolto in base all'altezza)
    pub fn effective_mount(&self) -> Mount {
        match self.mount {
            Mount::Auto if self.pos[1] > 1.2 => Mount::Truss,
            Mount::Auto => Mount::Floor,
            m => m,
        }
    }
}

fn default_pan() -> f32 {
    540.0
}
fn default_tilt() -> f32 {
    270.0
}

impl Default for Fixture {
    fn default() -> Self {
        Self {
            name: String::new(),
            address: 1,
            roles: vec![Role::Dimmer],
            pos: [0.0, 3.0, 0.0],
            aim: [0.0, 20.0],
            model: String::new(),
            channel_names: Vec::new(),
            caps: Vec::new(),
            pan_max: default_pan(),
            tilt_max: default_tilt(),
            mount: Mount::Auto,
        }
    }
}

/// Cosa fa una fascia di valori di un canale dimmer/otturatore
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum CapKind {
    /// Luce spenta
    Closed,
    /// Dimmer dalla fascia minima (0 %) alla massima (100 %)
    Dimmer,
    /// Luce piena con strobo da lento a veloce
    Strobe,
    /// Luce piena
    Open,
    Other,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Cap {
    pub min: u8,
    pub max: u8,
    pub kind: CapKind,
}

/// Modelli pronti
pub fn presets() -> Vec<(&'static str, Vec<Role>)> {
    use Role::*;
    vec![
        ("PAR RGB (3 ch)", vec![Red, Green, Blue]),
        ("PAR Dim+RGB (4 ch)", vec![Dimmer, Red, Green, Blue]),
        ("PAR RGBW (4 ch)", vec![Red, Green, Blue, White]),
        ("PAR Dim+RGBW+Strobo (6 ch)", vec![Dimmer, Red, Green, Blue, White, Strobe]),
        ("PAR Dim+RGB+Strobo (5 ch)", vec![Dimmer, Red, Green, Blue, Strobe]),
        ("Testa mobile Pan/Tilt/Dim/RGB (6 ch)", vec![Pan, Tilt, Dimmer, Red, Green, Blue]),
        ("Dimmer (1 ch)", vec![Dimmer]),
        ("Strobo (2 ch)", vec![Dimmer, Strobe]),
        ("Macchina del fumo (1 ch)", vec![Fog]),
    ]
}

/// Stato visivo di una fixture calcolato dai valori DMX
#[derive(Clone, Copy, Debug, Default)]
pub struct FixtureState {
    /// Colore emesso 0..1 (già moltiplicato per il dimmer)
    pub rgb: [f32; 3],
    pub intensity: f32,
    pub strobe: f32,
    pub pan: Option<f32>,
    pub tilt: Option<f32>,
    pub fog: f32,
}

impl Fixture {
    /// Etichetta del canale k (0-based) della luce
    pub fn channel_label(&self, k: usize) -> String {
        match self.channel_names.get(k) {
            Some(n) if !n.is_empty() => n.clone(),
            _ => self.roles.get(k).map(|r| r.short().to_string()).unwrap_or_default(),
        }
    }

    /// Valore 0..1 del canale k interpretato con le sue fasce: (intensità, strobo)
    fn shutter(&self, k: usize, raw: u8) -> Option<(f32, f32)> {
        let caps = self.caps.get(k).filter(|c| !c.is_empty())?;
        let c = caps.iter().find(|c| raw >= c.min && raw <= c.max)?;
        let frac = if c.max > c.min { (raw - c.min) as f32 / (c.max - c.min) as f32 } else { 1.0 };
        Some(match c.kind {
            CapKind::Closed => (0.0, 0.0),
            CapKind::Dimmer => (frac, 0.0),
            CapKind::Strobe => (1.0, frac.max(0.06)),
            CapKind::Open | CapKind::Other => (1.0, 0.0),
        })
    }

    pub fn last_channel(&self) -> u16 {
        self.address + self.roles.len().max(1) as u16 - 1
    }

    pub fn state(&self, dmx: &[u8]) -> FixtureState {
        let get = |i: usize| -> f32 {
            let ch = self.address as usize + i;
            dmx.get(ch.wrapping_sub(1)).copied().unwrap_or(0) as f32 / 255.0
        };
        let (mut r, mut g, mut b) = (0.0f32, 0.0f32, 0.0f32);
        let mut dimmer: Option<f32> = None;
        let mut has_color = false;
        let mut s = FixtureState::default();
        for (i, role) in self.roles.iter().enumerate() {
            let v = get(i);
            match role {
                Role::Dimmer => match self.shutter(i, (v * 255.0).round() as u8) {
                    Some((d, st)) => {
                        dimmer = Some(dimmer.unwrap_or(1.0) * d);
                        s.strobe = s.strobe.max(st);
                    }
                    None => dimmer = Some(dimmer.unwrap_or(1.0) * v),
                },
                Role::Red => {
                    r += v;
                    has_color = true
                }
                Role::Green => {
                    g += v;
                    has_color = true
                }
                Role::Blue => {
                    b += v;
                    has_color = true
                }
                Role::White => {
                    r += v;
                    g += v;
                    b += v;
                    has_color = true
                }
                Role::Amber => {
                    r += v;
                    g += v * 0.55;
                    has_color = true
                }
                Role::Strobe => match self.shutter(i, (v * 255.0).round() as u8) {
                    // Canale otturatore con fasce: può anche chiudere la luce
                    Some((d, st)) => {
                        dimmer = Some(dimmer.unwrap_or(1.0) * d);
                        s.strobe = s.strobe.max(st);
                    }
                    None => s.strobe = v,
                },
                Role::Pan => s.pan = Some(v + s.pan.unwrap_or(0.0)),
                Role::Tilt => s.tilt = Some(v + s.tilt.unwrap_or(0.0)),
                Role::PanFine => s.pan = Some(s.pan.unwrap_or(0.0) + v / 256.0),
                Role::TiltFine => s.tilt = Some(s.tilt.unwrap_or(0.0) + v / 256.0),
                Role::Fog => s.fog = v,
                Role::Speed | Role::Macro | Role::Program | Role::Reset | Role::Other => {}
            }
        }
        if !has_color {
            // Solo dimmer: luce bianca calda
            let d = dimmer.unwrap_or(0.0);
            r = d;
            g = d * 0.85;
            b = d * 0.6;
        } else if let Some(d) = dimmer {
            r *= d;
            g *= d;
            b *= d;
        }
        s.rgb = [r.min(1.0), g.min(1.0), b.min(1.0)];
        s.intensity = s.rgb[0].max(s.rgb[1]).max(s.rgb[2]);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stato_colore_con_dimmer() {
        let f = Fixture {
            name: "p".into(),
            address: 17,
            roles: vec![Role::Dimmer, Role::Red, Role::Green, Role::Blue],
            pos: [0.0; 3],
            aim: [0.0; 2],
            ..Default::default()
        };
        let mut dmx = vec![0u8; 192];
        dmx[16] = 255;
        dmx[17] = 255;
        let s = f.state(&dmx);
        assert_eq!(s.rgb, [1.0, 0.0, 0.0]);
        assert_eq!(f.last_channel(), 20);
    }
}
