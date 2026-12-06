//! Hilo que maneja el teclado: entra al modo en vivo, manda cuadros, y al salir restaura la configuracion y la verifica.
use crate::{
    audio::Audio,
    engine::Engine,
    proto::{self, Hid},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub preset: String,
    pub fps: u32,
    pub bright: u32,
    pub sens: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { preset: "arcoiris".into(), fps: 30, bright: 80, sens: 100 }
    }
}

pub enum Cmd {
    Start,
    Stop,
    Preset(String),
    Fps(u32),
    Bright(u32),
    Sens(u32),
    Recover,
    Quit,
}
pub enum Status {
    Text(String),
    Running(bool),
    Done,
}
pub type Opener = Box<dyn FnMut() -> Result<Box<dyn Hid>, String> + Send>;

pub fn app_dir() -> PathBuf {
    let base = std::env::var("K673_TRAY_DIR").ok().map(PathBuf::from).or_else(|| std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("k673-tray")));
    let d = base.unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".k673-tray"));
    let _ = fs::create_dir_all(&d);
    d
}
pub fn load_settings(dir: &Path) -> Settings {
    fs::read_to_string(dir.join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn save_settings(dir: &Path, s: &Settings) {
    let _ = fs::write(dir.join("settings.json"), serde_json::to_string_pretty(s).unwrap_or_default());
}
pub fn log(dir: &Path, msg: &str) {
    let p = dir.join("k673-tray.log");
    if fs::metadata(&p).map(|m| m.len() > 200_000).unwrap_or(false) {
        let _ = fs::remove_file(&p);
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{secs} {msg}");
    }
}

#[derive(Serialize, Deserialize)]
struct Base {
    at: u64,
    config: Vec<u8>,
}
fn base_path(dir: &Path) -> PathBuf {
    dir.join("livebase.json")
}
fn save_base(dir: &Path, config: &[u8]) -> Result<(), String> {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    fs::write(base_path(dir), serde_json::to_string(&Base { at, config: config.to_vec() }).unwrap()).map_err(|e| format!("no se pudo guardar la copia previa: {e}"))
}
fn read_base(dir: &Path) -> Option<Vec<u8>> {
    let b: Base = serde_json::from_str(&fs::read_to_string(base_path(dir)).ok()?).ok()?;
    proto::has_marker(&b.config).then_some(b.config)
}
/// Devuelve la configuracion previa al teclado (solo si hace falta) y la verifica.
fn restore(dev: &mut dyn Hid, base: &[u8], dir: &Path) -> Result<(), String> {
    let cur = proto::query(dev, &proto::CONFIG_Q)?;
    if cur != base {
        proto::write_config_verified(dev, base)?;
    }
    let _ = fs::remove_file(base_path(dir));
    Ok(())
}

struct Live {
    dev: Box<dyn Hid>,
    base: Vec<u8>,
    name: String,
    audio: Option<Audio>,
    t0: Instant,
    last: Instant,
    next: Instant,
    frames: u64,
    errs: u32,
    stat_t: Instant,
    stat_n: u64,
}
struct Worker {
    rx: Receiver<Cmd>,
    opener: Opener,
    dir: PathBuf,
    notify: Box<dyn Fn(Status) + Send>,
    s: Settings,
    engine: Engine,
    live: Option<Live>,
}

impl Worker {
    fn say(&self, t: impl Into<String>) {
        let t = t.into();
        log(&self.dir, &t);
        (self.notify)(Status::Text(t));
    }
    fn save(&self) {
        save_settings(&self.dir, &self.s);
    }
    fn handle(&mut self, c: Cmd) -> bool {
        match c {
            Cmd::Start => self.start(),
            Cmd::Stop => self.stop(),
            Cmd::Preset(id) => self.set_preset(id),
            Cmd::Fps(v) => {
                self.s.fps = v;
                self.save();
            }
            Cmd::Bright(v) => {
                self.s.bright = v;
                self.save();
            }
            Cmd::Sens(v) => {
                self.s.sens = v;
                self.save();
            }
            Cmd::Recover => self.recover(),
            Cmd::Quit => {
                self.stop();
                return true;
            }
        }
        false
    }
    fn is_audio(&self, id: &str) -> Option<(String, bool)> {
        self.engine.list().iter().find(|p| p.id == id).map(|p| (p.name.clone(), p.audio))
    }
    fn start(&mut self) {
        if self.live.is_some() {
            return;
        }
        match self.try_start() {
            Ok(l) => {
                let n = l.name.clone();
                self.live = Some(l);
                (self.notify)(Status::Running(true));
                self.say(format!("En vivo: {n}"));
            }
            Err(e) => self.say(format!("No se pudo iniciar: {e}")),
        }
    }
    fn try_start(&mut self) -> Result<Live, String> {
        let (name, audio_needed) = self.is_audio(&self.s.preset).ok_or("preset desconocido")?;
        let audio = if audio_needed { Some(Audio::start()?) } else { None };  // primero el audio: si falla no se toca el teclado
        let mut dev = (self.opener)()?;
        let base = proto::query(&mut *dev, &proto::CONFIG_Q)?;
        save_base(&self.dir, &base)?;
        let entered = proto::live_config(&base).and_then(|c| proto::write_config_verified(&mut *dev, &c));
        if let Err(e) = entered {
            let _ = restore(&mut *dev, &base, &self.dir);
            return Err(e);
        }
        sleep(Duration::from_millis(400));  // el teclado repinta al cambiar de modo
        let rate = audio.as_ref().map(|a| a.rate).unwrap_or(48000);
        let ready = proto::send_stream(&mut *dev, &[0u8; 378]).and_then(|_| self.engine.set_preset(&self.s.preset, rate));
        if let Err(e) = ready {
            let _ = restore(&mut *dev, &base, &self.dir);
            return Err(e);
        }
        let now = Instant::now();
        Ok(Live { dev, base, name, audio, t0: now, last: now, next: now, frames: 0, errs: 0, stat_t: now, stat_n: 0 })
    }
    fn set_preset(&mut self, id: String) {
        let Some((name, audio_needed)) = self.is_audio(&id) else { return };
        if self.live.is_some() {
            let has_audio = self.live.as_ref().map(|l| l.audio.is_some()).unwrap_or(false);
            if audio_needed && !has_audio {
                match Audio::start() {
                    Ok(a) => self.live.as_mut().unwrap().audio = Some(a),
                    Err(e) => return self.say(format!("Sin audio: {e}")),
                }
            } else if !audio_needed {
                self.live.as_mut().unwrap().audio = None;
            }
            let rate = self.live.as_ref().and_then(|l| l.audio.as_ref()).map(|a| a.rate).unwrap_or(48000);
            if let Err(e) = self.engine.set_preset(&id, rate) {
                return self.say(format!("Preset: {e}"));
            }
            self.live.as_mut().unwrap().name = name.clone();
            self.say(format!("En vivo: {name}"));
        }
        self.s.preset = id;
        self.save();
    }
    fn step(&mut self) {
        let (fps, sens, bright) = (self.s.fps.clamp(1, 120), self.s.sens as f32 / 100.0, self.s.bright as f32 / 100.0);
        let Some(l) = self.live.as_mut() else { return };
        let now = Instant::now();
        let dt = now.duration_since(l.last).as_secs_f32().min(0.25);
        l.last = now;
        let bytes = match l.audio.as_mut() {
            Some(a) => a.bytes(),
            None => vec![0u8; 1024],
        };
        let t = now.duration_since(l.t0).as_secs_f32();
        let res = self.engine.frame(t, dt, bytes, sens, bright).and_then(|d| proto::send_stream(&mut *l.dev, &d));
        let mut fail = None;
        match res {
            Ok(()) => {
                l.frames += 1;
                l.errs = 0;
            }
            Err(e) => {
                l.errs += 1;
                if l.errs >= 3 {
                    fail = Some(e);
                }
            }
        }
        let interval = Duration::from_secs_f64(1.0 / fps as f64);
        l.next += interval;
        if l.next < now {
            l.next = now + interval;  // si se atrasa no acumula
        }
        let mut stat = None;
        if now.duration_since(l.stat_t) >= Duration::from_secs(3) {
            stat = Some(format!("En vivo: {} ({:.0} cuadros por segundo)", l.name, (l.frames - l.stat_n) as f64 / now.duration_since(l.stat_t).as_secs_f64()));
            l.stat_t = now;
            l.stat_n = l.frames;
        }
        let wait = l.next.saturating_duration_since(Instant::now());
        if let Some(s) = stat {
            (self.notify)(Status::Text(s));
        }
        if let Some(e) = fail {
            self.say(format!("Se detuvo por errores de envio: {e}"));
            self.stop();
            return;
        }
        sleep(wait);
    }
    fn stop(&mut self) {
        let Some(mut l) = self.live.take() else { return };
        l.audio = None;
        sleep(Duration::from_millis(100));
        let msg = match restore(&mut *l.dev, &l.base, &self.dir) {
            Ok(()) => format!("Detenido ({} cuadros). Configuracion restaurada y verificada", l.frames),
            Err(e) => format!("No se pudo restaurar ({e}). Usa Restaurar configuracion anterior"),
        };
        (self.notify)(Status::Running(false));
        self.say(msg);
    }
    /// Solo a pedido del usuario: nunca escribe al conectar. Solo si la configuracion actual todavia tiene los cambios del modo en vivo.
    fn recover(&mut self) {
        if self.live.is_some() {
            return self.say("Primero detene el modo en vivo");
        }
        let Some(base) = read_base(&self.dir) else { return self.say("No hay configuracion anterior guardada") };
        let r = (|| -> Result<String, String> {
            let mut dev = (self.opener)()?;
            let cur = proto::query(&mut *dev, &proto::CONFIG_Q)?;
            if cur == base {
                let _ = fs::remove_file(base_path(&self.dir));
                return Ok("El teclado ya tiene la configuracion anterior".into());
            }
            if !proto::is_live_patched(&cur) {
                return Ok("La configuracion actual no tiene cambios del modo en vivo: no se escribe nada".into());
            }
            restore(&mut *dev, &base, &self.dir)?;
            Ok("Configuracion anterior restaurada y verificada".into())
        })();
        self.say(r.unwrap_or_else(|e| format!("No se pudo restaurar: {e}")));
    }
}

pub fn run(rx: Receiver<Cmd>, opener: Opener, dir: PathBuf, notify: Box<dyn Fn(Status) + Send>) {
    let engine = match Engine::new() {
        Ok(e) => e,
        Err(e) => {
            log(&dir, &format!("no arranco el motor de presets: {e}"));
            notify(Status::Text(format!("Error del motor de presets: {e}")));
            notify(Status::Done);
            return;
        }
    };
    let s = load_settings(&dir);
    let mut w = Worker { rx, opener, dir, notify, s, engine, live: None };
    'main: loop {
        if w.live.is_some() {
            loop {
                match w.rx.try_recv() {
                    Ok(c) => {
                        if w.handle(c) {
                            break 'main;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => break 'main,
                }
            }
            w.step();
        } else {
            match w.rx.recv() {
                Ok(c) => {
                    if w.handle(c) {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    w.stop();
    (w.notify)(Status::Done);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::fake::FakeKb;
    use std::sync::{mpsc, Arc, Mutex};

    fn spawn(kb: &FakeKb, dir: &Path) -> (mpsc::Sender<Cmd>, std::thread::JoinHandle<()>, Arc<Mutex<Vec<String>>>) {
        let (tx, rx) = mpsc::channel();
        let msgs = Arc::new(Mutex::new(Vec::new()));
        let m = msgs.clone();
        let kb = kb.clone();
        let opener: Opener = Box::new(move || Ok(Box::new(kb.clone()) as Box<dyn Hid>));
        let dir = dir.to_path_buf();
        let h = std::thread::spawn(move || {
            run(rx, opener, dir, Box::new(move |s| if let Status::Text(t) = s { m.lock().unwrap().push(t) }))
        });
        (tx, h, msgs)
    }

    #[test]
    fn start_streams_and_stop_restores_config() {
        let dir = std::env::temp_dir().join(format!("k673-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let kb = FakeKb::new();
        let original = kb.0.lock().unwrap().config.clone();
        let (tx, h, _) = spawn(&kb, &dir);
        tx.send(Cmd::Fps(30)).unwrap();
        tx.send(Cmd::Start).unwrap();
        sleep(Duration::from_millis(1300));
        {
            let s = kb.0.lock().unwrap();
            assert!(proto::is_live_patched(&s.config), "debe estar en modo en vivo");
            assert!(s.frames > 5, "cuadros: {}", s.frames);
            assert_eq!(s.last_frame.len(), 378);
            assert!(base_path(&dir).exists());
        }
        tx.send(Cmd::Stop).unwrap();
        sleep(Duration::from_millis(700));
        {
            let s = kb.0.lock().unwrap();
            assert_eq!(s.config, original, "debe restaurar la configuracion");
            assert!(!base_path(&dir).exists());
            assert_eq!(s.config_writes, 2);
        }
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();
    }

    #[test]
    fn quit_while_live_restores_and_recover_only_when_patched() {
        let dir = std::env::temp_dir().join(format!("k673-test2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let kb = FakeKb::new();
        let original = kb.0.lock().unwrap().config.clone();
        let (tx, h, _) = spawn(&kb, &dir);
        tx.send(Cmd::Preset("aurora".into())).unwrap();
        tx.send(Cmd::Start).unwrap();
        sleep(Duration::from_millis(900));
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();
        assert_eq!(kb.0.lock().unwrap().config, original);
        // sesion interrumpida: queda el archivo y la configuracion parcheada
        save_base(&dir, &original).unwrap();
        kb.0.lock().unwrap().config = proto::live_config(&original).unwrap();
        let (tx, h, _) = spawn(&kb, &dir);
        tx.send(Cmd::Recover).unwrap();
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();
        assert_eq!(kb.0.lock().unwrap().config, original);
        // configuracion distinta y sin parche: no se escribe
        let mut changed = original.clone();
        changed[58] = 1;
        save_base(&dir, &original).unwrap();
        kb.0.lock().unwrap().config = changed.clone();
        let writes = kb.0.lock().unwrap().config_writes;
        let (tx, h, _) = spawn(&kb, &dir);
        tx.send(Cmd::Recover).unwrap();
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();
        assert_eq!(kb.0.lock().unwrap().config, changed);
        assert_eq!(kb.0.lock().unwrap().config_writes, writes);
    }
}
