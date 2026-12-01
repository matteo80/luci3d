//! Rilevamento automatico di BPM e battuta 1 dall'audio.
//!
//! 1. Inviluppo degli attacchi (spectral flux su finestre di 1024 campioni).
//! 2. BPM: autocorrelazione dell'inviluppo con un peso che preferisce 70–160 BPM.
//! 3. Rifinitura del BPM e della fase sommando l'inviluppo esattamente sui battiti di tutto il brano.
//! 4. Battuta 1: tra i battiti, la posizione nella battuta con gli accenti più forti.
//!
//! Funziona bene con brani a tempo costante (basi suonate a click); con tempo variabile
//! dà il tempo medio e la griglia va ritoccata a mano.

use crate::audio::AudioClip;
use symphonia::core::dsp::complex::Complex;
use symphonia::core::dsp::fft::Fft;

const N: usize = 1024;
const HOP: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct BeatResult {
    pub bpm: f64,
    /// Secondi della battuta 1 (primo battere)
    pub offset_s: f64,
    /// 0..1: quanto gli attacchi cadono sulla griglia trovata
    pub confidence: f64,
}

/// Inviluppo degli attacchi, un valore ogni HOP campioni
/// Restituisce l'inviluppo completo e quello dei soli bassi (sotto ~200 Hz, la cassa)
fn onset_envelope(samples: &[f32], channels: usize, rate: u32) -> (Vec<f32>, Vec<f32>) {
    let ch = channels.max(1);
    let frames = samples.len() / ch;
    let mono: Vec<f32> = (0..frames).map(|i| samples[i * ch..i * ch + ch].iter().sum::<f32>() / ch as f32).collect();
    let fft = Fft::new(N);
    let window: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).collect();
    let max_bin = ((8000.0 / rate as f32) * N as f32) as usize;
    let max_bin = max_bin.clamp(8, N / 2);
    let mut prev = vec![0f32; max_bin];
    let mut buf = vec![Complex::new(0.0, 0.0); N];
    let low_bin = (((200.0 / rate as f32) * N as f32) as usize).clamp(2, max_bin);
    let mut env = Vec::with_capacity(frames / HOP + 1);
    let mut low = Vec::with_capacity(frames / HOP + 1);
    let mut start = 0;
    while start + N <= frames {
        for i in 0..N {
            buf[i] = Complex::new(mono[start + i] * window[i], 0.0);
        }
        fft.fft_inplace(&mut buf);
        let mut flux = 0.0;
        let mut lflux = 0.0;
        for (k, p) in prev.iter_mut().enumerate().skip(1) {
            let m = (1.0 + 100.0 * (buf[k].re * buf[k].re + buf[k].im * buf[k].im).sqrt()).ln();
            let d = (m - *p).max(0.0);
            flux += d;
            if k <= low_bin {
                lflux += d;
            }
            *p = m;
        }
        env.push(flux);
        low.push(lflux);
        start += HOP;
    }
    let w = ((0.4 * rate as f32 / HOP as f32) as usize).max(1);
    (detrend(&env, w), detrend(&low, w))
}

/// Toglie la media locale (finestra 2w+1) per tenere solo gli attacchi
fn detrend(env: &[f32], w: usize) -> Vec<f32> {
    let mut out = vec![0f32; env.len()];
    let mut acc = 0f32;
    for i in 0..env.len() {
        acc += env[i];
        if i >= 2 * w + 1 {
            acc -= env[i - 2 * w - 1];
        }
        let lo = i.saturating_sub(2 * w);
        let mean = acc / (i - lo + 1) as f32;
        let c = i.saturating_sub(w);
        if i >= w {
            out[c] = (env[c] - mean).max(0.0);
        }
    }
    out
}

fn interp(v: &[f32], x: f64) -> f32 {
    let i = x.floor() as usize;
    if i + 1 >= v.len() {
        return 0.0;
    }
    let t = (x - i as f64) as f32;
    v[i] * (1.0 - t) + v[i + 1] * t
}

/// Somma dell'inviluppo sui battiti (periodo e fase in frame dell'inviluppo)
fn comb(env: &[f32], period: f64, phase: f64) -> f32 {
    let mut s = 0.0;
    let mut x = phase;
    while x < env.len() as f64 - 1.0 {
        // massimo locale ±1 frame per tollerare piccoli scarti
        let i = x.round() as usize;
        let a = env[i.saturating_sub(1)].max(env[i]).max(*env.get(i + 1).unwrap_or(&0.0));
        s += a * 0.5 + interp(env, x) * 0.5;
        x += period;
    }
    s
}

fn best_phase(env: &[f32], period: f64) -> (f64, f32) {
    let steps = (period * 4.0).ceil() as usize;
    let mut best = (0.0, f32::MIN);
    for k in 0..steps {
        let ph = k as f64 * period / steps as f64;
        let s = comb(env, period, ph);
        if s > best.1 {
            best = (ph, s);
        }
    }
    best
}

pub fn detect(clip: &AudioClip, beats_per_bar: u32) -> Option<BeatResult> {
    let (env, low) = onset_envelope(&clip.samples, clip.channels, clip.rate);
    if env.len() < 200 {
        return None;
    }
    let fr = clip.rate as f64 / HOP as f64; // frame al secondo
    // Inviluppo per la fase: spettro intero + bassi con lo stesso peso, così il battito cade sulla cassa
    let (es, ls): (f32, f32) = (env.iter().sum::<f32>().max(1e-6), low.iter().sum::<f32>().max(1e-6));
    // Peso dei bassi solo se portano una parte vera degli attacchi (non nei click senza cassa)
    let q = ((ls / es) * 5.0).clamp(0.0, 1.0);
    let mix: Vec<f32> = env.iter().zip(&low).map(|(a, b)| a / es + q * b / ls).collect();
    let max_lag = (fr * 60.0 / 55.0 * 4.0).ceil() as usize + 2;
    let n = env.len();
    let ac: Vec<f32> = (0..max_lag.min(n))
        .map(|l| env[..n - l].iter().zip(&env[l..]).map(|(a, b)| a * b).sum::<f32>())
        .collect();

    // 1) stima grossolana: curva dell'autocorrelazione pesata verso i tempi più comuni
    let prior = |bpm: f64| (-0.5 * ((bpm / 115.0f64).log2() / 0.8).powi(2)).exp();
    let mut curve = Vec::new();
    let mut bpm = 60.0;
    while bpm <= 200.0 {
        let lag = fr * 60.0 / bpm;
        let s: f32 = (1..=4).map(|k| interp(&ac, lag * k as f64)).sum();
        curve.push((bpm, s as f64 * prior(bpm)));
        bpm += 0.1;
    }
    // Candidati: i picchi principali e i tempi in rapporto 2, 3/2 con essi
    let mut peaks: Vec<(f64, f64)> = (1..curve.len() - 1)
        .filter(|&i| curve[i].1 >= curve[i - 1].1 && curve[i].1 >= curve[i + 1].1)
        .map(|i| curve[i])
        .collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut cands: Vec<f64> = Vec::new();
    for &(b, _) in peaks.iter().take(4) {
        for r in [1.0, 2.0, 0.5, 1.5, 2.0 / 3.0] {
            let c = b * r;
            if (60.0..=200.0).contains(&c) && !cands.iter().any(|x| (x - c).abs() < 1.0) {
                cands.push(c);
            }
        }
    }

    // 2) rifinitura su tutto il brano
    let refine = |center: f64, span: f64, step: f64| -> (f64, f64, f32) {
        let mut b = (center, 0.0, f32::MIN);
        let mut x = center - span;
        while x <= center + span {
            let period = fr * 60.0 / x;
            let (ph, s) = best_phase(&mix, period);
            if s > b.2 {
                b = (x, ph, s);
            }
            x += step;
        }
        b
    };
    // Vince il tempo con gli attacchi mediamente più forti su ogni battito (pesato col tempo tipico)
    let mut best = (120.0, f64::MIN);
    for c in cands {
        let (bx, ph, sc) = refine(c, 0.6, 0.05);
        let period = fr * 60.0 / bx;
        let beats = ((n as f64 - ph) / period).max(1.0);
        let v = sc as f64 / beats * prior(bx).sqrt();
        if v > best.1 {
            best = (bx, v);
        }
    }
    let b1 = best.0;
    let (mut bpm, mut phase, mut score) = refine(b1, 0.06, 0.005);
    // Basi a click: BPM quasi intero → intero
    if (bpm - bpm.round()).abs() < 0.08 {
        bpm = bpm.round();
        let (ph, s) = best_phase(&mix, fr * 60.0 / bpm);
        phase = ph;
        score = s;
    }
    let period = fr * 60.0 / bpm;

    // Affidabilità: energia sui battiti rispetto a quella a metà tra un battito e l'altro
    let off = comb(&mix, period, phase + period / 2.0);
    let confidence = ((score - off) / score.max(1e-6)).clamp(0.0, 1.0) as f64;

    // 3) battuta 1: posizione nella battuta con più accenti nei bassi (cassa) e in tutto lo spettro
    let bpb = beats_per_bar.max(1) as usize;
    let low_sum: f32 = low.iter().sum();
    let full_sum: f32 = env.iter().sum();
    let mut class = vec![0f32; bpb];
    let mut x = phase;
    let mut k = 0usize;
    while x < n as f64 - 1.0 {
        class[k % bpb] += q * interp(&low, x) / low_sum.max(1e-6) + 0.5 * interp(&env, x) / full_sum.max(1e-6);
        x += period;
        k += 1;
    }
    let top = class.iter().copied().fold(f32::MIN, f32::max);

    // Primo attacco: dove la musica è partita
    let peak = env.iter().copied().fold(0.0f32, f32::max);
    let first_onset = env.iter().position(|&v| v > peak * 0.2).unwrap_or(0) as f64;
    let bar = period * bpb as f64;
    // Primo battere di una classe a partire dall'inizio della musica
    let first_of = |c: usize| {
        let mut db = phase + c as f64 * period;
        while db - bar >= first_onset - period * 0.5 {
            db -= bar;
        }
        while db < first_onset - period * 0.5 || db < -(N as f64 * 0.5 / HOP as f64) {
            db += bar;
        }
        db
    };
    // Tra le posizioni quasi alla pari (es. cassa su 1 e 3) vince quella da cui parte il brano
    let db = (0..bpb)
        .filter(|&c| class[c] >= top * 0.92)
        .map(first_of)
        .min_by(|a, b| a.total_cmp(b))
        .unwrap_or(phase);
    // Il frame i descrive la finestra che inizia a i*HOP: l'attacco sta circa a metà
    let offset_s = (db * HOP as f64 + N as f64 * 0.5) / clip.rate as f64;
    Some(BeatResult { bpm, offset_s: (offset_s * 1000.0).round() / 1000.0, confidence })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Click con accento sul primo quarto, più un tappeto sonoro
    fn click(bpm: f64, offset: f64, secs: f64, rate: u32) -> AudioClip {
        let n = (secs * rate as f64) as usize;
        let mut s = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / rate as f64;
            let mut v = 0.1 * (2.0 * std::f64::consts::PI * 110.0 * t).sin();
            let b = (t - offset) * bpm / 60.0;
            if b >= 0.0 {
                let ph = b.fract() * 60.0 / bpm;
                let acc = if (b.floor() as i64) % 4 == 0 { 1.0 } else { 0.45 };
                v += acc * 0.8 * (-ph * 40.0).exp() * (2.0 * std::f64::consts::PI * 900.0 * ph).sin();
            }
            s.push(v as f32);
        }
        AudioClip { samples: Arc::new(s), rate, channels: 1, peaks: vec![] }
    }

    /// Batteria: cassa su 1 e 3 (+ crash sull'1), rullante su 2 e 4, charleston in ottavi, rumore
    fn drums(bpm: f64, offset: f64, secs: f64, rate: u32) -> AudioClip {
        let n = (secs * rate as f64) as usize;
        let mut seed = 12345u32;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f64 / u32::MAX as f64 * 2.0 - 1.0
        };
        let mut s = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / rate as f64;
            let nz = noise();
            let mut v = 0.05 * nz + 0.15 * (2.0 * std::f64::consts::PI * 82.0 * t).sin();
            let e = (t - offset) * bpm / 60.0 * 2.0; // ottavi
            if e >= 0.0 {
                let k = e.floor() as i64;
                let ph = e.fract() * 30.0 / bpm;
                v += 0.25 * (-ph * 80.0).exp() * nz; // charleston
                match k % 8 {
                    0 => v += (-ph * 15.0).exp() * ((2.0 * std::f64::consts::PI * 55.0 * ph).sin() + 0.6 * nz),
                    4 => v += 0.9 * (-ph * 18.0).exp() * (2.0 * std::f64::consts::PI * 55.0 * ph).sin(),
                    2 | 6 => v += 0.7 * (-ph * 25.0).exp() * nz,
                    _ => {}
                }
            }
            s.push((v * 0.5) as f32);
        }
        AudioClip { samples: Arc::new(s), rate, channels: 1, peaks: vec![] }
    }

    #[test]
    fn trova_bpm_batteria() {
        for (bpm, off) in [(128.0, 0.3), (92.0, 1.0), (174.0, 0.6)] {
            let r = detect(&drums(bpm, off, 40.0, 44100), 4).unwrap();
            // Oltre 160 BPM la metà tempo è una lettura legittima (si corregge col tasto ×2)
            let ok = (r.bpm - bpm).abs() < 0.05 || (bpm > 160.0 && (r.bpm * 2.0 - bpm).abs() < 0.1);
            assert!(ok, "bpm {bpm}: trovato {}", r.bpm);
            // A metà tempo la griglia resta sui battiti veri, ma la battuta 1 può cadere un battito più in là
            let beat = 60.0 / bpm;
            let err = (r.offset_s - off) / beat;
            let on_grid = (err - err.round()).abs() * beat < 0.03;
            let exact = (r.offset_s - off).abs() < 0.03;
            assert!(exact || (r.bpm < bpm - 1.0 && on_grid), "offset {off}: trovato {} (bpm {bpm})", r.offset_s);
        }
    }

    #[test]
    fn trova_bpm_e_battuta_1() {
        for (bpm, off) in [(120.0, 0.5), (97.0, 1.23), (142.0, 0.08), (76.5, 2.0)] {
            let r = detect(&click(bpm, off, 30.0, 44100), 4).unwrap();
            assert!((r.bpm - bpm).abs() < 0.05, "bpm {bpm}: trovato {}", r.bpm);
            assert!((r.offset_s - off).abs() < 0.03, "offset {off}: trovato {} (bpm {bpm})", r.offset_s);
            assert!(r.confidence > 0.5, "confidenza {}", r.confidence);
        }
    }
}

#[cfg(test)]
mod file_tests {
    #[test]
    fn rileva_dal_file_di_esempio() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("esempi/click120.wav");
        let clip = crate::audio::decode(&path).expect("esempio");
        let r = super::detect(&clip, 4).unwrap();
        assert_eq!(r.bpm, 120.0);
        assert!((r.offset_s - 0.5).abs() < 0.02, "offset {}", r.offset_s);
    }
}
