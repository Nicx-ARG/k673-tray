//! Captura WASAPI loopback y espectro FFT. Los canales se analizan por separado
//! para evitar que graves en contrafase se cancelen al convertir a mono.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::{collections::VecDeque, f32::consts::PI, sync::{Arc, Mutex}, time::{Duration, Instant}};

/// 4096 muestras: resolucion de ~11,7 Hz a 48 kHz.
pub const N: usize = 4096;

pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    smooth: Vec<f32>,
    work: Vec<Complex<f32>>,
}
impl Spectrum {
    pub fn new() -> Spectrum {
        let window = (0..N).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (N - 1) as f32).cos()).collect();
        Spectrum { fft: FftPlanner::new().plan_fft_forward(N), window, smooth: vec![0.0; N / 2], work: vec![Complex::new(0.0, 0.0); N] }
    }
    /// Hasta N muestras mono, las mas recientes al final. Devuelve N/2 bytes.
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
            self.smooth[k] = 0.35 * self.smooth[k] + 0.65 * mag;
            let db = 20.0 * self.smooth[k].max(1e-12).log10();
            out.push(((db + 100.0) / 70.0 * 255.0).clamp(0.0, 255.0) as u8);
        }
        out
    }
}
struct Shared {
    buf: VecDeque<[f32; 2]>,
    last: Instant,
    callbacks: u64,
    callback_error: Option<String>,
}
pub struct Audio {
    _stream: cpal::Stream,
    shared: Arc<Mutex<Shared>>,
    left_spec: Spectrum,
    right_spec: Spectrum,
    samples_l: Vec<f32>,
    samples_r: Vec<f32>,
    pub rate: u32,
}

/// Conserva L/R hasta despues de la FFT. Promediarlos antes puede cancelar
/// frecuencias cuando los canales tienen fase opuesta.
fn push(sh: &Mutex<Shared>, it: impl Iterator<Item = f32>, channels: usize) {
    let channels = channels.max(1);
    let mut g = sh.lock().unwrap();
    let mut frame = [0.0f32; 2];
    let mut count = 0usize;
    for sample in it {
        if count < 2 { frame[count] = sample; }
        count += 1;
        if count == channels {
            if channels == 1 { frame[1] = frame[0]; }
            g.buf.push_back(frame);
            frame = [0.0; 2];
            count = 0;
        }
    }
    if count > 0 {
        if count == 1 { frame[1] = frame[0]; }
        g.buf.push_back(frame);
    }
    while g.buf.len() > N * 2 { g.buf.pop_front(); }
    g.callbacks = g.callbacks.saturating_add(1);
    g.last = Instant::now();
}
impl Audio {
    /// En Windows, abrir una entrada sobre la salida predeterminada activa WASAPI loopback.
    pub fn start() -> Result<Audio, String> {
        let dev = cpal::default_host().default_output_device().ok_or("no hay dispositivo de salida de audio")?;
        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let rate: u32 = cfg.sample_rate().0;
        let channels = cfg.channels() as usize;
        let shared = Arc::new(Mutex::new(Shared {
            buf: VecDeque::with_capacity(N * 2),
            last: Instant::now(),
            callbacks: 0,
            callback_error: None,
        }));
        let sh = shared.clone();
        let error_shared = shared.clone();
        let err = move |e: cpal::StreamError| {
            if let Ok(mut state) = error_shared.lock() {
                state.callback_error = Some(e.to_string());
            }
        };
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(&cfg.clone().into(), move |d: &[f32], _| push(&sh, d.iter().copied(), channels), err, None),
            cpal::SampleFormat::I16 => dev.build_input_stream(&cfg.clone().into(), move |d: &[i16], _| push(&sh, d.iter().map(|s| *s as f32 / 32768.0), channels), err, None),
            f => return Err(format!("formato de audio no soportado: {f:?}")),
        }.map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Audio {
            _stream: stream,
            shared,
            left_spec: Spectrum::new(),
            right_spec: Spectrum::new(),
            samples_l: Vec::with_capacity(N),
            samples_r: Vec::with_capacity(N),
            rate,
        })
    }

    /// Devuelve un motivo si WASAPI informó un error o dejó de entregar callbacks.
    /// El worker aplica una espera progresiva para evitar reinicios en bucle.
    pub fn restart_reason(&self) -> Option<String> {
        let state = self.shared.lock().ok()?;
        if let Some(error) = &state.callback_error {
            return Some(format!("error de WASAPI: {error}"));
        }
        if state.last.elapsed() > Duration::from_millis(1800) {
            return Some(if state.callbacks == 0 {
                "WASAPI no entregó callbacks desde que se abrió la captura".into()
            } else {
                "WASAPI dejó de entregar audio durante más de 1,8 segundos".into()
            });
        }
        None
    }

    /// La captura solo se considera recuperada cuando vuelven a llegar callbacks.
    pub fn is_receiving(&self) -> bool {
        self.shared
            .lock()
            .map(|state| {
                state.callbacks > 0
                    && state.callback_error.is_none()
                    && state.last.elapsed() <= Duration::from_millis(250)
            })
            .unwrap_or(false)
    }

    /// Snapshot de diagnóstico, consultado desde el worker y nunca desde el callback de audio.
    pub fn diagnostic_summary(&self) -> String {
        match self.shared.lock() {
            Ok(state) => format!(
                "rate={}Hz callbacks={} buffer={}frames callback_age={}ms callback_error={}",
                self.rate,
                state.callbacks,
                state.buf.len(),
                state.last.elapsed().as_millis(),
                state.callback_error.as_deref().unwrap_or("ninguno")
            ),
            Err(_) => "estado_compartido=bloqueado".into(),
        }
    }

    /// Combina ambos canales por magnitud, no por suma de muestras.
    pub fn bytes(&mut self) -> Vec<u8> {
        self.samples_l.clear();
        self.samples_r.clear();
        {
            let g = self.shared.lock().unwrap();
            if g.last.elapsed() <= Duration::from_millis(150) {
                let skip = g.buf.len().saturating_sub(N);
                for frame in g.buf.iter().skip(skip) {
                    self.samples_l.push(frame[0]);
                    self.samples_r.push(frame[1]);
                }
            }
        }
        let mut left = self.left_spec.bytes(&self.samples_l);
        let right = self.right_spec.bytes(&self.samples_r);
        for (l, r) in left.iter_mut().zip(right) { *l = (*l).max(r); }
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sine_peaks_at_its_bin() {
        let rate=48_000.0f32;
        let tone:Vec<f32>=(0..N).map(|i|0.5*(2.0*PI*440.0*i as f32/rate).sin()).collect();
        let mut sp=Spectrum::new(); let mut b=Vec::new();
        for _ in 0..6 { b=sp.bytes(&tone); }
        let peak=(0..b.len()).max_by_key(|&k|b[k]).unwrap();
        assert!((36..=39).contains(&peak),"pico de 440 Hz en el bin {peak}");
        assert!(b[peak]>150 && b[400]<60);
    }
    #[test]
    fn bass_tone_has_enough_frequency_resolution() {
        let rate=48_000.0f32;
        let tone:Vec<f32>=(0..N).map(|i|0.5*(2.0*PI*55.0*i as f32/rate).sin()).collect();
        let mut sp=Spectrum::new(); let mut b=Vec::new();
        for _ in 0..6 { b=sp.bytes(&tone); }
        let peak=(0..b.len()).max_by_key(|&k|b[k]).unwrap();
        assert!((4..=6).contains(&peak),"pico de 55 Hz en el bin {peak}");
        assert!(b[peak]>150);
    }
    #[test]
    fn stereo_opposite_phase_does_not_cancel() {
        let rate=48_000.0f32;
        let left:Vec<f32>=(0..N).map(|i|0.5*(2.0*PI*55.0*i as f32/rate).sin()).collect();
        let right:Vec<f32>=left.iter().map(|v|-*v).collect();
        let mono:Vec<f32>=left.iter().zip(&right).map(|(l,r)|(l+r)*0.5).collect();
        let mut ms=Spectrum::new(); let mut ls=Spectrum::new(); let mut rs=Spectrum::new();
        let mb=ms.bytes(&mono); let lb=ls.bytes(&left); let rb=rs.bytes(&right);
        let combined:Vec<u8>=lb.iter().zip(rb).map(|(l,r)|(*l).max(r)).collect();
        assert!(mb.iter().all(|&v|v==0));
        assert!(combined.iter().copied().max().unwrap_or(0)>150);
    }
    #[test]
    fn push_keeps_stereo_channels_separate() {
        let sh=Mutex::new(Shared{
            buf:VecDeque::new(),
            last:Instant::now(),
            callbacks:0,
            callback_error:None,
        });
        push(&sh,[0.4,-0.4,0.2,-0.2].into_iter(),2);
        let g=sh.lock().unwrap();
        assert_eq!(g.buf.len(),2);
        assert_eq!(g.buf[0],[0.4,-0.4]);
        assert_eq!(g.buf[1],[0.2,-0.2]);
    }
    #[test]
    fn silence_is_zero_and_short_input_is_ok() {
        let mut sp=Spectrum::new();
        assert!(sp.bytes(&[]).iter().all(|&v|v==0));
        assert_eq!(sp.bytes(&[0.1;100]).len(),N/2);
    }
}
