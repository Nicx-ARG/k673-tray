//! Hilo que maneja el teclado: vista previa, modo en vivo, y al salir restaura la configuracion y la verifica.
use crate::{
    audio::Audio,
    engine::{Engine, Opts},
    proto::{self, Hid},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, mpsc::Receiver, Arc, Mutex, OnceLock},
    thread::{park_timeout, sleep},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PresetOptions {
    pub fps: u32,
    pub speed: u32,
    pub bass_sens: u32,
    pub treble_sens: u32,
    pub link_bass_sens: bool,
    pub link_treble_sens: bool,
    pub bright: u32,
    pub sens: u32,
    pub floor: u32,
    pub use_color: bool,
    pub color: [u8; 3],
    pub key_delay_ms: u32,
    pub shadow_strength: u32,
    pub shadow_duration_ms: u32,
}
impl Default for PresetOptions {
    fn default() -> Self {
        Self { fps: 30, speed: 100, bass_sens: 140, treble_sens: 100, link_bass_sens: false, link_treble_sens: false, bright: 80, sens: 100, floor: 6, use_color: false, color: [255, 255, 255], key_delay_ms: 0, shadow_strength: 72, shadow_duration_ms: 320 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub preset: String,
    pub fps: u32,
    pub speed: u32,
    pub bass_sens: u32,
    pub treble_sens: u32,
    pub link_bass_sens: bool,
    pub link_treble_sens: bool,
    pub shadow_keys: bool,
    pub key_delay_ms: u32,
    pub shadow_strength: u32,
    pub shadow_duration_ms: u32,
    pub minimize_to_tray: bool,
    pub bright: u32,
    pub sens: u32,
    pub floor: u32,
    pub use_color: bool,
    pub color: [u8; 3],
    pub ui_scale: u32,
    pub per_preset: bool,
    pub preset_options: BTreeMap<String, PresetOptions>,
    // Legacy settings retained so older settings.json files deserialize compatibly.
    // The current Estudio layout does not read these sidebar fields.
    pub sidebar_open: bool,
    pub sidebar_width: u32,
    pub ignored_keys: Vec<String>,
    pub glass_opacity: u32,
    pub glass_enabled: bool,
    pub theme: String,
    pub glass_mode: String,
    pub preview_height: u32,
    pub preview_fps: u32,
    pub preview_3d: bool,
    pub preview_table: bool,
    pub reduce_animations: bool,
    pub color_picker_shape: String,
    pub custom_colors: Vec<[u8; 3]>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            preset: "bruma".into(), fps: 30, speed: 100, bass_sens: 140, treble_sens: 100,
            link_bass_sens: false, link_treble_sens: false, shadow_keys: false,
            key_delay_ms: 0, shadow_strength: 72, shadow_duration_ms: 320,
            minimize_to_tray: true, bright: 80, sens: 100, floor: 6,
            use_color: false, color: [255, 255, 255], ui_scale: 100,
            per_preset: false, preset_options: BTreeMap::new(),
            sidebar_open: true, sidebar_width: 230, ignored_keys: Vec::new(), glass_opacity: 72, glass_enabled: true,
            theme: "grafito".into(), glass_mode: "acrylic".into(), preview_height: 210, preview_fps: 24, preview_3d: true, preview_table: false,
            reduce_animations: false, color_picker_shape: "square".into(), custom_colors: Vec::new(),
        }
    }
}
impl Settings {
    fn effect_options(&self) -> PresetOptions {
        PresetOptions {
            fps: self.fps, speed: self.speed, bass_sens: self.bass_sens, treble_sens: self.treble_sens,
            link_bass_sens: self.link_bass_sens, link_treble_sens: self.link_treble_sens,
            bright: self.bright, sens: self.sens, floor: self.floor,
            use_color: self.use_color, color: self.color,
            key_delay_ms: self.key_delay_ms, shadow_strength: self.shadow_strength,
            shadow_duration_ms: self.shadow_duration_ms,
        }
    }

    fn apply_effect_options(&mut self, options: PresetOptions) {
        self.fps = options.fps;
        self.speed = options.speed;
        self.bass_sens = options.bass_sens;
        self.treble_sens = options.treble_sens;
        self.link_bass_sens = options.link_bass_sens;
        self.link_treble_sens = options.link_treble_sens;
        self.bright = options.bright;
        self.sens = options.sens;
        self.floor = options.floor;
        self.use_color = options.use_color;
        self.color = options.color;
        self.key_delay_ms = options.key_delay_ms;
        self.shadow_strength = options.shadow_strength;
        self.shadow_duration_ms = options.shadow_duration_ms;
    }

    /// Switches preset while keeping an independent settings snapshot when enabled.
    pub fn select_preset(&mut self, preset: &str) {
        if self.preset == preset {
            return;
        }
        if self.per_preset {
            let current = self.effect_options();
            self.preset_options.insert(self.preset.clone(), current.clone());
            self.preset = preset.to_owned();
            let next = self.preset_options.get(preset).cloned().unwrap_or(current);
            self.apply_effect_options(next.clone());
            self.preset_options.entry(preset.to_owned()).or_insert(next);
        } else {
            self.preset = preset.to_owned();
        }
    }

    pub fn set_per_preset(&mut self, enabled: bool) {
        if enabled && !self.per_preset {
            self.preset_options.insert(self.preset.clone(), self.effect_options());
        }
        self.per_preset = enabled;
    }

    pub fn sync_active_preset(&mut self) {
        if self.per_preset {
            self.preset_options.insert(self.preset.clone(), self.effect_options());
        }
    }

    fn opts(&self) -> Opts {
        Opts {
            sens: self.sens as f32 / 100.0,
            master: self.bright as f32 / 100.0,
            floor: self.floor as f32 / 100.0,
            tint: self.use_color.then_some(self.color),
            speed: self.speed.clamp(25, 200) as f32 / 100.0,
            bass_sens: (if self.link_bass_sens { self.sens } else { self.bass_sens }).clamp(50, 300) as f32 / 100.0,
            treble_sens: (if self.link_treble_sens { self.sens } else { self.treble_sens }).clamp(50, 300) as f32 / 100.0,
        }
    }
}

fn shadow_strength_factor(value: u32) -> f32 {
    value.min(100) as f32 * 2.0 / 100.0
}

fn normalize_preset(settings: &mut Settings, engine: &Engine) {
    if !engine.list().iter().any(|preset| preset.id == settings.preset) {
        settings.preset = Settings::default().preset;
    }
}

fn apply_key_exclusions(data: &mut [u8], keys: &[crate::engine::KeyInfo], ignored: &[String]) {
    for key in keys {
        if ignored.iter().any(|label| label == &key.label) && key.off + 3 <= data.len() {
            data[key.off..key.off + 3].fill(0);
        }
    }
}

pub enum Cmd {
    Settings(Settings),
    Start,
    Stop,
    Ping,
    Recover,
    ProbeKeymap,
    Quit,
}
/// Estado que lee la ventana.
#[derive(Default)]
pub struct Shared {
    pub colors: Vec<[u8; 3]>,
    pub status: String,
    pub running: bool,
    pub done: bool,
    /// Último volcado de matrices leído. Cada posición corresponde a Base/Fn1/Fn2/Tap.
    pub keymap_layers: Vec<Option<Vec<u8>>>,
}
pub type Opener = Box<dyn FnMut() -> Result<Box<dyn Hid>, String> + Send>;
pub type Wake = Box<dyn Fn() + Send>;

/// Intenta restaurar con el handle actual y luego con conexiones nuevas.
/// Si el teclado se desconectó entre el último cuadro y la restauración,
/// no se pierde la copia de seguridad y se vuelve a enumerar el dispositivo.
fn restore_with_retries(
    initial: Box<dyn Hid>,
    opener: &mut Opener,
    base: &[u8],
    dir: &Path,
) -> Result<(), String> {
    let mut current = Some(initial);
    let mut errors = Vec::new();
    for attempt in 0..4 {
        if current.is_none() {
            sleep(Duration::from_millis(150 * (attempt as u64 + 1)));
            match opener() {
                Ok(dev) => current = Some(dev),
                Err(error) => {
                    errors.push(format!("reconexión {}: {error}", attempt + 1));
                    continue;
                }
            }
        }
        let mut dev = current.take().expect("device was opened for this attempt");
        match restore(&mut *dev, base, dir) {
            Ok(()) => return Ok(()),
            Err(error) => errors.push(format!("intento {}: {error}", attempt + 1)),
        }
    }
    Err(format!(
        "no se pudo restaurar tras cuatro intentos. La copia anterior sigue guardada. {}",
        errors.join(" | ")
    ))
}

/// Recuperación manual: reabre el K673, consulta su estado y solo restaura
/// si la configuración sigue conteniendo el parche del modo en vivo.
fn recover_backup_with_retries(
    opener: &mut Opener,
    base: &[u8],
    dir: &Path,
) -> Result<String, String> {
    let mut errors = Vec::new();
    for attempt in 0..4 {
        if attempt > 0 {
            sleep(Duration::from_millis(150 * (attempt as u64 + 1)));
        }
        let mut dev = match opener() {
            Ok(dev) => dev,
            Err(error) => {
                errors.push(format!("reconexión {}: {error}", attempt + 1));
                continue;
            }
        };
        if let Err(error) = proto::query(&mut *dev, &proto::IDENTITY_Q)
            .and_then(|identity| proto::validate_identity(&identity)) {
            errors.push(format!("identidad {}: {error}", attempt + 1));
            continue;
        }
        let current = match proto::query(&mut *dev, &proto::CONFIG_Q) {
            Ok(config) => config,
            Err(error) => {
                errors.push(format!("lectura {}: {error}", attempt + 1));
                continue;
            }
        };
        if current == base {
            let _ = fs::remove_file(base_path(dir));
            return Ok("El teclado ya tiene la configuración anterior".into());
        }
        if !proto::is_live_patched(&current) {
            return Ok("La configuración actual no tiene cambios del modo en vivo: no se escribe nada".into());
        }
        match restore(&mut *dev, base, dir) {
            Ok(()) => return Ok("Configuración anterior restaurada y verificada".into()),
            Err(error) => errors.push(format!("restauración {}: {error}", attempt + 1)),
        }
    }
    Err(format!(
        "no se pudo recuperar el teclado tras cuatro intentos. La copia anterior sigue guardada. {}",
        errors.join(" | ")
    ))
}

pub fn app_dir() -> PathBuf {
    let base = std::env::var("K673_TRAY_DIR").ok().map(PathBuf::from).or_else(|| std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("k673-tray")));
    let d = base.unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".k673-tray"));
    let _ = fs::create_dir_all(&d);
    d
}
pub fn load_settings(dir: &Path) -> Settings {
    fs::read_to_string(dir.join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub(crate) fn atomic_write(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("no se pudo crear {}: {e}", parent.display()))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("k673-data");
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let tmp = parent.join(format!(".{name}.{}.{}.tmp", std::process::id(), nonce));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("no se pudo guardar {} de forma segura: {e}", path.display()));
    }
    Ok(())
}
fn save_settings(dir: &Path, s: &Settings) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(s).map_err(|e| format!("no se pudieron serializar los ajustes: {e}"))?;
    atomic_write(&dir.join("settings.json"), &data)
}
struct LogThrottleEntry {
    last_logged: Instant,
    suppressed: u64,
    suppression_started: Option<Instant>,
    last_suppressed_message: Option<String>,
}
static LOG_THROTTLE: OnceLock<Mutex<HashMap<String, LogThrottleEntry>>> = OnceLock::new();
static LOG_SESSION_STARTED: OnceLock<()> = OnceLock::new();

fn begin_log_session(dir: &Path) {
    LOG_SESSION_STARTED.get_or_init(|| {
        let path = dir.join("k673-tray.log");
        if fs::metadata(&path).map(|meta| meta.len() > 0).unwrap_or(false) {
            let previous = dir.join("k673-tray.log.1");
            let _ = fs::remove_file(&previous);
            let _ = fs::rename(&path, previous);
        }
        append_log_line(dir, "=== Nueva sesión de K673 Studio ===");
    });
}

fn log_throttle_key(path: &Path, msg: &str) -> (String, Duration) {
    let (category, cooldown) = if msg.starts_with("Sesión finalizada:") {
        ("Resumen de sesión".to_owned(), Duration::from_secs(1))
    } else if msg.starts_with("Perf UI:") {
        ("Perf UI".to_owned(), Duration::from_secs(60))
    } else if msg.starts_with("Perf ") {
        (msg.split(':').next().unwrap_or(msg).to_owned(), Duration::from_secs(60))
    } else if msg.starts_with("DIAG EN VIVO:") {
        ("DIAG EN VIVO".to_owned(), Duration::from_secs(12))
    } else if msg.starts_with("Captura de audio recuperada") {
        ("Audio/WASAPI recovery".to_owned(), Duration::from_secs(1))
    } else if msg.starts_with("La captura de audio se quedó sin datos")
        || msg.starts_with("Captura de audio interrumpida")
        || msg.starts_with("Captura de audio sin señal")
    {
        ("Audio/WASAPI outage".to_owned(), Duration::from_secs(60))
    } else if msg.contains("HidD_SetFeature")
        || msg.starts_with("Se interrumpió el envío USB")
        || msg.starts_with("USB/HID:")
    {
        ("USB/HID".to_owned(), Duration::from_secs(30))
    } else {
        (msg.to_owned(), Duration::from_secs(30))
    };
    (format!("{}|{category}", path.display()), cooldown)
}

fn append_log_line(dir: &Path, msg: &str) {
    let path = dir.join("k673-tray.log");
    if fs::metadata(&path).map(|meta| meta.len() > 256_000).unwrap_or(false) {
        let previous = dir.join("k673-tray.log.1");
        let _ = fs::remove_file(&previous);
        let _ = fs::rename(&path, previous);
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{secs} {msg}");
    }
}

pub fn log(dir: &Path, msg: &str) {
    begin_log_session(dir);
    let path = dir.join("k673-tray.log");
    let (key, cooldown) = log_throttle_key(&path, msg);
    let now = Instant::now();
    let throttle = LOG_THROTTLE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut summary = None;

    if let Ok(mut entries) = throttle.lock() {
        if let Some(entry) = entries.get_mut(&key) {
            if now.duration_since(entry.last_logged) < cooldown {
                entry.suppressed += 1;
                entry.suppression_started.get_or_insert(now);
                entry.last_suppressed_message = Some(msg.to_owned());
                return;
            }
            if entry.suppressed > 0 {
                let elapsed = entry.suppression_started
                    .map(|started| now.duration_since(started).as_secs())
                    .unwrap_or(0);
                summary = Some(format!(
                    "Resumen de logs: se agruparon {} repeticiones en {}s. Último detalle: {}",
                    entry.suppressed,
                    elapsed.max(1),
                    entry.last_suppressed_message.as_deref().unwrap_or(msg)
                ));
            }
            entry.last_logged = now;
            entry.suppressed = 0;
            entry.suppression_started = None;
            entry.last_suppressed_message = None;
        } else {
            entries.insert(key, LogThrottleEntry {
                last_logged: now,
                suppressed: 0,
                suppression_started: None,
                last_suppressed_message: None,
            });
        }
        if entries.len() > 256 {
            entries.retain(|_, entry| {
                now.duration_since(entry.last_logged) < Duration::from_secs(600)
                    || entry.suppressed > 0
            });
        }
    }
    if let Some(summary) = summary {
        append_log_line(dir, &summary);
    }
    append_log_line(dir, msg);
}

fn flush_suppressed_logs(dir: &Path) {
    let prefix = format!("{}|", dir.join("k673-tray.log").display());
    let throttle = LOG_THROTTLE.get_or_init(|| Mutex::new(HashMap::new()));
    let now = Instant::now();
    let mut summaries = Vec::new();
    if let Ok(mut entries) = throttle.lock() {
        for (key, entry) in entries.iter_mut() {
            if key.starts_with(&prefix) && entry.suppressed > 0 {
                let elapsed = entry.suppression_started
                    .map(|started| now.duration_since(started).as_secs())
                    .unwrap_or(0);
                summaries.push(format!(
                    "Resumen al cerrar sesión: {} repeticiones agrupadas en {}s. Último detalle: {}",
                    entry.suppressed,
                    elapsed.max(1),
                    entry.last_suppressed_message.as_deref().unwrap_or("sin detalle")
                ));
                entry.suppressed = 0;
                entry.suppression_started = None;
                entry.last_suppressed_message = None;
                entry.last_logged = now;
            }
        }
    }
    for summary in summaries {
        append_log_line(dir, &summary);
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
    let data = serde_json::to_vec(&Base { at, config: config.to_vec() }).map_err(|e| format!("no se pudo serializar la copia previa: {e}"))?;
    atomic_write(&base_path(dir), &data).map_err(|e| format!("no se pudo guardar la copia previa: {e}"))
}
fn read_base(dir: &Path) -> Option<Vec<u8>> {
    let b: Base = serde_json::from_str(&fs::read_to_string(base_path(dir)).ok()?).ok()?;
    proto::has_marker(&b.config).then_some(b.config)
}
pub fn has_pending_base(dir: &Path) -> bool {
    read_base(dir).is_some()
}

/// No permite iniciar otra sesión si existe una copia previa pendiente.
/// También protege archivos corruptos: no se pueden interpretar como backup,
/// pero tampoco deben sobrescribirse silenciosamente.
fn ensure_no_pending_base(dir: &Path) -> Result<(), String> {
    let path = base_path(dir);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("no se pudo comprobar la copia previa {}: {error}", path.display())),
        Ok(_) if read_base(dir).is_some() => Err(
            "Hay una copia de seguridad pendiente de restauración. Usá Recuperar antes de iniciar otra sesión; el respaldo original se conserva.".into()
        ),
        Ok(_) => Err(
            "Existe una copia de seguridad previa, pero no se puede leer o validar. No se sobrescribió; conservá el archivo livebase.json para recuperación.".into()
        ),
    }
}
/// Devuelve la configuracion previa al teclado (solo si hace falta) y la verifica.
fn restore(dev: &mut dyn Hid, base: &[u8], dir: &Path) -> Result<(), String> {
    let identity = proto::query(dev, &proto::IDENTITY_Q)?;
    proto::validate_identity(&identity)?;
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
    errs: u32,
    frames: u64,
    started: Instant,
    last_diag: Instant,
    last_diag_frames: u64,
    samples: u64,
    render_ms_total: f64,
    hid_ms_total: f64,
    send_errors_total: u64,
    key_events_received: u64,
    device_info: String,
    last_usb_error: Option<String>,
}
struct Worker {
    rx: Receiver<Cmd>,
    key_rx: Receiver<u8>,
    key_input_enabled: Arc<AtomicBool>,
    key_map: [Option<usize>; 256],
    pending_key_events: Vec<(Instant, usize)>,
    key_shadow: Vec<f32>,
    last_ui_wake: Instant,
    perf_since: Instant,
    perf_frames: u64,
    perf_audio_ns: u128,
    perf_engine_ns: u128,
    perf_hid_ns: u128,
    perf_total_ns: u128,
    perf_max_total_ns: u128,
    opener: Opener,
    dir: PathBuf,
    shared: Arc<Mutex<Shared>>,
    wake: Wake,
    s: Settings,
    engine: Engine,
    live: Option<Live>,
    audio: Option<Audio>,
    audio_retry: Instant,
    preview_until: Instant,
    t0: Instant,
    last: Instant,
    next: Instant,
    stat_t: Instant,
    stat_n: u64,
    frames: u64,
}

impl Worker {
    fn say(&self, t: impl Into<String>) {
        let t = t.into();
        log(&self.dir, &t);
        self.status(t);
    }
    fn status(&self, t: String) {
        self.shared.lock().unwrap().status = t;
        (self.wake)();
    }
    fn name(&self) -> String {
        self.engine.list().iter().find(|p| p.id == self.s.preset).map(|p| p.name.clone()).unwrap_or_default()
    }
    fn needs_audio(&self) -> bool {
        self.engine.list().iter().any(|p| p.id == self.s.preset && p.audio)
    }
    fn needs_key_events(&self) -> bool {
        matches!(self.s.preset.as_str(), "onda-tecla" | "destello-tecla" | "rastro-teclas" | "halo-tecla" | "eco-tecla")
            || (self.needs_audio() && self.s.shadow_keys)
    }
    fn restore_device(&mut self, dev: Box<dyn Hid>, base: &[u8]) -> Result<(), String> {
        restore_with_retries(dev, &mut self.opener, base, &self.dir)
    }
    fn handle(&mut self, c: Cmd) -> bool {
        match c {
            Cmd::Settings(n) => {
                let changed = n != self.s;
                let preset_changed = n.preset != self.s.preset;
                self.s = n;
                if preset_changed {
                    self.pending_key_events.clear();
                    self.key_shadow.fill(0.0);
                    self.apply_preset();
                }
                if changed {
                    if let Err(e) = save_settings(&self.dir, &self.s) {
                        log(&self.dir, &format!("no se pudieron guardar los ajustes: {e}"));
                    }
                }
            }
            Cmd::Start => self.start(),
            Cmd::Stop => self.stop_with_reason("solicitud desde la interfaz"),
            Cmd::Ping => self.preview_until = Instant::now() + Duration::from_millis(700),
            Cmd::Recover => self.recover(),
            Cmd::ProbeKeymap => self.probe_keymap(),
            Cmd::Quit => {
                self.stop_with_reason("cierre de la aplicación");
                if let Err(e) = save_settings(&self.dir, &self.s) {
                    log(&self.dir, &format!("no se pudieron guardar los ajustes al salir: {e}"));
                }
                return true;
            }
        }
        false
    }
    /// Prepara el preset elegido: audio solo si lo usa, y reinicia su estado.
    fn apply_preset(&mut self) {
        if !self.needs_audio() {
            self.audio = None;
        } else if self.audio.is_none() {
            self.start_audio();
        }
        let rate = self.audio.as_ref().map(|a| a.rate).unwrap_or(48000);
        if let Err(e) = self.engine.set_preset(&self.s.preset, rate) {
            self.say(format!("Preset: {e}"));
        }
        self.t0 = Instant::now();
    }
    fn start_audio(&mut self) {
        match Audio::start() {
            Ok(a) => self.audio = Some(a),
            Err(e) => {
                self.audio_retry = Instant::now() + Duration::from_secs(3);
                self.say(format!("Sin audio: {e}"));
            }
        }
    }
    fn start(&mut self) {
        if self.live.is_some() {
            return;
        }
        match self.try_start() {
            Ok(l) => {
                let interface = l.device_info.clone();
                self.live = Some(l);
                self.shared.lock().unwrap().running = true;
                self.say(format!(
                    "En vivo: {} | preset={} | objetivo={} FPS | captura_audio={} | entrada_teclas=Raw Input | interfaz=[{}]",
                    self.name(),
                    self.s.preset,
                    self.s.fps.clamp(1, 120),
                    if self.needs_audio() { "sí" } else { "no" },
                    interface
                ));
            }
            Err(e) => self.say(format!("No se pudo iniciar: {e}")),
        }
    }
    fn try_start(&mut self) -> Result<Live, String> {
        ensure_no_pending_base(&self.dir)?;
        let mut dev = (self.opener)()?;
        let device_info = dev.diagnostic_info();
        let identity = proto::query(&mut *dev, &proto::IDENTITY_Q)?;
        proto::validate_identity(&identity)?;
        let base = proto::query(&mut *dev, &proto::CONFIG_Q)?;
        save_base(&self.dir, &base)?;
        let entered = proto::live_config(&base).and_then(|c| proto::write_config_verified(&mut *dev, &c));
        if let Err(error) = entered {
            return match self.restore_device(dev, &base) {
                Ok(()) => Err(error),
                Err(restore_error) => Err(format!("{error}. Además, {restore_error}")),
            };
        }
        sleep(Duration::from_millis(400));  // el teclado repinta al cambiar de modo
        if let Err(error) = proto::send_stream(&mut *dev, &[0u8; 378]) {
            return match self.restore_device(dev, &base) {
                Ok(()) => Err(error),
                Err(restore_error) => Err(format!("{error}. Además, {restore_error}")),
            };
        }
        self.next = Instant::now();
        self.stat_t = Instant::now();
        self.stat_n = 0;
        let now = Instant::now();
        Ok(Live {
            dev,
            base,
            errs: 0,
            frames: 0,
            started: now,
            last_diag: now,
            last_diag_frames: 0,
            samples: 0,
            render_ms_total: 0.0,
            hid_ms_total: 0.0,
            send_errors_total: 0,
            key_events_received: 0,
            device_info,
            last_usb_error: None,
        })
    }
    /// Un cuadro: se calcula, se muestra en la vista previa y, si hay modo en vivo, se manda al teclado.
    fn tick(&mut self) {
        let frame_started = Instant::now();
        if self.needs_audio() && self.audio.is_none() && Instant::now() >= self.audio_retry {
            self.start_audio();
        }
        let recover_audio = self.audio.as_mut().map(|a| a.should_restart()).unwrap_or(false);
        if recover_audio {
            self.say("La captura de audio se quedó sin datos, reiniciando el stream...");
            self.audio = None;
            self.start_audio();
        }

        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.25);
        self.last = now;
        let wants_key_events = self.needs_key_events();
        let was_enabled = self.key_input_enabled.swap(wants_key_events, Ordering::AcqRel);
        if !wants_key_events || !was_enabled {
            while self.key_rx.try_recv().is_ok() {}
            self.pending_key_events.clear();
        }

        let delay = Duration::from_millis(self.s.key_delay_ms.min(150) as u64);
        let mut pressed_keys = Vec::new();
        while let Ok(usage) = self.key_rx.try_recv() {
            if let Some(index) = self.key_map[usage as usize] {
                if let Some(live) = self.live.as_mut() {
                    live.key_events_received = live.key_events_received.saturating_add(1);
                }
                if delay.is_zero() {
                    pressed_keys.push(index);
                } else {
                    self.pending_key_events.push((now + delay, index));
                }
            }
        }
        let mut pending_index = 0;
        while pending_index < self.pending_key_events.len() {
            if self.pending_key_events[pending_index].0 <= now {
                pressed_keys.push(self.pending_key_events.swap_remove(pending_index).1);
            } else {
                pending_index += 1;
            }
        }
        pressed_keys.sort_unstable();
        pressed_keys.dedup();

        let audio_started = Instant::now();
        let bytes = match self.audio.as_mut() {
            Some(a) => a.bytes(),
            None => vec![0u8; 2048],
        };
        let audio_ns = audio_started.elapsed().as_nanos();

        let opts = self.s.opts();
        let t = now.duration_since(self.t0).as_secs_f32();
        let engine_started = Instant::now();
        let mut data = match self.engine.frame_with_keys(t, dt, bytes, &opts, &pressed_keys) {
            Ok(d) => d,
            Err(e) => return self.say(format!("Error del preset: {e}")),
        };
        let engine_ns = engine_started.elapsed().as_nanos();

        if self.needs_audio() && self.s.shadow_keys {
            let duration = self.s.shadow_duration_ms.clamp(80, 1500) as f32 / 1000.0;
            let decay = 4.605_170_2 / duration;
            let strength = shadow_strength_factor(self.s.shadow_strength);
            let release = (-dt.max(0.0) * decay).exp();
            for shadow in &mut self.key_shadow {
                *shadow *= release;
            }
            // La pulsación inicia en intensidad completa, sin consumir un frame de transición.
            for &index in &pressed_keys {
                if let Some(key) = self.engine.keys().get(index) {
                    if data[key.off..key.off + 3].iter().any(|value| *value > 20) {
                        self.key_shadow[index] = 1.0;
                    }
                }
            }
            for (index, key) in self.engine.keys().iter().enumerate() {
                let factor = 1.0 - self.key_shadow[index].clamp(0.0, 1.0) * strength;
                for channel in &mut data[key.off..key.off + 3] {
                    *channel = (*channel as f32 * factor).round() as u8;
                }
            }
        } else {
            self.key_shadow.fill(0.0);
        }

        if !self.s.ignored_keys.is_empty() {
            apply_key_exclusions(&mut data, self.engine.keys(), &self.s.ignored_keys);
        }
        {
            let mut sh = self.shared.lock().unwrap();
            sh.colors = self.engine.keys().iter().map(|k| [data[k.off], data[k.off + 1], data[k.off + 2]]).collect();
        }

        // La salida física conserva sus FPS. La vista previa solo necesita su propia frecuencia.
        let ui_interval = Duration::from_secs_f64(1.0 / self.s.preview_fps.clamp(8, 30) as f64);
        if now.duration_since(self.last_ui_wake) >= ui_interval {
            (self.wake)();
            self.last_ui_wake = now;
        }

        let mut fail = None;
        if let Some(live) = self.live.as_mut() {
            live.samples = live.samples.saturating_add(1);
            live.render_ms_total += engine_ns as f64 / 1_000_000.0;
        }
        let hid_started = Instant::now();
        if let Some(l) = self.live.as_mut() {
            match proto::send_stream(&mut *l.dev, &data) {
                Ok(()) => {
                    l.frames += 1;
                    l.errs = 0;
                    self.frames += 1;
                }
                Err(e) => {
                    l.errs += 1;
                    l.send_errors_total = l.send_errors_total.saturating_add(1);
                    l.last_usb_error = Some(e.clone());
                    if l.errs == 1 {
                        log(&self.dir, &format!("USB/HID: primera escritura fallida; se esperan 3 errores consecutivos antes de detener. detalle={e}"));
                    }
                    if l.errs >= 3 {
                        fail = Some(e);
                    }
                }
            }
        }
        let hid_ns = hid_started.elapsed().as_nanos();
        if let Some(live) = self.live.as_mut() {
            live.hid_ms_total += hid_ns as f64 / 1_000_000.0;
        }
        if let Some(error) = fail {
            self.stop_with_reason(&format!("fallo de envío USB tras 3 errores consecutivos: {error}"));
            return;
        }

        let fps = if self.live.is_some() { self.s.fps.clamp(1, 120) } else { self.s.preview_fps.clamp(8, 30) };
        let interval = Duration::from_secs_f64(1.0 / fps as f64);
        if !pressed_keys.is_empty() && delay.is_zero() {
            self.next = now;
        }
        self.next += interval;
        if self.next < now {
            self.next = now + interval;
        }

        let total_ns = frame_started.elapsed().as_nanos();
        self.perf_frames += 1;
        self.perf_audio_ns += audio_ns;
        self.perf_engine_ns += engine_ns;
        self.perf_hid_ns += hid_ns;
        self.perf_total_ns += total_ns;
        self.perf_max_total_ns = self.perf_max_total_ns.max(total_ns);
        if now.duration_since(self.perf_since) >= Duration::from_secs(5) && self.perf_frames > 0 {
            let count = self.perf_frames as f64;
            log(&self.dir, &format!(
                "Perf {}: audio {:.2} ms, motor {:.2} ms, HID {:.2} ms, cuadro {:.2} ms promedio, {:.2} ms máximo",
                self.name(),
                self.perf_audio_ns as f64 / count / 1_000_000.0,
                self.perf_engine_ns as f64 / count / 1_000_000.0,
                self.perf_hid_ns as f64 / count / 1_000_000.0,
                self.perf_total_ns as f64 / count / 1_000_000.0,
                self.perf_max_total_ns as f64 / 1_000_000.0
            ));
            self.perf_since = now;
            self.perf_frames = 0;
            self.perf_audio_ns = 0;
            self.perf_engine_ns = 0;
            self.perf_hid_ns = 0;
            self.perf_total_ns = 0;
            self.perf_max_total_ns = 0;
        }

        if self.live.is_some() && now.duration_since(self.stat_t) >= Duration::from_secs(3) {
            let r = (self.frames - self.stat_n) as f64 / now.duration_since(self.stat_t).as_secs_f64();
            self.stat_t = now;
            self.stat_n = self.frames;
            self.status(format!("En vivo: {} ({r:.0} cuadros por segundo)", self.name()));
        }

        self.log_live_diagnostics();
        park_timeout(self.next.saturating_duration_since(Instant::now()));
    }
    fn stop_with_reason(&mut self, reason: &str) {
        let Some(live) = self.live.take() else { return };
        sleep(Duration::from_millis(100));
        let elapsed = live.started.elapsed().as_secs_f64();
        let fps = if elapsed > 0.0 { live.frames as f64 / elapsed } else { 0.0 };
        let render = if live.samples > 0 { live.render_ms_total / live.samples as f64 } else { 0.0 };
        let hid = if live.samples > 0 { live.hid_ms_total / live.samples as f64 } else { 0.0 };
        let audio = self.audio.as_ref()
            .map(|stream| stream.diagnostic_summary())
            .unwrap_or_else(|| if self.needs_audio() { "sin_stream".into() } else { "no requerido".into() });
        let restoration = match self.restore_device(live.dev, &live.base) {
            Ok(()) => "verificada".to_owned(),
            Err(error) => format!("fallida: {error}"),
        };
        self.shared.lock().unwrap().running = false;
        self.say(format!(
            "Sesión finalizada: causa={reason}; preset={} duración={:.1}s cuadros_ok={} fps_prom={:.1} render_prom={:.2}ms HID_prom={:.2}ms errores_USB={} pulsaciones_recibidas={} interfaz=[{}] último_error_USB={} audio=[{}] restauración={restoration}",
            self.s.preset,
            elapsed,
            live.frames,
            fps,
            render,
            hid,
            live.send_errors_total,
            live.key_events_received,
            live.device_info,
            live.last_usb_error.as_deref().unwrap_or("ninguno"),
            audio
        ));
        flush_suppressed_logs(&self.dir);
    }

    fn stop(&mut self) {
        self.stop_with_reason("detención solicitada");
    }

    fn log_live_diagnostics(&mut self) {
        let now = Instant::now();
        let audio = self.audio.as_ref()
            .map(|stream| stream.diagnostic_summary())
            .unwrap_or_else(|| if self.needs_audio() { "sin_stream".into() } else { "no requerido".into() });
        let summary = {
            let Some(live) = self.live.as_mut() else { return };
            if now.duration_since(live.last_diag) < Duration::from_secs(15) {
                return;
            }
            let span = now.duration_since(live.last_diag).as_secs_f64().max(0.001);
            let fps = live.frames.saturating_sub(live.last_diag_frames) as f64 / span;
            let samples = live.samples.max(1) as f64;
            let render = live.render_ms_total / samples;
            let hid = live.hid_ms_total / samples;
            live.last_diag = now;
            live.last_diag_frames = live.frames;
            live.samples = 0;
            live.render_ms_total = 0.0;
            live.hid_ms_total = 0.0;
            format!(
                "DIAG EN VIVO: preset={} tiempo={:.1}s cuadros_ok={} fps_real={:.1} render={:.2}ms HID={:.2}ms errores_USB={} pulsaciones_recibidas={} interfaz=[{}] último_error={} audio=[{}]",
                self.s.preset,
                now.duration_since(live.started).as_secs_f64(),
                live.frames,
                fps,
                render,
                hid,
                live.send_errors_total,
                live.key_events_received,
                live.device_info,
                live.last_usb_error.as_deref().unwrap_or("ninguno"),
                audio
            )
        };
        log(&self.dir, &summary);
    }


    /// Guarda un volcado hexadecimal puntual para investigar respuestas de firmware no reconocidas.
    /// Solo se ejecuta al pedir la comprobación y nunca escribe en el teclado.
    fn log_keymap_reply(&self, layer: &str, reply: &proto::KeymapReply) {
        use std::fmt::Write as FmtWrite;
        let mut raw_hex = String::with_capacity(reply.raw.len() * 2);
        for byte in &reply.raw {
            let _ = write!(&mut raw_hex, "{byte:02X}");
        }
        let tail = reply.data.get(reply.data.len().saturating_sub(8)..)
            .map(|bytes| bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" "))
            .unwrap_or_else(|| "incompleto".into());
        let decoded = crate::keymap::decode_matrix(&reply.data)
            .map(|entries| crate::keymap::summarize(&entries))
            .unwrap_or_else(|error| format!("decodificación estructural: {error}"));
        log(
            &self.dir,
            &format!(
                "KEYMAP PROBE: capa={layer} raw_len={} payload_len={} {decoded} cola=[{}] respuesta_hex={}",
                reply.raw.len(),
                reply.data.len(),
                tail,
                raw_hex
            ),
        );
    }

    /// Diagnóstico de solo lectura. No modifica el keymap ni el bloque de configuración.
    fn probe_keymap(&mut self) {
        if self.live.is_some() {
            return self.say("Detené el modo en vivo antes de comprobar el remapeo");
        }
        // No dejar visibles matrices de una consulta anterior si la nueva
        // lectura no consigue confirmar identidad o falla antes de responder.
        self.shared.lock().unwrap().keymap_layers = vec![None; proto::KEYMAP_LAYER_COUNT as usize];
        let result = (self.opener)().and_then(|mut dev| {
            // El análisis estático de OemDrv identifica CDevG5KB para Fw=24:
            // cuatro capas y hasta 144 entradas de 4 bytes (576 bytes).
            // Se intenta el tamaño máximo fragmentado y se conserva fallback
            // de 504 bytes si el firmware solo devuelve el bloque observado.
            // Todas las consultas son de solo lectura; no se escribe keymap.
            let identity = proto::query(&mut *dev, &proto::IDENTITY_Q)?;
            proto::validate_identity(&identity)?;
            let layers = (0..proto::KEYMAP_LAYER_COUNT)
                .map(|layer| (layer, proto::query_keymap_reply(&mut *dev, layer)))
                .collect::<Vec<_>>();
            Ok((identity, layers))
        });

        match result {
            Ok((identity, layers)) => {
                let identity_hex = identity.iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                log(&self.dir, &format!("DEVICE ID PROBE: bytes=[{identity_hex}]"));
                let mut successful = 0;
                let mut failed = 0;
                let mut captured: Vec<Option<Vec<u8>>> = vec![None; proto::KEYMAP_LAYER_COUNT as usize];
                for (layer, reply) in layers {
                    let name = match layer {
                        0 => "base",
                        1 => "fn",
                        2 => "fn2",
                        3 => "tap",
                        _ => "unknown",
                    };
                    match reply {
                        Ok(reply) => {
                            self.log_keymap_reply(name, &reply);
                            if let Some(slot) = captured.get_mut(layer as usize) {
                                *slot = Some(reply.data.clone());
                            }
                            successful += 1;
                        }
                        Err(error) => {
                            log(&self.dir, &format!("KEYMAP PROBE: capa={name} error={error}"));
                            failed += 1;
                        }
                    }
                }
                self.shared.lock().unwrap().keymap_layers = captured;
                self.say(format!(
                    "Dispositivo consultado. ID de firmware [{identity_hex}]. Respuestas de keymap: {successful}/{} capas, {failed} fallidas. Se solicitaron hasta 576 bytes por capa, con fallback de 504 cuando el firmware no entrega la matriz completa. Volcados opacos, sin interpretar ni modificar nada.",
                    proto::KEYMAP_LAYER_COUNT
                ));
            }
            Err(error) => self.say(format!(
                "No se pudo completar el diagnóstico de solo lectura: {error}. No se modificó nada."
            )),
        }
    }

    /// Solo a pedido del usuario: nunca escribe al conectar. Solo si la configuracion actual todavia tiene los cambios del modo en vivo.
    fn recover(&mut self) {
        if self.live.is_some() {
            return self.say("Primero detene el modo en vivo");
        }
        let Some(base) = read_base(&self.dir) else {
            return if base_path(&self.dir).exists() {
                self.say("Existe livebase.json, pero no se puede leer o validar. No se sobrescribió; conservá el archivo para recuperación manual.")
            } else {
                self.say("No hay configuración anterior guardada")
            };
        };
        let r = recover_backup_with_retries(&mut self.opener, &base, &self.dir);
        self.say(r.unwrap_or_else(|e| format!("No se pudo restaurar: {e}")));
    }
}

pub fn run(rx: Receiver<Cmd>, opener: Opener, dir: PathBuf, shared: Arc<Mutex<Shared>>, wake: Wake) {
    let engine = match Engine::new() {
        Ok(e) => e,
        Err(e) => {
            log(&dir, &format!("no arranco el motor de presets: {e}"));
            let mut sh = shared.lock().unwrap();
            sh.status = format!("Error del motor de presets: {e}");
            sh.done = true;
            drop(sh);
            wake();
            return;
        }
    };
    let mut s = load_settings(&dir);
    if !s.glass_enabled { s.glass_mode = "none".into(); }
    if s.glass_mode == "none" { s.glass_enabled = false; }
    s.preview_fps = s.preview_fps.clamp(8, 30);
    s.custom_colors.truncate(12);
    normalize_preset(&mut s, &engine);
    let now = Instant::now();
    let mut key_map = [None; 256];
    for usage in 0..=255u16 {
        if let Some(label) = crate::hidio::keyboard_label(usage as u8) {
            if let Some(index) = engine.keys().iter().position(|key| key.label == label) {
                key_map[usage as usize] = Some(index);
            }
        }
    }
    let (key_rx, key_input_enabled) = crate::hidio::key_events();
    let key_count = engine.keys().len();
    let mut w = Worker {
        rx, key_rx, key_input_enabled, key_map, pending_key_events: Vec::with_capacity(32),
        key_shadow: vec![0.0; key_count], last_ui_wake: now,
        perf_since: now, perf_frames: 0, perf_audio_ns: 0, perf_engine_ns: 0,
        perf_hid_ns: 0, perf_total_ns: 0, perf_max_total_ns: 0,
        opener, dir, shared, wake, s, engine, live: None, audio: None,
        audio_retry: now, preview_until: now, t0: now, last: now, next: now,
        stat_t: now, stat_n: 0, frames: 0
    };
    w.apply_preset();
    w.status("Listo".into());
    'main: loop {
        let active = w.live.is_some() || Instant::now() < w.preview_until;
        if !active {
            w.audio = None;  // sin vista previa ni modo en vivo no hace falta capturar audio
            w.key_input_enabled.store(false, Ordering::Release);
            while w.key_rx.try_recv().is_ok() {}
            w.pending_key_events.clear();
            match w.rx.recv() {
                Ok(c) => {
                    // La vista previa estaba inactiva: no reproducir pulsaciones anteriores.
                    while w.key_rx.try_recv().is_ok() {}
                    if w.handle(c) {
                        break;
                    }
                }
                Err(_) => break,
            }
            continue;
        }
        while let Ok(c) = w.rx.try_recv() {
            if w.handle(c) {
                break 'main;
            }
        }
        w.tick();
    }
    w.key_input_enabled.store(false, Ordering::Release);
    w.stop_with_reason("fin del hilo de trabajo");
    let mut sh = w.shared.lock().unwrap();
    sh.done = true;
    drop(sh);
    (w.wake)();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::fake::FakeKb;
    use std::sync::mpsc;

    type Run = (mpsc::Sender<Cmd>, std::thread::JoinHandle<()>, Arc<Mutex<Shared>>);
    fn spawn(kb: &FakeKb, dir: &Path) -> Run {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let kb = kb.clone();
        let opener: Opener = Box::new(move || Ok(Box::new(kb.clone()) as Box<dyn Hid>));
        let (d, sh) = (dir.to_path_buf(), shared.clone());
        let h = std::thread::spawn(move || run(rx, opener, d, sh, Box::new(|| {})));
        (tx, h, shared)
    }
    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("k673-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct WrongIdentityHid {
        last: Vec<u8>,
        sent_commands: Arc<Mutex<Vec<u8>>>,
    }
    impl Hid for WrongIdentityHid {
        fn send(&mut self, frame: &[u8]) -> Result<(), String> {
            self.sent_commands.lock().unwrap().push(frame[1]);
            self.last = frame.to_vec();
            Ok(())
        }
        fn recv(&mut self) -> Result<Vec<u8>, String> {
            let mut response = self.last[..8].to_vec();
            response.extend_from_slice(&[3, 0, 0, 0, 0, 0xbb]);
            Ok(response)
        }
    }

    struct DisconnectedHid;
    impl Hid for DisconnectedHid {
        fn send(&mut self, _frame: &[u8]) -> Result<(), String> {
            Err("HidD_SetFeature: dispositivo no conectado".into())
        }
        fn recv(&mut self) -> Result<Vec<u8>, String> {
            Err("dispositivo no conectado".into())
        }
    }

    #[test]
    fn live_start_refuses_a_device_with_a_different_firmware_identity() {
        let dir = tmp("wrong-firmware-identity");
        let commands = Arc::new(Mutex::new(Vec::new()));
        let sent = commands.clone();
        let opener: Opener = Box::new(move || Ok(Box::new(WrongIdentityHid {
            last: Vec::new(),
            sent_commands: sent.clone(),
        }) as Box<dyn Hid>));
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (d, sh) = (dir.clone(), shared.clone());
        let h = std::thread::spawn(move || run(rx, opener, d, sh, Box::new(|| {})));

        tx.send(Cmd::Start).unwrap();
        sleep(Duration::from_millis(250));
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();

        assert_eq!(*commands.lock().unwrap(), vec![proto::IDENTITY_Q.cmd],
            "un firmware no compatible debe rechazarse antes de consultar o escribir la configuración");
        assert!(!base_path(&dir).exists(), "no debe crearse un backup para un dispositivo rechazado");
    }

    #[test]
    fn restore_refuses_wrong_firmware_and_keeps_the_original_backup() {
        let dir = tmp("restore-wrong-firmware");
        let mut kb = FakeKb::new();
        let base = proto::query(&mut kb, &proto::CONFIG_Q).unwrap();
        save_base(&dir, &base).unwrap();
        let commands = Arc::new(Mutex::new(Vec::new()));
        let mut dev = WrongIdentityHid { last: Vec::new(), sent_commands: commands.clone() };

        let error = restore(&mut dev, &base, &dir).unwrap_err();

        assert!(error.contains("identidad de firmware no compatible"));
        assert_eq!(*commands.lock().unwrap(), vec![proto::IDENTITY_Q.cmd]);
        assert!(has_pending_base(&dir), "la copia original debe conservarse si el dispositivo no coincide");
    }

    #[test]
    fn restore_reopens_the_keyboard_when_the_original_handle_is_disconnected() {
        let dir = tmp("restore-reconnect");
        let mut kb = FakeKb::new();
        let base = proto::query(&mut kb, &proto::CONFIG_Q).unwrap();
        save_base(&dir, &base).unwrap();
        let live = proto::live_config(&base).unwrap();
        proto::write_config_verified(&mut kb, &live).unwrap();
        let reopened = kb.clone();
        let mut opener: Opener = Box::new(move || Ok(Box::new(reopened.clone()) as Box<dyn Hid>));

        restore_with_retries(Box::new(DisconnectedHid), &mut opener, &base, &dir).unwrap();

        assert_eq!(kb.0.lock().unwrap().config, base);
        assert!(!has_pending_base(&dir));
    }

    #[test]
    fn manual_recovery_reopens_after_the_first_connection_fails() {
        let dir = tmp("manual-recovery-reconnect");
        let mut kb = FakeKb::new();
        let base = proto::query(&mut kb, &proto::CONFIG_Q).unwrap();
        save_base(&dir, &base).unwrap();
        let live = proto::live_config(&base).unwrap();
        proto::write_config_verified(&mut kb, &live).unwrap();

        let mut attempts = 0;
        let reopened = kb.clone();
        let mut opener: Opener = Box::new(move || {
            attempts += 1;
            if attempts == 1 {
                Err("HidD_SetFeature: dispositivo no conectado".into())
            } else {
                Ok(Box::new(reopened.clone()) as Box<dyn Hid>)
            }
        });

        let status = recover_backup_with_retries(&mut opener, &base, &dir).unwrap();
        assert!(status.contains("restaurada y verificada"));
        assert_eq!(kb.0.lock().unwrap().config, base);
        assert!(!has_pending_base(&dir));
    }

    #[test]
    fn restore_keeps_the_backup_when_the_keyboard_cannot_be_reopened() {
        let dir = tmp("restore-still-disconnected");
        let mut kb = FakeKb::new();
        let base = proto::query(&mut kb, &proto::CONFIG_Q).unwrap();
        save_base(&dir, &base).unwrap();
        let mut opener: Opener = Box::new(|| Err("K673 no encontrado".into()));

        let error = restore_with_retries(Box::new(DisconnectedHid), &mut opener, &base, &dir)
            .unwrap_err();

        assert!(error.contains("copia anterior sigue guardada"));
        assert!(has_pending_base(&dir));
    }

    #[test]
    fn pending_backup_blocks_a_new_live_session_without_overwriting_it() {
        let dir = tmp("pending-backup-guard");
        let kb = FakeKb::new();
        let original = kb.0.lock().unwrap().config.clone();
        save_base(&dir, &original).unwrap();
        let before = fs::read(base_path(&dir)).unwrap();

        let error = ensure_no_pending_base(&dir).unwrap_err();

        assert!(error.contains("copia de seguridad pendiente"));
        assert_eq!(fs::read(base_path(&dir)).unwrap(), before);
        assert_eq!(read_base(&dir), Some(original));
    }

    #[test]
    fn corrupt_pending_backup_is_never_overwritten() {
        let dir = tmp("corrupt-backup-guard");
        let path = base_path(&dir);
        fs::write(&path, b"{not valid json").unwrap();
        let before = fs::read(&path).unwrap();

        let error = ensure_no_pending_base(&dir).unwrap_err();

        assert!(error.contains("no se puede leer o validar"));
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn live_start_guard_allows_a_clean_backup_state() {
        let dir = tmp("clean-backup-guard");
        assert!(ensure_no_pending_base(&dir).is_ok());
    }

    #[test]
    fn keyboard_backup_is_saved_atomically_and_readable() {
        let dir = tmp("base-atomic");
        let kb = FakeKb::new();
        let config = kb.0.lock().unwrap().config.clone();
        save_base(&dir, &config).unwrap();
        assert_eq!(read_base(&dir), Some(config));
        let entries: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert_eq!(entries.len(), 1, "no deben quedar archivos temporales");
    }

    #[test]
    fn removed_preset_ids_migrate_to_a_retained_default() {
        let engine = Engine::new().unwrap();
        let mut settings = Settings { preset: "arcoiris".into(), ..Settings::default() };
        normalize_preset(&mut settings, &engine);
        assert_eq!(settings.preset, "bruma");
        assert!(engine.list().iter().any(|preset| preset.id == settings.preset));
    }

    #[test]
    fn shadow_strength_uses_double_effective_scale() {
        assert!((shadow_strength_factor(50)-1.0).abs() < f32::EPSILON);
        assert!((shadow_strength_factor(100)-2.0).abs() < f32::EPSILON);
        assert!((shadow_strength_factor(72)-1.44).abs() < 0.0001);
    }

    #[test]
    fn settings_roundtrip_preserves_effect_speed_and_ui_preferences() {
        let dir = tmp("settings-speed");
        let mut settings = Settings { speed: 175, bass_sens: 210, treble_sens: 185, link_bass_sens: true, link_treble_sens: false, shadow_keys: true, key_delay_ms: 65, shadow_strength: 88, shadow_duration_ms: 740, minimize_to_tray: false, ui_scale: 125, sidebar_width: 285, sidebar_open: false, ignored_keys: vec!["Esc".into(), "F1".into()], glass_opacity: 71, glass_mode: "blur".into(), preview_fps: 18, reduce_animations: true, color_picker_shape: "triangle".into(), custom_colors: vec![[12,34,56],[78,90,123]], ..Settings::default() };
        settings.set_per_preset(true);
        settings.preset_options.insert("radial".into(), PresetOptions { speed: 65, key_delay_ms: 30, shadow_strength: 45, shadow_duration_ms: 600, ..PresetOptions::default() });
        save_settings(&dir, &settings).unwrap();
        assert_eq!(load_settings(&dir), settings);
    }

    #[test]
    fn each_preset_keeps_its_own_effect_settings() {
        let mut settings = Settings::default();
        settings.set_per_preset(true);
        settings.speed = 175;
        settings.bright = 65;
        settings.key_delay_ms = 45;
        settings.shadow_strength = 90;
        settings.shadow_duration_ms = 900;

        settings.select_preset("radial");
        assert_eq!(settings.speed, 175, "un preset nuevo hereda los valores actuales");
        settings.speed = 55;
        settings.bass_sens = 230;
        settings.key_delay_ms = 110;
        settings.shadow_strength = 35;
        settings.shadow_duration_ms = 420;

        settings.select_preset("bruma");
        assert_eq!(settings.speed, 175);
        assert_eq!(settings.bright, 65);
        assert_eq!(settings.bass_sens, 140);
        assert_eq!(settings.key_delay_ms, 45);
        assert_eq!(settings.shadow_strength, 90);
        assert_eq!(settings.shadow_duration_ms, 900);

        settings.select_preset("radial");
        assert_eq!(settings.speed, 55);
        assert_eq!(settings.bass_sens, 230);
        assert_eq!(settings.key_delay_ms, 110);
        assert_eq!(settings.shadow_strength, 35);
        assert_eq!(settings.shadow_duration_ms, 420);
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = tmp("atomic-replace");
        let path = dir.join("settings.json");
        atomic_write(&path, b"old").unwrap();
        atomic_write(&path, b"new").unwrap();
        assert_eq!(fs::read(path).unwrap(), b"new");
    }

    #[test]
    fn linked_band_sensitivities_follow_the_general_control() {
        let mut settings = Settings::default();
        settings.sens = 175;
        settings.bass_sens = 70;
        settings.treble_sens = 230;
        settings.link_bass_sens = true;
        settings.link_treble_sens = false;
        let opts = settings.opts();
        assert_eq!(opts.bass_sens, 1.75);
        assert_eq!(opts.treble_sens, 2.30);
        settings.link_treble_sens = true;
        assert_eq!(settings.opts().treble_sens, 1.75);
    }

    #[test]
    fn settings_without_speed_use_the_default_value() {
        let dir = tmp("legacy-settings");
        fs::write(
            dir.join("settings.json"),
            r#"{"preset":"arcoiris","fps":30,"bright":80,"sens":100,"floor":6,"use_color":false,"color":[255,255,255]}"#,
        )
        .unwrap();
        let loaded = load_settings(&dir);
        assert_eq!(loaded.speed, 100);
        assert_eq!(loaded.bass_sens, 140);
        assert_eq!(loaded.ui_scale, 100);
        assert!(loaded.sidebar_open);
        assert_eq!(loaded.sidebar_width, 230);
        assert_eq!(loaded.glass_opacity, 72);
        assert_eq!(loaded.preview_height, 210);
        assert_eq!(loaded.key_delay_ms, 0);
        assert_eq!(loaded.shadow_strength, 72);
        assert_eq!(loaded.shadow_duration_ms, 320);
        assert!(!loaded.per_preset);
        assert!(loaded.preset_options.is_empty());
        assert!(loaded.ignored_keys.is_empty());
        assert!(loaded.minimize_to_tray);
    }

    #[test]
    fn ignored_keys_are_blacked_out_without_affecting_other_keys() {
        let engine = Engine::new().unwrap();
        let mut frame = vec![180u8; 378];
        apply_key_exclusions(&mut frame, engine.keys(), &["Esc".into(), "F1".into()]);
        assert_eq!(&frame[0..3], &[0, 0, 0]);
        assert_eq!(&frame[36..39], &[0, 0, 0]);
        assert_eq!(&frame[54..57], &[180, 180, 180]);
    }

    #[test]
    fn preview_does_not_touch_the_keyboard() {
        let dir = tmp("prev");
        let kb = FakeKb::new();
        let before = kb.0.lock().unwrap().config.clone();
        let (tx, h, sh) = spawn(&kb, &dir);
        tx.send(Cmd::Ping).unwrap();
        sleep(Duration::from_millis(400));
        {
            let s = sh.lock().unwrap();
            assert_eq!(s.colors.len(), 81, "la vista previa calcula colores");
            assert!(!s.running);
        }
        let s = kb.0.lock().unwrap();
        assert_eq!((s.frames, s.config_writes), (0, 0));
        assert_eq!(s.config, before);
        drop(s);
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();
    }

    #[test]
    fn start_streams_and_stop_restores_config() {
        let dir = tmp("live");
        let kb = FakeKb::new();
        let original = kb.0.lock().unwrap().config.clone();
        let (tx, h, sh) = spawn(&kb, &dir);
        tx.send(Cmd::Start).unwrap();
        sleep(Duration::from_millis(1300));
        {
            let s = kb.0.lock().unwrap();
            assert!(proto::is_live_patched(&s.config), "debe estar en modo en vivo");
            assert!(s.frames > 5, "cuadros: {}", s.frames);
            assert_eq!(s.last_frame.len(), 378);
            assert!(base_path(&dir).exists());
            assert!(sh.lock().unwrap().running);
        }
        tx.send(Cmd::Stop).unwrap();
        sleep(Duration::from_millis(700));
        {
            let s = kb.0.lock().unwrap();
            assert_eq!(s.config, original, "debe restaurar la configuracion");
            assert!(!base_path(&dir).exists());
            assert_eq!(s.config_writes, 2);
            assert!(!sh.lock().unwrap().running);
        }
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();
    }

    #[test]
    fn single_color_and_black_level_reach_the_keyboard() {
        let dir = tmp("color");
        let kb = FakeKb::new();
        let (tx, h, _) = spawn(&kb, &dir);
        let s = Settings { preset: "fuego".into(), use_color: true, color: [255, 255, 255], floor: 6, ..Settings::default() };
        tx.send(Cmd::Settings(s)).unwrap();
        tx.send(Cmd::Start).unwrap();
        sleep(Duration::from_millis(1000));
        let f = kb.0.lock().unwrap().last_frame.clone();
        let eng = Engine::new().unwrap();
        assert!(eng.keys().iter().all(|k| f[k.off] == f[k.off + 1] && f[k.off + 1] == f[k.off + 2]), "todo en blanco");
        assert!(eng.keys().iter().any(|k| f[k.off] > 100));
        tx.send(Cmd::Quit).unwrap();
        h.join().unwrap();
    }

    #[test]
    fn quit_while_live_restores_and_recover_only_when_patched() {
        let dir = tmp("quit");
        let kb = FakeKb::new();
        let original = kb.0.lock().unwrap().config.clone();
        let (tx, h, _) = spawn(&kb, &dir);
        tx.send(Cmd::Settings(Settings { preset: "fuego".into(), ..Settings::default() })).unwrap();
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
