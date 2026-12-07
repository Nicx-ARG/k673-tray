//! Captura del audio que suena en el dispositivo de salida (loopback WASAPI en Windows) y espectro
//! calculado como lo hace un AnalyserNode de la web, para reutilizar el mismo analizador JS.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::{
    collections::VecDeque,
    f32::consts::PI,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const N: usize = 2048;

pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    smooth: Vec<f32>,
    work: Vec<Complex<f32>>,
}
impl Spectrum {
    pub fn new() -> Spectrum {
        let window = (0..N)
            .map(|i| {
                let x = i as f32 / N as f32;
                0.42 - 0.5 * (2.0 * PI * x).cos() + 0.08 * (4.0 * PI * x).cos()
            })
            .collect();
        Spectrum {
            fft: FftPlanner::new().plan_fft_forward(N),
            window,
            smooth: vec![0.0; N / 2],
            work: vec![Complex::new(0.0, 0.0); N],
        }
    }
    /// `s`: hasta N muestras mono, las mas recientes al final. Devuelve 1024 bytes de 0 a 255 (-100 a -30 dB).
    pub fn bytes(&mut self, s: &[f32]) -> Vec<u8> {
        let take = s.len().min(N);
        let off = N - take;
        self.work.fill(Complex::new(0.0, 0.0));
        for i in 0..take {
            self.work[off + i].re = s[s.len() - take + i] * self.window[off + i];
        }
        self.fft.process(&mut self.work);
        let mut out = Vec::with_capacity(N / 2);
        for k in 0..N / 2 {
            let mag = self.work[k].norm() / N as f32;
            self.smooth[k] = 0.6 * self.smooth[k] + 0.4 * mag;
            let db = 20.0 * self.smooth[k].max(1e-12).log10();
            out.push(((db + 100.0) / 70.0 * 255.0).clamp(0.0, 255.0) as u8);
        }
        out
    }
}

struct Shared {
    buf: VecDeque<f32>,
    last: Instant,
}
pub struct Audio {
    _stream: cpal::Stream,
    shared: Arc<Mutex<Shared>>,
    spec: Spectrum,
    samples: Vec<f32>,
    pub rate: u32,
}
fn push(sh: &Mutex<Shared>, it: impl Iterator<Item = f32>, ch: usize) {
    let mut g = sh.lock().unwrap();
    let channels = ch.max(1);
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for sample in it {
        sum += sample;
        count += 1;
        if count == channels {
            g.buf.push_back(sum / count as f32);
            sum = 0.0;
            count = 0;
        }
    }
    if count > 0 {
        g.buf.push_back(sum / count as f32);
    }
    while g.buf.len() > N * 2 {
        g.buf.pop_front();
    }
    g.last = Instant::now();
}
impl Audio {
    /// En Windows, abrir una entrada sobre el dispositivo de salida activa el loopback de WASAPI.
    pub fn start() -> Result<Audio, String> {
        let dev = cpal::default_host().default_output_device().ok_or("no hay dispositivo de salida de audio")?;
        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let rate: u32 = cfg.sample_rate().0;
        let ch = cfg.channels() as usize;
        let shared = Arc::new(Mutex::new(Shared { buf: VecDeque::new(), last: Instant::now() - Duration::from_secs(10) }));
        let sh = shared.clone();
        let err = |e| eprintln!("audio: {e}");
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(&cfg.clone().into(), move |d: &[f32], _| push(&sh, d.iter().copied(), ch), err, None),
            cpal::SampleFormat::I16 => {
                dev.build_input_stream(&cfg.clone().into(), move |d: &[i16], _| push(&sh, d.iter().map(|s| *s as f32 / 32768.0), ch), err, None)
            }
            f => return Err(format!("formato de audio no soportado: {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Audio { _stream: stream, shared, spec: Spectrum::new(), samples: Vec::with_capacity(N), rate })
    }
    /// Espectro actual. Si Windows no manda datos (no suena nada), se trata como silencio.
    pub fn bytes(&mut self) -> Vec<u8> {
        self.samples.clear();
        {
            let g = self.shared.lock().unwrap();
            if g.last.elapsed() <= Duration::from_millis(150) {
                self.samples.extend(g.buf.iter().skip(g.buf.len().saturating_sub(N)).copied());
            }
        }
        self.spec.bytes(&self.samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sine_peaks_at_its_bin() {
        let rate = 48000.0f32;
        let tone: Vec<f32> = (0..N).map(|i| 0.5 * (2.0 * PI * 440.0 * i as f32 / rate).sin()).collect();
        let mut sp = Spectrum::new();
        let mut b = Vec::new();
        for _ in 0..6 {
            b = sp.bytes(&tone);
        }
        let peak = (0..b.len()).max_by_key(|&k| b[k]).unwrap();
        assert!((18..=20).contains(&peak), "pico en el bin {peak}");
        assert!(b[peak] > 150 && b[400] < 60);
    }
    #[test]
    fn silence_is_zero_and_short_input_is_ok() {
        let mut sp = Spectrum::new();
        assert!(sp.bytes(&[]).iter().all(|&v| v == 0));
        assert_eq!(sp.bytes(&[0.1; 100]).len(), 1024);
    }
}
