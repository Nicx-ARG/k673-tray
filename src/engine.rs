//! Presets y analizador de audio: el mismo JavaScript que usa la pagina web, ejecutado con QuickJS.
use rquickjs::{Context, Function, Runtime};

const PROTO: &str = include_str!("../js/k673-protocol.js");
const LIVE: &str = include_str!("../js/k673-live.js");
const GLUE: &str = r#"
var G = { p: null, st: null, an: null };
function presetList() { return LIVE.PRESETS.map(p => p.id + "|" + p.name + "|" + (p.audio ? 1 : 0)).join("\n"); }
function keyList() { return K673.KEYS.map(k => [k.label, k.off, k.x, k.y, k.w, k.h].join("|")).join("\n"); }
function setPreset(id, rate) { G.p = LIVE.PRESETS.find(x => x.id === id); G.st = G.p.init ? G.p.init() : {}; G.an = LIVE.makeAnalyzer(rate, 4096); }
function frame(n, bytes, keys) {
  const a = G.p.audio ? G.an.update(bytes, n[1], n[2], n[10], n[11]) : LIVE.SILENT;
  const opt = { floor: n[4], tint: n[8] ? [n[5], n[6], n[7]] : null };
  const speed = Math.min(2.0, Math.max(0.25, n[9]));
  return Array.from(LIVE.renderFrame(G.p, G.st, n[0] * speed, n[1] * speed, a, n[3], opt, keys, false).data);
}
"#;

#[derive(Clone, Debug)]
pub struct PresetInfo {
    pub id: String,
    pub name: String,
    pub audio: bool,
}
#[derive(Clone, Debug)]
pub struct KeyInfo {
    pub label: String,
    pub off: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
/// Ajustes que se aplican a cada cuadro.
#[derive(Clone, Debug)]
pub struct Opts {
    pub sens: f32,
    pub master: f32,
    pub floor: f32,
    pub tint: Option<[u8; 3]>,
    pub speed: f32,
    pub bass_sens: f32,
    pub treble_sens: f32,
}

pub struct Engine {
    _rt: Runtime,
    ctx: Context,
    presets: Vec<PresetInfo>,
    keys: Vec<KeyInfo>,
}

fn js<T>(r: rquickjs::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}
fn parse_key(l: &str) -> Option<KeyInfo> {
    let p: Vec<&str> = l.rsplitn(6, '|').collect();  // la etiqueta puede ser cualquier caracter
    if p.len() != 6 {
        return None;
    }
    Some(KeyInfo { label: p[5].into(), off: p[4].parse().ok()?, x: p[3].parse().ok()?, y: p[2].parse().ok()?, w: p[1].parse().ok()?, h: p[0].parse().ok()? })
}
fn call0(ctx: &Context, name: &str) -> Result<String, String> {
    js(ctx.with(|c| c.globals().get::<_, Function>(name)?.call(())))
}

impl Engine {
    pub fn new() -> Result<Engine, String> {
        let rt = js(Runtime::new())?;
        let ctx = js(Context::full(&rt))?;
        js(ctx.with(|c| {
            c.eval::<(), _>(PROTO)?;
            c.eval::<(), _>(LIVE)?;
            c.eval::<(), _>(GLUE)
        }))?;
        let presets = call0(&ctx, "presetList")?
            .lines()
            .filter_map(|l| {
                let p: Vec<&str> = l.split('|').collect();
                (p.len() == 3).then(|| PresetInfo { id: p[0].into(), name: p[1].into(), audio: p[2] == "1" })
            })
            .collect();
        let keys = call0(&ctx, "keyList")?.lines().filter_map(parse_key).collect();
        Ok(Engine { _rt: rt, ctx, presets, keys })
    }
    pub fn list(&self) -> &[PresetInfo] {
        &self.presets
    }
    pub fn keys(&self) -> &[KeyInfo] {
        &self.keys
    }
    pub fn set_preset(&mut self, id: &str, rate: u32) -> Result<(), String> {
        js(self.ctx.with(|c| c.globals().get::<_, Function>("setPreset")?.call::<_, ()>((id, rate))))
    }
    /// Un cuadro de 378 bytes. `bytes`: espectro de 1024 valores (se ignora si el preset no usa audio).
    pub fn frame(&mut self, t: f32, dt: f32, bytes: Vec<u8>, o: &Opts) -> Result<Vec<u8>, String> {
        self.frame_with_keys(t, dt, bytes, o, &[])
    }
    pub fn frame_with_keys(&mut self, t: f32, dt: f32, bytes: Vec<u8>, o: &Opts, keys: &[usize]) -> Result<Vec<u8>, String> {
        let t3 = o.tint.unwrap_or([0, 0, 0]);
        let n: Vec<f64> = vec![t as f64, dt as f64, o.sens as f64, o.master as f64, o.floor as f64, t3[0] as f64, t3[1] as f64, t3[2] as f64, o.tint.is_some() as u8 as f64, o.speed as f64, o.bass_sens as f64, o.treble_sens as f64];
        let key_events: Vec<u32> = keys.iter().map(|&index| index as u32).collect();
        let out: Vec<u8> = js(self.ctx.with(|c| c.globals().get::<_, Function>("frame")?.call((n, bytes, key_events))))?;
        if out.len() != 378 {
            return Err(format!("el preset devolvio {} bytes en vez de 378", out.len()));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn opts() -> Opts {
        Opts { sens: 1.0, master: 0.8, floor: 0.0, tint: None, speed: 1.0, bass_sens: 1.4, treble_sens: 1.0 }
    }
    #[test]
    fn all_presets_render_valid_frames() {
        let mut e = Engine::new().unwrap();
        let list = e.list().to_vec();
        let ids: Vec<&str> = list.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec![
            "fuego", "oceano", "chispas", "lava", "retro-snake",
            "bruma", "orbita", "marquesina", "nebulosa", "eclipse",
            "onda-tecla", "destello-tecla", "rastro-teclas", "halo-tecla", "eco-tecla",
            "vu", "impacto", "radial", "equalizador", "matriz", "resonancia",
        ]);
        assert_eq!(list.iter().filter(|p| p.audio).count(), 6);
        assert_eq!(e.keys().len(), 81);
        assert!(e.keys().iter().any(|k| k.label == "\\") && e.keys().iter().any(|k| k.label == "Q" && k.off == 24));
        let mut loud = vec![0u8; 2048];
        for b in loud.iter_mut().take(60) {
            *b = 255;
        }
        for p in &list {
            e.set_preset(&p.id, 48000).unwrap();
            let mut f = Vec::new();
            for i in 0..8 {
                let bytes = if i % 2 == 0 { loud.clone() } else { vec![0u8; 2048] };
                f = e.frame(i as f32 * 0.05, 0.05, bytes, &opts())
                    .unwrap_or_else(|err| panic!("el preset '{}' fallo en el cuadro {}: {}", p.id, i, err));
            }
            assert_eq!(f.len(), 378, "{}", p.id);
        }
    }
    #[test]
    fn equalizer_reacts_to_loud_bytes() {
        let mut e = Engine::new().unwrap();
        e.set_preset("equalizador", 48000).unwrap();
        let quiet = e.frame(0.0, 0.03, vec![0u8; 2048], &opts()).unwrap();
        let mut loud = vec![0u8; 2048];
        for b in loud.iter_mut().take(300) {
            *b = 255;
        }
        let a: u32 = quiet.iter().map(|&v| v as u32).sum();
        let mut b = 0;
        for _ in 0..3 {
            b = e.frame(0.1, 0.03, loud.clone(), &opts()).unwrap().iter().map(|&v| v as u32).sum();
        }
        assert!(b > a * 3, "{a} vs {b}");
    }


    #[test]
    fn marquesina_keeps_animating_after_a_minute() {
        let mut e = Engine::new().unwrap();
        e.set_preset("marquesina", 48000).unwrap();
        let frame = e.frame(60.0, 0.033, vec![0u8; 2048], &Opts { master: 1.0, floor: 0.0, ..opts() }).unwrap();
        assert!(frame.iter().any(|&value| value > 0), "la secuencia cíclica no debe apagarse con el tiempo");
    }

    #[test]
    fn replacement_audio_visualizers_react_to_spectrum_data() {
        let mut e = Engine::new().unwrap();
        let mut mids = vec![0u8; 2048];
        for value in mids.iter_mut().take(188).skip(16) { *value = 255; }
        let mut full = vec![0u8; 2048];
        for value in full.iter_mut().take(850).skip(2) { *value = 255; }

        for (id, signal) in [("equalizador", full.clone()), ("matriz", mids), ("resonancia", full)] {
            e.set_preset(id, 48000).unwrap();
            let mut frame = vec![0u8; 378];
            for step in 0..10 {
                frame = e.frame(step as f32 * 0.05, 0.05, signal.clone(), &Opts { master: 1.0, ..opts() })
                    .unwrap_or_else(|err| panic!("{id}: {err}"));
            }
            let energy: u32 = frame.iter().map(|&v| v as u32).sum();
            assert!(energy > 0, "{id} debe responder a la señal de audio");
        }
    }

    #[test]
    fn treble_sensitivity_changes_high_frequency_visualizers() {
        let mut e = Engine::new().unwrap();
        e.set_preset("equalizador", 48000).unwrap();
        let mut highs = vec![0u8; 2048];
        for value in highs.iter_mut().take(850).skip(188) { *value = 20; }
        let normal = e.frame(0.0, 0.05, highs.clone(), &Opts { master: 1.0, treble_sens: 1.0, ..opts() }).unwrap();
        e.set_preset("equalizador", 48000).unwrap();
        let boosted = e.frame(0.0, 0.05, highs, &Opts { master: 1.0, treble_sens: 2.5, ..opts() }).unwrap();
        assert_ne!(normal, boosted, "la sensibilidad de agudos debe modificar las barras altas");
    }

    #[test]
    fn bass_sensitivity_changes_low_frequency_visualizers() {
        let mut e = Engine::new().unwrap();
        e.set_preset("equalizador", 48000).unwrap();
        let mut lows = vec![0u8; 2048];
        for value in lows.iter_mut().take(16).skip(2) { *value = 20; }
        let normal = e.frame(0.0, 0.05, lows.clone(), &Opts { master: 1.0, bass_sens: 1.0, ..opts() }).unwrap();
        e.set_preset("equalizador", 48000).unwrap();
        let boosted = e.frame(0.0, 0.05, lows, &Opts { master: 1.0, bass_sens: 2.5, ..opts() }).unwrap();
        assert_ne!(normal, boosted, "la respuesta de graves debe modificar las barras bajas");
    }

    #[test]
    fn key_reactive_presets_change_when_the_k673_reports_a_press() {
        let mut e = Engine::new().unwrap();
        for id in ["onda-tecla", "destello-tecla", "rastro-teclas", "halo-tecla", "eco-tecla"] {
            e.set_preset(id, 48000).unwrap();
            let quiet = e.frame_with_keys(0.0, 0.033, vec![0; 2048], &Opts { master: 1.0, ..opts() }, &[]).unwrap();
            let pressed = e.frame_with_keys(0.0, 0.033, vec![0; 2048], &Opts { master: 1.0, ..opts() }, &[10]).unwrap();
            assert_ne!(quiet, pressed, "{id} debe reaccionar a una pulsación");
        }
    }

    #[test]
    fn key_reactive_effects_have_distinct_spatial_signatures() {
        let mut e = Engine::new().unwrap();
        let keys = e.keys().to_vec();
        let origin = 10usize;
        let origin_key = &keys[origin];
        let neighbor = keys.iter().enumerate()
            .filter(|(index, _)| *index != origin)
            .min_by(|(_, a), (_, b)| {
                let da = ((a.x - origin_key.x) * 0.82).powi(2) + ((a.y - origin_key.y) * 2.615).powi(2);
                let db = ((b.x - origin_key.x) * 0.82).powi(2) + ((b.y - origin_key.y) * 2.615).powi(2);
                da.total_cmp(&db)
            })
            .map(|(index, _)| index)
            .unwrap();
        let frame_for = |engine: &mut Engine, preset: &str| {
            engine.set_preset(preset, 48000).unwrap();
            engine.frame_with_keys(0.0, 0.033, vec![0; 2048], &Opts { master: 1.0, ..opts() }, &[origin]).unwrap()
        };
        let direct = frame_for(&mut e, "destello-tecla");
        let direct_neighbor_energy: u32 = direct[keys[neighbor].off..keys[neighbor].off + 3].iter().map(|v| *v as u32).sum();
        assert_eq!(direct_neighbor_energy, 0, "Destello solo debe iluminar la tecla pulsada");

        let trail = frame_for(&mut e, "rastro-teclas");
        let trail_neighbor_energy: u32 = trail[keys[neighbor].off..keys[neighbor].off + 3].iter().map(|v| *v as u32).sum();
        assert!(trail_neighbor_energy > 0, "Rastro debe extender una estela espacial a teclas cercanas");

        let wave = frame_for(&mut e, "onda-tecla");
        let echo = frame_for(&mut e, "eco-tecla");
        assert_ne!(wave, echo, "Onda radial y Eco horizontal deben tener firmas visuales distintas");

        let halo = frame_for(&mut e, "halo-tecla");
        let halo_neighbor_energy: u32 = halo[keys[neighbor].off..keys[neighbor].off + 3].iter().map(|v| *v as u32).sum();
        assert!(halo_neighbor_energy > 0, "Halo debe iluminar suavemente las teclas vecinas");
    }

    #[test]
    fn radial_preset_is_completely_dark_in_silence() {
        let mut e = Engine::new().unwrap();
        e.set_preset("radial", 48000).unwrap();
        let silent = e.frame(0.0, 0.05, vec![0u8; 2048], &Opts { master: 1.0, floor: 0.0, ..opts() }).unwrap();
        assert!(silent.iter().all(|&v| v == 0), "Pulso radial no debe iluminar teclas durante el silencio");
    }

    #[test]
    fn radial_preset_reacts_to_audio() {
        let mut e = Engine::new().unwrap();
        e.set_preset("radial", 48000).unwrap();
        let silent = e.frame(0.0, 0.05, vec![0u8; 2048], &Opts { master: 1.0, ..opts() }).unwrap();

        let mut loud = vec![0u8; 2048];
        for b in loud.iter_mut().take(60) {
            *b = 255;
        }
        let mut audible = silent.clone();
        for i in 0..16 {
            audible = e.frame(i as f32 * 0.05, 0.05, loud.clone(), &Opts { master: 1.0, ..opts() }).unwrap();
        }

        let silent_energy: u32 = silent.iter().map(|&v| v as u32).sum();
        let audible_energy: u32 = audible.iter().map(|&v| v as u32).sum();
        assert!(audible_energy > silent_energy, "Pulso radial no aumenta su respuesta ante audio: {silent_energy} vs {audible_energy}");
    }
    #[test]
    fn bass_visualizers_respond_to_a_bass_transient() {
        let mut e = Engine::new().unwrap();
        let mut bass = vec![0u8; 2048];
        for value in bass.iter_mut().take(16).skip(2) {
            *value = 255;
        }
        for id in ["impacto"] {
            e.set_preset(id, 48000).unwrap();
            let _ = e.frame(0.0, 0.05, vec![0u8; 2048], &Opts { master: 1.0, ..opts() }).unwrap();
            let response = e.frame(0.05, 0.05, bass.clone(), &Opts { master: 1.0, ..opts() }).unwrap();
            let energy: u32 = response.iter().map(|&v| v as u32).sum();
            assert!(energy > 0, "{id} debe responder a un transitorio de graves");
        }
    }

    #[test]
    fn effect_speed_changes_animation_rate() {
        let mut e = Engine::new().unwrap();
        e.set_preset("orbita", 48000).unwrap();
        let slow = e.frame(0.2, 0.03, vec![0u8; 2048], &Opts { speed: 0.5, master: 1.0, ..opts() }).unwrap();
        e.set_preset("orbita", 48000).unwrap();
        let fast = e.frame(0.2, 0.03, vec![0u8; 2048], &Opts { speed: 2.0, master: 1.0, ..opts() }).unwrap();
        assert_ne!(slow, fast, "la velocidad no debe cambiar los cuadros por segundo, pero sí la animación");
    }

    #[test]
    fn black_level_removes_dim_background() {
        let mut e = Engine::new().unwrap();
        e.set_preset("vu", 48000).unwrap();
        let silent = vec![0u8; 2048];
        let natural = e.frame(0.0, 0.03, silent.clone(), &opts()).unwrap();
        assert!(natural.iter().any(|&v| v > 0), "sin nivel de negro hay un fondo tenue");
        let cut = e.frame(0.0, 0.03, silent, &Opts { floor: 0.06, ..opts() }).unwrap();
        assert!(cut.iter().all(|&v| v == 0), "con nivel de negro el fondo es negro");
    }
    #[test]
    fn single_color_keeps_the_shape_in_one_hue() {
        let mut e = Engine::new().unwrap();
        e.set_preset("nebulosa", 48000).unwrap();
        let f = e.frame(1.0, 0.03, vec![0u8; 2048], &Opts { tint: Some([255, 255, 255]), ..opts() }).unwrap();
        let keys = e.keys().to_vec();
        let mut levels = std::collections::HashSet::new();
        for k in keys {
            let (r, g, b) = (f[k.off], f[k.off + 1], f[k.off + 2]);
            assert!(r == g && g == b, "blanco puro en {}", k.label);
            levels.insert(r);
        }
        assert!(levels.len() > 5, "el efecto conserva sus variaciones de brillo");
        let red = e.frame(1.0, 0.03, vec![0u8; 2048], &Opts { tint: Some([255, 0, 0]), ..opts() }).unwrap();
        assert!(e.keys().iter().all(|k| red[k.off + 1] == 0 && red[k.off + 2] == 0));
    }
    #[test]
    #[ignore]
    fn bench_ms_per_frame() {
        let mut e = Engine::new().unwrap();
        let bytes: Vec<u8> = (0..1024).map(|i| (i % 200) as u8).collect();
        let list = e.list().to_vec();
        let mut total = 0.0;
        for p in &list {
            e.set_preset(&p.id, 48000).unwrap();
            let t0 = std::time::Instant::now();
            for i in 0..300 {
                e.frame(i as f32 / 30.0, 1.0 / 30.0, bytes.clone(), &opts()).unwrap();
            }
            total += t0.elapsed().as_secs_f64() * 1000.0 / 300.0;
        }
        println!("promedio {:.3} ms por cuadro", total / list.len() as f64);
    }
}
