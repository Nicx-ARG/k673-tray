//! Acceso real al teclado con hidapi. Se prueban las interfaces con el VID:PID hasta que una responda con la identidad.
use crate::proto::{self, Hid, FRAME_LEN, IDENTITY, IDENTITY_Q, REPORT_ID};
use hidapi::{HidApi, HidDevice};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    time::Instant,
};
#[cfg(target_os = "windows")]
use std::{thread, time::Duration};

pub struct Dev(HidDevice, String);
impl Hid for Dev {
    fn send(&mut self, frame: &[u8]) -> Result<(), String> {
        self.0.send_feature_report(frame).map_err(|e| e.to_string())
    }
    fn recv(&mut self) -> Result<Vec<u8>, String> {
        let mut b = vec![0u8; FRAME_LEN];
        b[0] = REPORT_ID;
        let n = self.0.get_feature_report(&mut b).map_err(|e| e.to_string())?;
        b.truncate(n);
        Ok(b)
    }
    fn diagnostic_info(&self) -> String {
        self.1.clone()
    }
}

pub fn find(api: &HidApi) -> Result<Dev, String> {
    let mut cands: Vec<_> = api.device_list().filter(|d| d.vendor_id() == 0x258a && d.product_id() == 0x010c).collect();
    if cands.is_empty() {
        return Err("no se encontro el teclado (258A:010C). Conectalo por cable USB".into());
    }
    cands.sort_by_key(|d| d.usage_page() != 0xff00);  // primero las colecciones del fabricante
    let mut last = String::from("ninguna interfaz se pudo abrir");
    for d in cands {
        match api.open_path(d.path()) {
            Ok(dev) => {
                let interface = format!(
                    "usage_page={:04X} usage={:04X} interface={} path={}",
                    d.usage_page(),
                    d.usage(),
                    d.interface_number(),
                    d.path().to_string_lossy()
                );
                let mut dev = Dev(dev, interface);
                match proto::query(&mut dev, &IDENTITY_Q) {
                    Ok(id) if id == IDENTITY => return Ok(dev),
                    Ok(id) => last = format!("identidad inesperada {id:02X?}"),
                    Err(e) => last = e,
                }
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("ninguna interfaz respondio como el K673SP ({last})"))
}

/// Mantiene viva la instancia de HidApi y vuelve a escanear en cada conexion.
pub fn opener() -> crate::session::Opener {
    let mut api: Option<HidApi> = None;
    Box::new(move || {
        match api.as_mut() {
            Some(a) => a.refresh_devices().map_err(|e| e.to_string())?,
            None => api = Some(HidApi::new().map_err(|e| e.to_string())?),
        }
        find(api.as_ref().unwrap()).map(|d| Box::new(d) as Box<dyn Hid>)
    })
}

/// Escucha las pulsaciones solo mientras el preset actual las necesita.
/// Cuando no se usa un efecto reactivo ni Shadow, libera el handle HID del teclado.
#[derive(Default)]
pub struct KeyInputStats {
    pub open_attempts: u64,
    pub open_failures: u64,
    pub reports: u64,
    pub key_presses: u64,
    pub read_errors: u64,
    pub last_report: Option<Instant>,
    pub last_report_len: usize,
    pub last_report_id: Option<u8>,
    pub device_path: Option<String>,
    pub last_error: Option<String>,
}
impl KeyInputStats {
    pub fn summary(&self) -> String {
        let age = self.last_report
            .map(|at| format!("{}ms", at.elapsed().as_millis()))
            .unwrap_or_else(|| "sin_reportes".into());
        format!(
            "aperturas={} fallos_apertura={} reportes={} teclas_recibidas={} ultimo_reporte={} largo_reporte={} report_id={} interfaz={} errores_lectura={} ultimo_error={}",
            self.open_attempts,
            self.open_failures,
            self.reports,
            self.key_presses,
            age,
            self.last_report_len,
            self.last_report_id.map(|id| format!("0x{id:02X}")).unwrap_or_else(|| "ninguno".into()),
            self.device_path.as_deref().unwrap_or("ninguna"),
            self.read_errors,
            self.last_error.as_deref().unwrap_or("ninguno")
        )
    }
}

pub fn key_events() -> (Receiver<String>, Arc<AtomicBool>, Arc<Mutex<KeyInputStats>>) {
    let (tx, rx) = mpsc::sync_channel(64);
    let enabled = Arc::new(AtomicBool::new(false));
    let stats = Arc::new(Mutex::new(KeyInputStats::default()));
    let thread_enabled = Arc::clone(&enabled);
    let thread_stats = Arc::clone(&stats);
    #[cfg(target_os = "windows")]
    thread::spawn(move || {
        let Ok(mut api) = HidApi::new() else {
            if let Ok(mut state) = thread_stats.lock() {
                state.last_error = Some("HidApi::new() no pudo inicializarse".into());
            }
            return;
        };
        let mut device: Option<HidDevice> = None;
        let mut previous = HashSet::<u8>::new();
        let mut report = [0u8; 64];

        loop {
            if !thread_enabled.load(Ordering::Acquire) {
                device = None;
                previous.clear();
                thread::sleep(Duration::from_millis(200));
                continue;
            }

            if device.is_none() {
                let _ = api.refresh_devices();
                let mut found = false;
                // El K673 expone sus reportes de entrada (Report ID 6) en la
                // colección del fabricante FF00, no necesariamente en la colección
                // de teclado genérica 01:06.
                for info in api.device_list().filter(|d|
                    d.vendor_id() == 0x258a && d.product_id() == 0x010c &&
                    d.usage_page() == 0xff00
                ) {
                    let path = format!(
                        "usage_page={:04X} usage={:04X} interface={} path={}",
                        info.usage_page(),
                        info.usage(),
                        info.interface_number(),
                        info.path().to_string_lossy()
                    );
                    match api.open_path(info.path()) {
                        Ok(opened) => {
                            device = Some(opened);
                            found = true;
                            if let Ok(mut state) = thread_stats.lock() {
                                state.open_attempts += 1;
                                state.device_path = Some(path);
                                state.last_error = None;
                            }
                            break;
                        }
                        Err(error) => {
                            if let Ok(mut state) = thread_stats.lock() {
                                state.open_attempts += 1;
                                state.open_failures += 1;
                                state.device_path = Some(path);
                                state.last_error = Some(error.to_string());
                            }
                        }
                    }
                }
                if !found {
                    if let Ok(mut state) = thread_stats.lock() {
                        if state.device_path.is_none() {
                            state.last_error = Some("no se encontró interfaz HID de teclado 258A:010C".into());
                        }
                    }
                    let _ = api.refresh_devices();
                    thread::sleep(Duration::from_millis(800));
                    continue;
                }
                previous.clear();
            }

            if !thread_enabled.load(Ordering::Acquire) {
                continue;
            }

            let count = match device.as_mut().expect("device was just checked").read_timeout(&mut report, 100) {
                Ok(0) => continue,
                Ok(n) => n,
                Err(error) => {
                    if let Ok(mut state) = thread_stats.lock() {
                        state.read_errors += 1;
                        state.last_error = Some(error.to_string());
                    }
                    device = None;
                    previous.clear();
                    let _ = api.refresh_devices();
                    thread::sleep(Duration::from_millis(400));
                    continue;
                }
            };
            if let Ok(mut state) = thread_stats.lock() {
                state.reports += 1;
                state.last_report = Some(Instant::now());
                state.last_report_len = count;
                state.last_report_id = if report[0] == REPORT_ID { Some(report[0]) } else { None };
            }
            let Some(current) = decode_keyboard_report(&report[..count]) else { continue };
            let mut presses = 0u64;
            for code in current.difference(&previous).copied() {
                if let Some(label) = keyboard_label(code) {
                    if tx.try_send(label.to_owned()).is_ok() {
                        presses += 1;
                    }
                }
            }
            if presses > 0 {
                if let Ok(mut state) = thread_stats.lock() {
                    state.key_presses += presses;
                }
            }
            previous = current;
        }
    });
    #[cfg(not(target_os = "windows"))]
    drop(tx);
    (rx, enabled, stats)
}

/// Decodifica reportes HID de teclado con o sin Report ID.
fn decode_keyboard_report(report: &[u8]) -> Option<HashSet<u8>> {
    let has_report_id = report.len() >= 9
        || (report.len() == 8 && report.first().copied() == Some(REPORT_ID));
    let base = usize::from(has_report_id);
    if report.len() < base + 3 {
        return None;
    }

    let mut current = HashSet::<u8>::new();
    let modifiers = report[base];
    for bit in 0..8 {
        if modifiers & (1 << bit) != 0 {
            current.insert(0xE0 + bit as u8);
        }
    }
    for code in report[base + 2..report.len().min(base + 8)].iter().copied() {
        if code >= 0x04 {
            current.insert(code);
        }
    }
    Some(current)
}

#[cfg(test)]
mod report_tests {
    use super::decode_keyboard_report;

    #[test]
    fn decodes_keyboard_report_with_report_id_six_and_seven_data_bytes() {
        let keys = decode_keyboard_report(&[6, 2, 0, 0x04, 0x05, 0, 0, 0]).unwrap();
        assert!(keys.contains(&0xE1));
        assert!(keys.contains(&0x04));
        assert!(keys.contains(&0x05));
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn decodes_boot_report_without_report_id() {
        let keys = decode_keyboard_report(&[2, 0, 0x04, 0x05, 0, 0, 0, 0]).unwrap();
        assert!(keys.contains(&0xE1));
        assert!(keys.contains(&0x04));
        assert!(keys.contains(&0x05));
        assert_eq!(keys.len(), 3);
    }
}

fn keyboard_label(code: u8) -> Option<&'static str> {
    const LETTERS: [&str; 26] = [
        "A","B","C","D","E","F","G","H","I","J","K","L","M",
        "N","O","P","Q","R","S","T","U","V","W","X","Y","Z"
    ];
    const DIGITS: [&str; 10] = ["1","2","3","4","5","6","7","8","9","0"];
    if (0x04..=0x1D).contains(&code) { return Some(LETTERS[(code - 0x04) as usize]); }
    if (0x1E..=0x27).contains(&code) { return Some(DIGITS[(code - 0x1E) as usize]); }
    Some(match code {
        0x28 => "Enter", 0x29 => "Esc", 0x2A => "Backspace", 0x2B => "Tab",
        0x2C => "Space", 0x2D => "-", 0x2E => "=", 0x2F => "[", 0x30 => "]",
        0x31 => "\\", 0x33 => "Ñ", 0x34 => "'", 0x35 => "`", 0x36 => ",",
        0x37 => ".", 0x38 => "/", 0x39 => "CapsLock",
        0x3A => "F1", 0x3B => "F2", 0x3C => "F3", 0x3D => "F4",
        0x3E => "F5", 0x3F => "F6", 0x40 => "F7", 0x41 => "F8",
        0x42 => "F9", 0x43 => "F10", 0x44 => "F11", 0x45 => "F12",
        0x49 => "Insert", 0x4C => "Delete", 0x4B => "PgUp", 0x4E => "PgDn",
        0x4F => "Right", 0x50 => "Left", 0x51 => "Down", 0x52 => "Up",
        0xE0 => "LCtrl", 0xE1 => "LShift", 0xE2 => "LAlt", 0xE3 => "LWin",
        0xE4 => "RCtrl", 0xE5 => "RShift", 0xE6 => "RAlt",
        _ => return None,
    })
}

#[cfg(test)]
mod keyboard_tests {
    use super::keyboard_label;

    #[test]
    fn standard_hid_usages_map_to_the_keyboard_layout() {
        assert_eq!(keyboard_label(0x04), Some("A"));
        assert_eq!(keyboard_label(0x1D), Some("Z"));
        assert_eq!(keyboard_label(0x33), Some("Ñ"));
        assert_eq!(keyboard_label(0x3A), Some("F1"));
        assert_eq!(keyboard_label(0xE5), Some("RShift"));
        assert_eq!(keyboard_label(0xFF), None);
    }
}
