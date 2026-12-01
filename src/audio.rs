//! Audio di riferimento: decodifica (symphonia), forma d'onda e riproduzione (cpal).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Audio decodificato in memoria (f32 interlacciati)
pub struct AudioClip {
    pub samples: Arc<Vec<f32>>,
    pub rate: u32,
    pub channels: usize,
    /// Picchi (massimo assoluto, mono) a blocchi di `PEAK_BLOCK` frame
    pub peaks: Vec<f32>,
}

pub const PEAK_BLOCK: usize = 256;

impl AudioClip {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1)
    }
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.rate as f64
    }
    /// Picco nell'intervallo di secondi [a, b)
    pub fn peak_between(&self, a: f64, b: f64) -> f32 {
        let fa = ((a * self.rate as f64) as isize / PEAK_BLOCK as isize).max(0) as usize;
        let fb = ((b * self.rate as f64) as isize / PEAK_BLOCK as isize + 1).max(0) as usize;
        let fb = fb.min(self.peaks.len());
        if fa >= fb {
            return 0.0;
        }
        self.peaks[fa..fb].iter().copied().fold(0.0, f32::max)
    }
}

pub fn decode(path: &Path) -> Result<AudioClip, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Apertura: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Formato non riconosciuto: {e}"))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("Nessuna traccia audio")?;
    let track_id = track.id;
    let mut rate = track.codec_params.sample_rate.unwrap_or(44_100);
    let mut channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(2);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Codec non supportato: {e}"))?;

    let mut samples: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(format!("Lettura: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                rate = spec.rate;
                channels = spec.channels.count();
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                samples.extend_from_slice(sb.samples());
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Decodifica: {e}")),
        }
    }
    if samples.is_empty() {
        return Err("Audio vuoto".into());
    }
    let channels = channels.max(1);
    let peaks = samples
        .chunks(PEAK_BLOCK * channels)
        .map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs())))
        .collect();
    Ok(AudioClip { samples: Arc::new(samples), rate, channels, peaks })
}

/// Riproduzione con posizione condivisa con il thread audio
pub struct Player {
    _stream: cpal::Stream,
    playing: Arc<AtomicBool>,
    /// Posizione in frame sorgente (f64 come bit)
    pos: Arc<AtomicU64>,
    seek_req: Arc<AtomicU64>,
    rate: u32,
    pub volume: Arc<AtomicU64>,
}

impl Player {
    pub fn new(clip: &AudioClip) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("Nessuna uscita audio")?;
        let supported = device.default_output_config().map_err(|e| format!("Uscita audio: {e}"))?;
        let fmt = supported.sample_format();
        let cfg: cpal::StreamConfig = supported.into();
        let playing = Arc::new(AtomicBool::new(false));
        let pos = Arc::new(AtomicU64::new(0f64.to_bits()));
        let volume = Arc::new(AtomicU64::new(0.8f64.to_bits()));
        let seek_req = Arc::new(AtomicU64::new(NO_SEEK));
        let shared = Shared {
            samples: clip.samples.clone(),
            src_ch: clip.channels,
            ratio: clip.rate as f64 / cfg.sample_rate.0 as f64,
            playing: playing.clone(),
            pos: pos.clone(),
            seek_req: seek_req.clone(),
            volume: volume.clone(),
        };
        let stream = match fmt {
            cpal::SampleFormat::F32 => build::<f32>(&device, &cfg, shared),
            cpal::SampleFormat::I16 => build::<i16>(&device, &cfg, shared),
            cpal::SampleFormat::U16 => build::<u16>(&device, &cfg, shared),
            cpal::SampleFormat::I32 => build::<i32>(&device, &cfg, shared),
            other => return Err(format!("Formato di uscita non gestito: {other:?}")),
        }?;
        stream.play().map_err(|e| format!("Avvio audio: {e}"))?;
        Ok(Self { _stream: stream, playing, pos, seek_req, rate: clip.rate, volume })
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }
    pub fn set_playing(&self, on: bool) {
        self.playing.store(on, Ordering::Relaxed)
    }
    pub fn position(&self) -> f64 {
        f64::from_bits(self.pos.load(Ordering::Relaxed)) / self.rate as f64
    }
    pub fn seek(&self, sec: f64) {
        let bits = (sec.max(0.0) * self.rate as f64).to_bits();
        self.pos.store(bits, Ordering::Relaxed);
        self.seek_req.store(bits, Ordering::Relaxed);
    }
    pub fn set_volume(&self, v: f32) {
        self.volume.store((v as f64).to_bits(), Ordering::Relaxed)
    }
}

struct Shared {
    samples: Arc<Vec<f32>>,
    src_ch: usize,
    ratio: f64,
    playing: Arc<AtomicBool>,
    pos: Arc<AtomicU64>,
    seek_req: Arc<AtomicU64>,
    volume: Arc<AtomicU64>,
}

const NO_SEEK: u64 = u64::MAX;

fn build<T>(device: &cpal::Device, cfg: &cpal::StreamConfig, sh: Shared) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let out_ch = cfg.channels as usize;
    let frames = sh.samples.len() / sh.src_ch;
    device
        .build_output_stream(
            cfg,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let req = sh.seek_req.swap(NO_SEEK, Ordering::Relaxed);
                if req != NO_SEEK {
                    sh.pos.store(req, Ordering::Relaxed);
                }
                if !sh.playing.load(Ordering::Relaxed) {
                    data.fill(T::from_sample(0.0));
                    return;
                }
                let vol = f64::from_bits(sh.volume.load(Ordering::Relaxed)) as f32;
                let mut pos = f64::from_bits(sh.pos.load(Ordering::Relaxed));
                for frame in data.chunks_mut(out_ch) {
                    let i = pos as usize;
                    if i + 1 >= frames {
                        frame.fill(T::from_sample(0.0));
                        sh.playing.store(false, Ordering::Relaxed);
                        continue;
                    }
                    let t = (pos - i as f64) as f32;
                    for (c, out) in frame.iter_mut().enumerate() {
                        let sc = if sh.src_ch == 1 { 0 } else { c % sh.src_ch };
                        let a = sh.samples[i * sh.src_ch + sc];
                        let b = sh.samples[(i + 1) * sh.src_ch + sc];
                        *out = T::from_sample((a + (b - a) * t) * vol);
                    }
                    pos += sh.ratio;
                }
                sh.pos.store(pos.to_bits(), Ordering::Relaxed);
            },
            |e| tracing::warn!("errore audio: {e}"),
            None,
        )
        .map_err(|e| format!("Uscita audio: {e}"))
}
