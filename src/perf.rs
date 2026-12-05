//! Prestazioni: qualità della vista 3D, tetto ai fotogrammi e prova automatica
//! (al primo avvio e dal menu Vista, come nei giochi).

use std::time::{Duration, Instant};

/// Impostazioni che pesano su processore e scheda video
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Risoluzione della vista 3D rispetto allo schermo (0,4–1)
    pub scale: f32,
    /// Antialiasing: campioni per pixel (1 = spento, 4 = acceso; wgpu garantisce solo questi due)
    pub msaa: u32,
    /// Tetto ai fotogrammi al secondo
    pub fps: u32,
    /// Spicchi di fasci e cerchi
    pub detail: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Alta,
    Media,
    Bassa,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Alta, Preset::Media, Preset::Bassa];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Alta => "Alta",
            Preset::Media => "Media",
            Preset::Bassa => "Bassa",
        }
    }

    pub fn quality(self) -> Quality {
        match self {
            Preset::Alta => Quality { scale: 1.0, msaa: 4, fps: 60, detail: 28 },
            Preset::Media => Quality { scale: 0.75, msaa: 4, fps: 40, detail: 20 },
            Preset::Bassa => Quality { scale: 0.6, msaa: 1, fps: 30, detail: 12 },
        }
    }
}

impl Default for Quality {
    fn default() -> Self {
        Preset::Alta.quality()
    }
}

impl Quality {
    /// Intervallo minimo tra due fotogrammi
    pub fn frame(&self) -> Duration {
        Duration::from_micros(1_000_000 / self.fps.clamp(15, 120) as u64)
    }

    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.quality() == *self)
    }

    /// Valori fuori misura (file scritto a mano) riportati nei limiti
    pub fn clamped(mut self) -> Self {
        self.scale = (self.scale * 20.0).round() / 20.0;
        self.scale = self.scale.clamp(0.4, 1.0);
        self.msaa = if self.msaa >= 4 { 4 } else { 1 };
        self.fps = self.fps.clamp(15, 120);
        self.detail = self.detail.clamp(8, 32);
        self
    }

    pub fn to_text(&self) -> String {
        format!("{}/{}/{}/{}", self.scale, self.msaa, self.fps, self.detail)
    }

    pub fn parse(s: &str) -> Option<Self> {
        let v: Vec<&str> = s.trim().split('/').collect();
        if v.len() != 4 {
            return None;
        }
        Some(
            Quality {
                scale: v[0].parse().ok()?,
                msaa: v[1].parse().ok()?,
                fps: v[2].parse().ok()?,
                detail: v[3].parse().ok()?,
            }
            .clamped(),
        )
    }
}

/// Media mobile del costo dei fotogrammi (per la finestra Prestazioni)
#[derive(Default)]
pub struct Meter {
    window_start: Option<Instant>,
    frames: u32,
    cpu: f32,
    view3d: f32,
    /// Ultimo secondo: (fotogrammi al secondo, ms di calcolo per fotogramma, ms della vista 3D)
    pub last: Option<(f32, f32, f32)>,
}

impl Meter {
    /// `cpu_ms`: calcolo del fotogramma precedente (senza l'attesa del tetto); `view3d_ms`: parte della vista 3D
    pub fn add(&mut self, cpu_ms: f32, view3d_ms: f32) -> Option<(f32, f32, f32)> {
        let start = *self.window_start.get_or_insert_with(Instant::now);
        self.frames += 1;
        self.cpu += cpu_ms;
        self.view3d += view3d_ms;
        let el = start.elapsed().as_secs_f32();
        if el >= 1.0 {
            let n = self.frames as f32;
            let r = (n / el, self.cpu / n, self.view3d / n);
            self.last = Some(r);
            *self = Meter { last: Some(r), ..Default::default() };
            return Some(r);
        }
        None
    }
}

/// Fasi della prova: prima l'interfaccia da sola, poi la vista 3D a ogni livello
pub const BENCH_UI_FRAMES: usize = 40;
pub const BENCH_3D_FRAMES: usize = 36;
const WARMUP: usize = 4;

/// Quota di un core che l'app può usare mentre si muove il palco o durante il Play
/// (bassa apposta: sui portatili del live girano anche altri programmi)
const BUDGET: f32 = 0.20;

pub struct Bench {
    /// 0 = interfaccia, 1.. = livelli (Preset::ALL)
    pub phase: usize,
    pub ui: Vec<f32>,
    pub r3d: Vec<f32>,
    pub results: Vec<f32>,
    /// Fotogrammi lasciati passare prima di misurare (finestra appena aperta)
    pub wait: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BenchResult {
    pub ui_ms: f32,
    /// ms della vista 3D per ogni livello (Preset::ALL)
    pub r3d_ms: Vec<f32>,
    pub choice: Preset,
}

fn median(v: &[f32]) -> f32 {
    let mut v: Vec<f32> = v.iter().copied().skip(WARMUP.min(v.len().saturating_sub(1))).collect();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

impl Bench {
    pub fn new(wait: u32) -> Self {
        Self { phase: 0, ui: Vec::new(), r3d: Vec::new(), results: Vec::new(), wait }
    }

    /// Avanzamento da 0 a 1
    pub fn progress(&self) -> f32 {
        let total = BENCH_UI_FRAMES + BENCH_3D_FRAMES * Preset::ALL.len();
        let done = self.ui.len() + self.results.len() * BENCH_3D_FRAMES + self.r3d.len();
        done as f32 / total as f32
    }

    /// Livello da misurare adesso (None durante la fase dell'interfaccia o a prova finita)
    pub fn current(&self) -> Option<Preset> {
        if self.phase == 0 {
            None
        } else {
            Preset::ALL.get(self.phase - 1).copied()
        }
    }

    pub fn add_ui(&mut self, ms: f32) {
        self.ui.push(ms);
        if self.ui.len() >= BENCH_UI_FRAMES {
            self.phase = 1;
        }
    }

    pub fn add_3d(&mut self, ms: f32) {
        self.r3d.push(ms);
        if self.r3d.len() >= BENCH_3D_FRAMES {
            self.results.push(median(&self.r3d));
            self.r3d.clear();
            self.phase += 1;
        }
    }

    /// A prova finita: il livello più alto che sta nel budget
    pub fn finish(&self) -> Option<BenchResult> {
        if self.results.len() < Preset::ALL.len() {
            return None;
        }
        let ui_ms = median(&self.ui);
        Some(BenchResult { ui_ms, r3d_ms: self.results.clone(), choice: choose(ui_ms, &self.results) })
    }
}

/// Livello più alto il cui costo (interfaccia + 3D, per i fotogrammi al secondo) resta entro il budget
pub fn choose(ui_ms: f32, r3d_ms: &[f32]) -> Preset {
    for (p, r) in Preset::ALL.into_iter().zip(r3d_ms) {
        let load = (ui_ms + r) * p.quality().fps as f32 / 1000.0;
        if load <= BUDGET {
            return p;
        }
    }
    Preset::Bassa
}

impl BenchResult {
    pub fn to_text(&self) -> String {
        let r: Vec<String> = self.r3d_ms.iter().map(|v| format!("{v:.2}")).collect();
        format!("{:.2}/{}/{}", self.ui_ms, r.join(","), self.choice.label())
    }

    pub fn parse(s: &str) -> Option<Self> {
        let mut it = s.trim().split('/');
        let ui_ms = it.next()?.parse().ok()?;
        let r3d_ms = it.next()?.split(',').map(|v| v.parse().ok()).collect::<Option<Vec<f32>>>()?;
        let name = it.next()?;
        let choice = Preset::ALL.into_iter().find(|p| p.label() == name)?;
        Some(Self { ui_ms, r3d_ms, choice })
    }

    /// Riassunto per la finestra Prestazioni
    pub fn describe(&self) -> String {
        let per: Vec<String> = Preset::ALL
            .into_iter()
            .zip(&self.r3d_ms)
            .map(|(p, r)| {
                let load = (self.ui_ms + r) * p.quality().fps as f32 / 10.0;
                format!("{} {:.1} ms (circa {:.0}% di un core)", p.label().to_lowercase(), self.ui_ms + r, load)
            })
            .collect();
        format!("Costo di un fotogramma col palco in movimento: {}.", per.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualita_in_testo_e_ritorno() {
        for p in Preset::ALL {
            let q = p.quality();
            assert_eq!(Quality::parse(&q.to_text()), Some(q));
            assert_eq!(q.preset(), Some(p));
        }
        assert_eq!(Quality::parse("0.1/3/500/2"), Some(Quality { scale: 0.4, msaa: 1, fps: 120, detail: 8 }));
        assert_eq!(Quality::parse("rotto"), None);
    }

    #[test]
    fn scelta_del_livello() {
        // PC veloce: alta
        assert_eq!(choose(2.0, &[1.0, 0.8, 0.5]), Preset::Alta);
        // interfaccia più lenta: alta a 60 fps sfora, media a 40 no
        assert_eq!(choose(3.0, &[1.5, 1.0, 0.5]), Preset::Media);
        // tutto lento: bassa
        assert_eq!(choose(9.0, &[8.0, 6.0, 4.0]), Preset::Bassa);
    }

    #[test]
    fn esito_in_testo_e_ritorno() {
        let r = BenchResult { ui_ms: 3.25, r3d_ms: vec![2.5, 1.25, 0.5], choice: Preset::Media };
        assert_eq!(BenchResult::parse(&r.to_text()), Some(r));
    }

    #[test]
    fn prova_completa() {
        let mut b = Bench::new(0);
        assert_eq!(b.current(), None);
        for _ in 0..BENCH_UI_FRAMES {
            b.add_ui(2.0);
        }
        for p in Preset::ALL {
            assert_eq!(b.current(), Some(p));
            for _ in 0..BENCH_3D_FRAMES {
                b.add_3d(1.0);
            }
        }
        assert_eq!(b.current(), None);
        let r = b.finish().unwrap();
        assert_eq!(r.ui_ms, 2.0);
        assert_eq!(r.choice, Preset::Alta);
        assert!((b.progress() - 1.0).abs() < 1e-6);
    }
}
