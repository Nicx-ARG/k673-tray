//! Presets y analizador de audio: el mismo JavaScript que usa la pagina web, ejecutado con QuickJS.
use rquickjs::{Context, Function, Runtime};

const PROTO: &str = include_str!("../js/k673-protocol.js");
const LIVE: &str = include_str!("../js/k673-live.js");
const GLUE: &str = r#"
var G = { p: null, st: null, an: null };
function presetList() { return LIVE.PRESETS.map(p => p.id + "|" + p.name + "|" + (p.audio ? 1 : 0)).join("\n"); }
function setPreset(id, rate) { G.p = LIVE.PRESETS.find(x => x.id === id); G.st = G.p.init ? G.p.init() : {}; G.an = LIVE.makeAnalyzer(rate, 2048); }
function frame(t, dt, bytes, sens, master) {
  const a = G.p.audio ? G.an.update(bytes, dt, sens) : LIVE.SILENT;
  return Array.from(LIVE.renderFrame(G.p, G.st, t, dt, a, master).data);
}
"#;

#[derive(Clone, Debug)]
pub struct PresetInfo {
    pub id: String,
    pub name: String,
    pub audio: bool,
}

pub struct Engine {
    _rt: Runtime,
    ctx: Context,
    presets: Vec<PresetInfo>,
}

fn js<T>(r: rquickjs::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

impl Engine {
    pub fn new() -> Result<Engine, String> {
        let rt = js(Runtime::new())?;
        let ctx = js(Context::full(&rt))?;
        let list: String = js(ctx.with(|c| {
            c.eval::<(), _>(PROTO)?;
            c.eval::<(), _>(LIVE)?;
            c.eval::<(), _>(GLUE)?;
            c.globals().get::<_, Function>("presetList")?.call(())
        }))?;
        let presets = list
            .lines()
            .filter_map(|l| {
                let p: Vec<&str> = l.split('|').collect();
                (p.len() == 3).then(|| PresetInfo { id: p[0].into(), name: p[1].into(), audio: p[2] == "1" })
            })
            .collect();
        Ok(Engine { _rt: rt, ctx, presets })
    }
    pub fn list(&self) -> &[PresetInfo] {
        &self.presets
    }
    pub fn set_preset(&mut self, id: &str, rate: u32) -> Result<(), String> {
        js(self.ctx.with(|c| c.globals().get::<_, Function>("setPreset")?.call::<_, ()>((id, rate))))
    }
    /// Un cuadro de 378 bytes. `bytes`: espectro de 1024 valores (se ignora si el preset no usa audio).
    pub fn frame(&mut self, t: f32, dt: f32, bytes: Vec<u8>, sens: f32, master: f32) -> Result<Vec<u8>, String> {
        let out: Vec<u8> = js(self.ctx.with(|c| c.globals().get::<_, Function>("frame")?.call((t as f64, dt as f64, bytes, sens as f64, master as f64))))?;
        if out.len() != 378 {
            return Err(format!("el preset devolvio {} bytes en vez de 378", out.len()));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_presets_render_valid_frames() {
        let mut e = Engine::new().unwrap();
        let list = e.list().to_vec();
        assert!(list.len() >= 29 && list.iter().filter(|p| p.audio).count() >= 14);
        let mut loud = vec![0u8; 1024];
        for b in loud.iter_mut().take(60) {
            *b = 255;
        }
        for p in &list {
            e.set_preset(&p.id, 48000).unwrap();
            let mut f = Vec::new();
            for i in 0..8 {
                let bytes = if i % 2 == 0 { loud.clone() } else { vec![0u8; 1024] };
                f = e.frame(i as f32 * 0.05, 0.05, bytes, 1.0, 0.8).unwrap();
            }
            assert_eq!(f.len(), 378, "{}", p.id);
        }
    }
    #[test]
    fn spectrum_preset_reacts_to_loud_bytes() {
        let mut e = Engine::new().unwrap();
        e.set_preset("espectro", 48000).unwrap();
        let quiet = e.frame(0.0, 0.03, vec![0u8; 1024], 1.0, 1.0).unwrap();
        let mut loud = vec![0u8; 1024];
        for b in loud.iter_mut().take(300) {
            *b = 255;
        }
        let a: u32 = quiet.iter().map(|&v| v as u32).sum();
        let mut b = 0;
        for _ in 0..3 {
            b = e.frame(0.1, 0.03, loud.clone(), 1.0, 1.0).unwrap().iter().map(|&v| v as u32).sum();
        }
        assert!(b > a * 3, "{a} vs {b}");
    }
    #[test]
    #[ignore]
    fn bench_ms_per_frame() {
        let mut e = Engine::new().unwrap();
        let bytes: Vec<u8> = (0..1024).map(|i| (i % 200) as u8).collect();
        let mut worst = (0.0f64, String::new());
        let mut total = 0.0;
        let list = e.list().to_vec();
        for p in &list {
            e.set_preset(&p.id, 48000).unwrap();
            let t0 = std::time::Instant::now();
            for i in 0..300 {
                e.frame(i as f32 / 30.0, 1.0 / 30.0, bytes.clone(), 1.0, 0.8).unwrap();
            }
            let ms = t0.elapsed().as_secs_f64() * 1000.0 / 300.0;
            total += ms;
            if ms > worst.0 {
                worst = (ms, p.id.clone());
            }
        }
        println!("promedio {:.3} ms por cuadro, peor {} con {:.3} ms", total / list.len() as f64, worst.1, worst.0);
    }
}
