//! K673 en vivo: control, vista previa y visualizadores para el Redragon K673SP.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod engine;
mod hidio;
mod proto;
mod session;
mod update;

use eframe::egui::{self, Align, Button, Color32, Layout, Pos2, Rect, RichText, Sense, Slider, Stroke, StrokeKind, TextEdit, Vec2};
use engine::{Engine, KeyInfo, PresetInfo};
use session::{Cmd, Settings, Shared};
use std::{net::TcpListener, path::PathBuf, sync::{mpsc, Arc, Mutex}, thread::JoinHandle, time::{Duration, Instant}};

#[cfg(target_os = "windows")]
use tray_icon::{menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem}, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

// Identidad monocromática: carbón, grafito y grises. El color queda reservado
// para estados funcionales y acciones explícitas.
const ACCENT: Color32 = Color32::from_rgb(205, 205, 210);
const TEXT: Color32 = Color32::from_rgb(239, 239, 242);
const MUTED: Color32 = Color32::from_rgb(153, 153, 160);
const BACKGROUND: Color32 = Color32::from_rgba_premultiplied(12, 12, 14, 158);
const SIDEBAR: Color32 = Color32::from_rgba_premultiplied(20, 20, 23, 184);
const CARD: Color32 = Color32::from_rgba_premultiplied(29, 29, 33, 196);
const BORDER: Color32 = Color32::from_rgb(62, 62, 68);
const SELECTED: Color32 = Color32::from_rgb(53, 53, 59);
const SUCCESS: Color32 = Color32::from_rgb(42, 145, 82);
const DANGER: Color32 = Color32::from_rgb(176, 58, 58);

#[derive(Clone, Copy)]
struct ThemePalette {
    accent: Color32,
    text: Color32,
    muted: Color32,
    background: Color32,
    sidebar: Color32,
    card: Color32,
    border: Color32,
    selected: Color32,
    light: bool,
}

fn make_palette(
    accent: [u8; 3],
    text: [u8; 3],
    muted: [u8; 3],
    background: [u8; 3],
    sidebar: [u8; 3],
    card: [u8; 3],
    border: [u8; 3],
    selected: [u8; 3],
    light: bool,
) -> ThemePalette {
    let color = |rgb: [u8; 3]| Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    ThemePalette {
        accent: color(accent),
        text: color(text),
        muted: color(muted),
        background: color(background),
        sidebar: color(sidebar),
        card: color(card),
        border: color(border),
        selected: color(selected),
        light,
    }
}

fn theme_palette(theme: &str) -> ThemePalette {
    match theme {
        // Oscuros
        "carbon" => make_palette(
            [190, 190, 198], [245, 245, 248], [145, 145, 154],
            [8, 8, 10], [14, 14, 17], [23, 23, 27], [48, 48, 55], [40, 40, 47], false,
        ),
        "noche" => make_palette(
            [133, 174, 220], [232, 239, 249], [137, 153, 176],
            [8, 14, 25], [13, 22, 37], [21, 33, 52], [47, 65, 91], [31, 48, 72], false,
        ),
        "obsidiana" => make_palette(
            [194, 158, 210], [243, 235, 247], [163, 148, 173],
            [17, 11, 23], [26, 17, 34], [38, 26, 48], [76, 54, 91], [54, 37, 69], false,
        ),
        "petroleo" => make_palette(
            [115, 190, 180], [229, 244, 241], [139, 172, 168],
            [7, 20, 21], [12, 31, 33], [19, 43, 44], [43, 78, 76], [29, 58, 58], false,
        ),
        "bosque" => make_palette(
            [167, 190, 132], [235, 241, 225], [154, 169, 139],
            [13, 21, 15], [20, 32, 22], [29, 45, 31], [59, 83, 57], [40, 62, 41], false,
        ),
        "borgona" => make_palette(
            [211, 140, 155], [245, 231, 235], [178, 145, 154],
            [25, 12, 18], [38, 18, 27], [53, 27, 38], [91, 51, 65], [68, 35, 48], false,
        ),
        "cobre" | "calido" => make_palette(
            [218, 163, 111], [245, 233, 218], [177, 151, 128],
            [27, 18, 13], [40, 27, 19], [56, 38, 27], [98, 67, 48], [74, 49, 34], false,
        ),
        "pizarra" | "hierro" => make_palette(
            [150, 183, 205], [231, 239, 246], [149, 166, 181],
            [13, 20, 28], [21, 31, 42], [31, 44, 57], [62, 82, 101], [44, 61, 78], false,
        ),
        "grafito" => make_palette(
            [190, 198, 208], [239, 242, 246], [151, 161, 173],
            [16, 18, 22], [23, 26, 31], [33, 37, 44], [66, 73, 84], [48, 55, 66], false,
        ),

        // Claros
        "papel" => make_palette(
            [77, 105, 119], [42, 49, 53], [111, 121, 125],
            [239, 242, 240], [226, 232, 230], [249, 250, 248], [192, 202, 198], [215, 225, 221], true,
        ),
        "arena" => make_palette(
            [153, 105, 50], [59, 48, 37], [132, 115, 94],
            [238, 226, 205], [226, 210, 182], [248, 241, 226], [202, 181, 147], [220, 199, 166], true,
        ),
        "salvia" => make_palette(
            [80, 116, 82], [43, 56, 45], [108, 126, 108],
            [225, 235, 220], [211, 225, 205], [242, 247, 237], [177, 198, 171], [198, 217, 191], true,
        ),
        "lavanda" => make_palette(
            [113, 91, 151], [52, 45, 65], [121, 111, 139],
            [233, 228, 243], [218, 210, 235], [247, 244, 251], [194, 182, 218], [214, 203, 234], true,
        ),
        "rosa" => make_palette(
            [153, 88, 106], [62, 43, 48], [133, 105, 112],
            [242, 226, 228], [230, 208, 211], [251, 242, 242], [211, 174, 182], [229, 197, 203], true,
        ),
        "celadon" => make_palette(
            [51, 115, 111], [37, 57, 57], [100, 126, 125],
            [218, 236, 232], [201, 225, 220], [242, 250, 247], [160, 199, 192], [187, 218, 209], true,
        ),
        "hielo" => make_palette(
            [69, 111, 165], [39, 52, 68], [106, 123, 145],
            [222, 233, 245], [205, 221, 238], [244, 249, 254], [165, 190, 218], [190, 212, 235], true,
        ),
        "marfil" => make_palette(
            [143, 98, 54], [56, 46, 37], [124, 111, 96],
            [239, 231, 216], [227, 216, 197], [248, 243, 233], [203, 188, 163], [222, 207, 184], true,
        ),
        _ => make_palette(
            [190, 198, 208], [239, 242, 246], [151, 161, 173],
            [16, 18, 22], [23, 26, 31], [33, 37, 44], [66, 73, 84], [48, 55, 66], false,
        ),
    }
}

fn palette_with_backdrop(theme: &str, mode: &str) -> ThemePalette {
    let mut palette = theme_palette(theme);
    let (background, sidebar, card) = match mode {
        "mica" => (132, 178, 218),
        "acrylic" => (158, 190, 220),
        "blur" => (145, 182, 215),
        _ => (255, 255, 255),
    };
    let alpha = |color: Color32, opacity: u8| {
        let old_alpha = color.a().max(1) as f32;
        let scale = opacity as f32 / old_alpha;
        Color32::from_rgba_premultiplied(
            (color.r() as f32 * scale).round().clamp(0.0, opacity as f32) as u8,
            (color.g() as f32 * scale).round().clamp(0.0, opacity as f32) as u8,
            (color.b() as f32 * scale).round().clamp(0.0, opacity as f32) as u8,
            opacity,
        )
    };
    palette.background = alpha(palette.background, background);
    palette.sidebar = alpha(palette.sidebar, sidebar);
    palette.card = alpha(palette.card, card);
    palette
}

fn theme_label(theme: &str) -> &'static str {
    match theme {
        "carbon" => "Carbón",
        "noche" => "Noche",
        "obsidiana" => "Obsidiana",
        "petroleo" => "Petróleo",
        "bosque" => "Bosque",
        "borgona" => "Borgoña",
        "cobre" | "calido" => "Cobre",
        "pizarra" | "hierro" => "Pizarra",
        "papel" => "Papel",
        "arena" => "Arena",
        "salvia" => "Salvia",
        "lavanda" => "Lavanda",
        "rosa" => "Rosa antiguo",
        "celadon" => "Celadón",
        "hielo" => "Hielo",
        "marfil" => "Marfil",
        _ => "Grafito",
    }
}

fn hsv_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let rgb = match i.rem_euclid(6) {
        0 => [v, t, p], 1 => [q, v, p], 2 => [p, v, t],
        3 => [p, q, v], 4 => [t, p, v], _ => [v, p, q],
    };
    rgb.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn rgb_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta <= f32::EPSILON { 0.0 }
        else if max == r { ((g - b) / delta).rem_euclid(6.0) / 6.0 }
        else if max == g { ((b - r) / delta + 2.0) / 6.0 }
        else { ((r - g) / delta + 4.0) / 6.0 };
    let s = if max <= f32::EPSILON { 0.0 } else { delta / max };
    (h, s, max)
}

fn color_picker_shape(ui: &mut egui::Ui, color: &mut [u8; 3], shape: &str) {
    match shape {
        "circle" => {
            let size = 142.0;
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            let center = rect.center();
            let radius = size * 0.43;
            for segment in 0..96 {
                let a0 = segment as f32 / 96.0 * std::f32::consts::TAU;
                let a1 = (segment + 1) as f32 / 96.0 * std::f32::consts::TAU;
                let point = |angle: f32| center + Vec2::new(angle.cos(), angle.sin()) * radius;
                let hue_color = hsv_rgb(segment as f32 / 96.0, 0.95, 1.0);
                painter.line_segment(
                    [point(a0), point(a1)],
                    Stroke::new(9.0, Color32::from_rgb(hue_color[0], hue_color[1], hue_color[2])),
                );
            }
            painter.circle_filled(center, radius - 8.0, Color32::from_rgb(color[0], color[1], color[2]));
            painter.circle_stroke(center, radius - 8.0, Stroke::new(1.0, Color32::from_gray(210)));
            if (response.clicked() || response.dragged()) {
                if let Some(pointer) = response.interact_pointer_pos() {
                    let delta = pointer - center;
                    let distance = delta.length();
                    if distance <= radius + 5.0 && distance > 0.0 {
                        let hue = (delta.y.atan2(delta.x) / std::f32::consts::TAU).rem_euclid(1.0);
                        let saturation = ((distance - 9.0) / (radius - 9.0)).clamp(0.0, 1.0);
                        let (_, _, value) = rgb_hsv(*color);
                        *color = hsv_rgb(hue, saturation, value.max(0.08));
                    }
                }
            }
            let (mut hue, mut saturation, mut value) = rgb_hsv(*color);
            ui.vertical(|ui| {
                if ui.add(Slider::new(&mut value, 0.08..=1.0).text("Brillo")).changed() {
                    *color = hsv_rgb(hue, saturation, value);
                }
                if ui.add(Slider::new(&mut saturation, 0.0..=1.0).text("Saturación")).changed() {
                    *color = hsv_rgb(hue, saturation, value);
                }
                if ui.add(Slider::new(&mut hue, 0.0..=1.0).text("Tono")).changed() {
                    *color = hsv_rgb(hue, saturation, value);
                }
            });
        }
        "triangle" => {
            let size = 142.0;
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            let top = Pos2::new(rect.center().x, rect.top() + 8.0);
            let left = Pos2::new(rect.left() + 8.0, rect.bottom() - 8.0);
            let right = Pos2::new(rect.right() - 8.0, rect.bottom() - 8.0);
            let (hue, _, _) = rgb_hsv(*color);
            let hue_rgb = hsv_rgb(hue, 1.0, 1.0);
            let mut mesh = egui::epaint::Mesh::default();
            mesh.vertices.push(egui::epaint::Vertex::untextured(top, Color32::from_rgb(hue_rgb[0], hue_rgb[1], hue_rgb[2])));
            mesh.vertices.push(egui::epaint::Vertex::untextured(left, Color32::WHITE));
            mesh.vertices.push(egui::epaint::Vertex::untextured(right, Color32::BLACK));
            mesh.indices.extend_from_slice(&[0, 1, 2]);
            painter.add(egui::Shape::mesh(mesh));
            let edge = Stroke::new(1.0, Color32::from_gray(210));
            painter.line_segment([top, left], edge);
            painter.line_segment([left, right], edge);
            painter.line_segment([right, top], edge);
            if response.clicked() || response.dragged() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    let v0 = left - top;
                    let v1 = right - top;
                    let v2 = pointer - top;
                    let denom = v0.x * v1.y - v1.x * v0.y;
                    if denom.abs() > f32::EPSILON {
                        let wb = (v2.x * v1.y - v1.x * v2.y) / denom;
                        let wc = (v0.x * v2.y - v2.x * v0.y) / denom;
                        let wa = 1.0 - wb - wc;
                        if wa >= 0.0 && wb >= 0.0 && wc >= 0.0 {
                            *color = [
                                (hue_rgb[0] as f32 * wa + 255.0 * wb).round() as u8,
                                (hue_rgb[1] as f32 * wa + 255.0 * wb).round() as u8,
                                (hue_rgb[2] as f32 * wa + 255.0 * wb).round() as u8,
                            ];
                        }
                    }
                }
            }
            let (mut selected_hue, _, _) = rgb_hsv(*color);
            if ui.add(Slider::new(&mut selected_hue, 0.0..=1.0).text("Tono del triángulo")).changed() {
                let (_, saturation, value) = rgb_hsv(*color);
                *color = hsv_rgb(selected_hue, saturation, value);
            }
        }
        _ => { ui.color_edit_button_srgb(color); }
    }
}

const SWATCHES: [(&str, [u8; 3]); 10] = [
    ("Blanco", [255, 255, 255]), ("Blanco cálido", [255, 214, 170]),
    ("Rojo", [255, 0, 0]), ("Naranja", [255, 100, 0]), ("Amarillo", [255, 220, 0]),
    ("Verde", [0, 255, 40]), ("Cian", [0, 230, 255]), ("Azul", [0, 60, 255]),
    ("Violeta", [150, 0, 255]), ("Rosa", [255, 40, 150]),
];


#[cfg(target_os = "windows")]
enum TrayAction { Open, ToggleWindow, ToggleLive, Quit }

enum UpdateMessage {
    Checked(Result<update::CheckResult, String>),
    Downloaded(Result<PathBuf, String>),
}

struct App {
    s: Settings,
    sent: Settings,
    shared: Arc<Mutex<Shared>>,
    tx: mpsc::Sender<Cmd>,
    handle: Option<JoinHandle<()>>,
    presets: Vec<PresetInfo>,
    keys: Vec<KeyInfo>,
    dir: PathBuf,
    pending: bool,
    last_status: String,
    update_tx: mpsc::Sender<UpdateMessage>,
    update_rx: mpsc::Receiver<UpdateMessage>,
    update_busy: bool,
    update_status: String,
    update_available: Option<update::UpdateInfo>,
    update_downloaded: Option<PathBuf>,
    window_hidden: bool,
    settings_open: bool,
    scale_dragging: bool,
    preset_filter: String,
    preview_drag_origin: Option<u32>,
    preview_height_drag: Option<u32>,
    applied_theme: String,
    last_preview_ping: Instant,


    #[cfg(target_os = "windows")]
    tray_icon: Option<TrayIcon>,
    #[cfg(target_os = "windows")]
    tray_window_item: Option<MenuItem>,
    #[cfg(target_os = "windows")]
    tray_live_item: Option<MenuItem>,
    #[cfg(target_os = "windows")]
    tray_tx: Option<mpsc::Sender<TrayAction>>,
    #[cfg(target_os = "windows")]
    tray_rx: mpsc::Receiver<TrayAction>,
    #[cfg(target_os = "windows")]
    tray_attempted: bool,
    #[cfg(target_os = "windows")]
    glass_applied: u32,
    #[cfg(target_os = "windows")]
    glass_retry_until: Instant,
    #[cfg(target_os = "windows")]
    glass_next_attempt: Instant,
    #[cfg(target_os = "windows")]
    exit_requested: bool,
}


#[cfg(target_os = "windows")]
#[repr(C)]
struct AccentPolicy {
    accent_state: i32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: i32,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct WindowCompositionAttributeData {
    attribute: i32,
    data: *mut std::ffi::c_void,
    size: usize,
}

#[cfg(target_os = "windows")]
struct WindowSearch {
    pid: u32,
    hwnd: *mut std::ffi::c_void,
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: Option<unsafe extern "system" fn(*mut std::ffi::c_void, isize) -> i32>, data: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: *mut std::ffi::c_void, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: *mut std::ffi::c_void) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
}

#[cfg(target_os = "windows")]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut std::ffi::c_void,
        attribute: u32,
        value: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn find_app_window(hwnd: *mut std::ffi::c_void, data: isize) -> i32 {
    let search = &mut *(data as *mut WindowSearch);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == search.pid && IsWindowVisible(hwnd) != 0 {
        search.hwnd = hwnd;
        0
    } else {
        1
    }
}

#[cfg(target_os = "windows")]
fn set_accent_policy(hwnd: *mut std::ffi::c_void, policy: &mut AccentPolicy) -> bool {
    unsafe {
        let user32_name: Vec<u16> = "user32.dll".encode_utf16().chain(Some(0)).collect();
        let module = GetModuleHandleW(user32_name.as_ptr());
        if module.is_null() {
            return false;
        }
        let symbol = GetProcAddress(module, b"SetWindowCompositionAttribute\0".as_ptr());
        if symbol.is_null() {
            return false;
        }
        let set_attribute: unsafe extern "system" fn(
            *mut std::ffi::c_void,
            *mut WindowCompositionAttributeData,
        ) -> i32 = std::mem::transmute(symbol);
        let mut data = WindowCompositionAttributeData {
            attribute: 19, // WCA_ACCENT_POLICY
            data: policy as *mut _ as *mut std::ffi::c_void,
            size: std::mem::size_of::<AccentPolicy>(),
        };
        set_attribute(hwnd, &mut data) != 0
    }
}

#[cfg(target_os = "windows")]
fn apply_window_backdrop(mode: &str, opacity: u8, light_theme: bool) -> bool {
    let mut search = WindowSearch {
        pid: unsafe { GetCurrentProcessId() },
        hwnd: std::ptr::null_mut(),
    };
    unsafe { EnumWindows(Some(find_app_window), &mut search as *mut _ as isize); }
    if search.hwnd.is_null() {
        return false;
    }

    // DWMSBT_MAINWINDOW es Mica en Windows 11 22H2 o posterior.
    // En sistemas anteriores DWM rechaza el atributo y usamos Acrylic.
    if mode == "mica" {
        let dark_mode = if light_theme { 0i32 } else { 1i32 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                search.hwnd,
                20, // DWMWA_USE_IMMERSIVE_DARK_MODE
                &dark_mode as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }

        let mica = 2i32; // DWMSBT_MAINWINDOW
        let result = unsafe {
            DwmSetWindowAttribute(
                search.hwnd,
                38, // DWMWA_SYSTEMBACKDROP_TYPE
                &mica as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            )
        };
        if result == 0 {
            let mut clear_accent = AccentPolicy {
                accent_state: 0,
                accent_flags: 0,
                gradient_color: 0,
                animation_id: 0,
            };
            let _ = set_accent_policy(search.hwnd, &mut clear_accent);
            return true;
        }
        // Windows 10 / anterior a 22H2: alternativa Acrylic.
    } else {
        let none = 1i32; // DWMSBT_NONE
        unsafe {
            let _ = DwmSetWindowAttribute(
                search.hwnd,
                38,
                &none as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    let alpha = ((opacity as u32 * 255) / 100).min(255);
    let (state, rgb) = match mode {
        "blur" => (3, (12u32, 15u32, 20u32)),
        "none" => (0, (0u32, 0u32, 0u32)),
        _ => (4, (20u32, 22u32, 24u32)), // Acrylic, incluido el fallback de Mica
    };
    let mut policy = AccentPolicy {
        accent_state: state,
        accent_flags: 0,
        gradient_color: (alpha << 24) | (rgb.0 << 16) | (rgb.1 << 8) | rgb.2,
        animation_id: 0,
    };
    set_accent_policy(search.hwnd, &mut policy)
}

fn configure_system_font(ctx: &egui::Context) {
    #[cfg(target_os = "windows")]
    {
        let windows_dir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let font_path = windows_dir.join("Fonts").join("segoeui.ttf");
        if let Ok(bytes) = std::fs::read(font_path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "k673-system-ui".to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "k673-system-ui".to_owned());
            ctx.set_fonts(fonts);
        }
    }
}

fn configure_theme(ctx: &egui::Context, theme: &str, glass_mode: &str) {
    let p = palette_with_backdrop(theme, glass_mode);
    let mut visuals = if p.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    visuals.override_text_color = Some(p.text);
    visuals.weak_text_color = Some(p.muted);
    visuals.panel_fill = p.background;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.background;
    visuals.faint_bg_color = p.selected;
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.selection.bg_fill = p.selected;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.bg_fill = p.selected;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.hovered.bg_fill = p.border;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.slider_trailing_fill = true;
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.slider_width = 190.0;
    style.animation_time = 0.28;
    style.interaction.resize_grab_radius_side = 12.0;
    // Scrollbars sólidos reservan su propio espacio y nunca se dibujan encima
    // de los elementos de la biblioteca.
    style.spacing.scroll.floating = false;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.bar_inner_margin = 8.0;
    style.visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(4);
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(4);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(4);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(4);
    ctx.set_style(style);
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // Agrupación editorial plana: separar secciones sin convertir cada ajuste en una tarjeta.
    egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .inner_margin(egui::Margin::symmetric(0, 10))
        .show(ui, add);
    ui.separator();
}

#[cfg(target_os = "windows")]
fn build_tray(ctx: &egui::Context, action_tx: mpsc::Sender<TrayAction>) -> Result<(TrayIcon, MenuItem, MenuItem), String> {
    let window_item = MenuItem::with_id("k673-window", "Ocultar ventana", true, None);
    let live_item = MenuItem::with_id("k673-live", "Iniciar en el teclado", true, None);
    let quit_item = MenuItem::with_id("k673-quit", "Salir", true, None);
    let separator = PredefinedMenuItem::separator();
    let window_id = window_item.id().clone();
    let live_id = live_item.id().clone();
    let quit_id = quit_item.id().clone();
    let menu = Menu::with_items(&[&window_item, &live_item, &separator, &quit_item])
        .map_err(|e| format!("no se pudo crear el menú de la bandeja: {e}"))?;
    let data = icon();
    let tray_image = tray_icon::Icon::from_rgba(data.rgba, data.width, data.height)
        .map_err(|e| format!("icono de bandeja no válido: {e}"))?;
    let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false)
        .with_tooltip("K673 en vivo").with_icon(tray_image).build()
        .map_err(|e| format!("no se pudo crear el icono de la bandeja: {e}"))?;

    // Reenviar los eventos hacia egui evita depender de un polling mientras la ventana esta oculta.
    let menu_tx = action_tx.clone();
    let menu_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let action = if event.id == window_id { Some(TrayAction::ToggleWindow) }
            else if event.id == live_id { Some(TrayAction::ToggleLive) }
            else if event.id == quit_id { Some(TrayAction::Quit) }
            else { None };
        if let Some(action) = action { let _ = menu_tx.send(action); }
        menu_ctx.request_repaint();
    })));

    let icon_ctx = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let open = match event {
            TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => true,
            TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => true,
            _ => false,
        };
        if open { let _ = action_tx.send(TrayAction::Open); }
        icon_ctx.request_repaint();
    }));
    Ok((tray, window_item, live_item))
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf) -> Result<App, String> {
        configure_system_font(&cc.egui_ctx);
        let eng = Engine::new()?;
        let (presets, keys) = (eng.list().to_vec(), eng.keys().to_vec());
        drop(eng);
        let mut s = session::load_settings(&dir);
        if !s.glass_enabled { s.glass_mode = "none".into(); }
        if s.glass_mode == "none" { s.glass_enabled = false; }
        s.preview_fps = s.preview_fps.clamp(8, 30);
        s.custom_colors.truncate(12);
        configure_theme(&cc.egui_ctx, &s.theme, &s.glass_mode);
        if !presets.iter().any(|p| p.id == s.preset) { s.preset = Settings::default().preset; }
        s.ui_scale = s.ui_scale.clamp(75, 150);
        s.sync_active_preset();
        cc.egui_ctx.set_zoom_factor(s.ui_scale as f32 / 100.0);

        let (update_tx, update_rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, rx) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        let (d, sh) = (dir.clone(), shared.clone());
        let handle = std::thread::spawn(move || {
            session::run(rx, hidio::opener(), d, sh, Box::new(move || ctx.request_repaint()));
        });
        let pending = session::has_pending_base(&dir);
        #[cfg(target_os = "windows")]
        let (tray_tx, tray_rx) = mpsc::channel();
        #[cfg(target_os = "windows")]
        let glass_start = Instant::now();
        let applied_theme = format!("{}:{}", s.theme, s.glass_mode);
        Ok(App {
            sent:s.clone(), s, shared, tx, handle:Some(handle), presets, keys, dir,
            pending, last_status:String::new(), window_hidden:false, settings_open:false, scale_dragging:false, preset_filter:String::new(), preview_drag_origin:None, preview_height_drag:None, applied_theme, last_preview_ping:Instant::now(),
            update_tx, update_rx, update_busy:false, update_status:String::new(),
            update_available:None, update_downloaded:None,
            #[cfg(target_os = "windows")] tray_icon:None,
            #[cfg(target_os = "windows")] tray_window_item:None,
            #[cfg(target_os = "windows")] tray_live_item:None,
            #[cfg(target_os = "windows")] tray_tx:Some(tray_tx),
            #[cfg(target_os = "windows")] tray_rx,
            #[cfg(target_os = "windows")] tray_attempted:false,
            #[cfg(target_os = "windows")] glass_applied:u32::MAX,
            #[cfg(target_os = "windows")] glass_retry_until:glass_start + Duration::from_millis(1600),
            #[cfg(target_os = "windows")] glass_next_attempt:glass_start,
            #[cfg(target_os = "windows")] exit_requested:false,
        })
    }

    fn palette(&self) -> ThemePalette {
        palette_with_backdrop(&self.s.theme, &self.s.glass_mode)
    }

    fn sync_audio_sensitivity_links(&mut self) {
        if self.s.link_bass_sens { self.s.bass_sens = self.s.sens; }
        if self.s.link_treble_sens { self.s.treble_sens = self.s.sens; }
    }

    fn preview(&self, ui: &mut egui::Ui, colors: &[[u8;3]], requested_height: f32) {
        let width = ui.available_width().min(1240.0);
        let height = requested_height.clamp(130.0, 520.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let painter = ui.painter_at(rect);

        // Vista limpia y plana: prioriza la distribución y la lectura de las teclas.
        painter.rect_filled(rect, 4.0, Color32::from_rgb(15, 16, 18));
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, Color32::from_rgb(48, 49, 54)),
            StrokeKind::Inside,
        );

        // El teclado conserva siempre su proporción. El área puede crecer o reducirse
        // sin estirar las teclas ni alterar sus coordenadas.
        let available_width = (rect.width() - 28.0).max(100.0);
        let available_height = (rect.height() - 18.0).max(50.0);
        let board_width = available_width.min(available_height * 2.615);
        let board_height = board_width / 2.615;
        let board = Rect::from_center_size(rect.center(), Vec2::new(board_width, board_height));
        let board = board.shrink(0.0);

        painter.rect_filled(board, 2.0, Color32::from_rgb(12, 13, 15));
        painter.rect_stroke(
            board,
            2.0,
            Stroke::new(0.8, Color32::from_rgb(39, 40, 45)),
            StrokeKind::Inside,
        );

        let key_area = board.shrink(3.0);
        for (index, key) in self.keys.iter().enumerate() {
            let min = Pos2::new(
                key_area.left() + key.x / 100.0 * key_area.width(),
                key_area.top() + key.y / 100.0 * key_area.height(),
            );
            let key_rect = Rect::from_min_size(
                min,
                Vec2::new(
                    key.w / 100.0 * key_area.width(),
                    key.h / 100.0 * key_area.height(),
                ),
            )
            .shrink(0.3);

            let rgb = colors.get(index).copied().unwrap_or([0, 0, 0]);
            let key_color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            painter.rect_filled(key_rect, 2.0, key_color);

            let edge = if rgb[0].max(rgb[1]).max(rgb[2]) > 80 {
                Color32::from_gray(55)
            } else {
                Color32::from_gray(38)
            };
            painter.rect_stroke(
                key_rect,
                2.0,
                Stroke::new(0.8, edge),
                StrokeKind::Inside,
            );

            let luminance =
                0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32;
            let ink = if luminance > 140.0 {
                Color32::from_gray(20)
            } else {
                Color32::from_gray(165)
            };
            // El tamaño depende de la altura de la fila, no del ancho de cada tecla.
            // Así todas las leyendas mantienen una escala uniforme.
            let display_label = match key.label.as_str() {
                "Backspace" => "Back",
                "CapsLock" => "Caps",
                "Insert" => "Ins",
                "Delete" => "Del",
                "LShift" | "RShift" => "Shift",
                "LCtrl" | "RCtrl" => "Ctrl",
                "LWin" => "Win",
                "LAlt" | "RAlt" => "Alt",
                "Left" => "←",
                "Right" => "→",
                "Up" => "↑",
                "Down" => "↓",
                "Space" => "",
                other => other,
            };
            if !display_label.is_empty() {
                let label_size = (key_rect.height() * 1.12).clamp(7.0, 11.0);
                painter.text(
                    key_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    display_label,
                    egui::FontId::proportional(label_size),
                    ink,
                );
            }
        }
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui, audio: bool) {
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Ajustes del efecto").size(15.0).strong());
                    let mut independent = self.s.per_preset;
                    if ui.checkbox(&mut independent, "Guardar ajustes independientes por preset").changed() {
                        self.s.set_per_preset(independent);
                    }
                    ui.label(RichText::new(
                        if self.s.per_preset {
                            "Cada efecto recuerda sus FPS, velocidad, brillo, color y sensibilidad."
                        } else {
                            "Desactivado: todos los presets comparten los mismos ajustes."
                        }
                    ).size(11.0).color(self.palette().muted));
                    ui.label(RichText::new("FPS objetivo. La tasa real depende del tiempo de cálculo del efecto y de la respuesta USB del teclado.").size(10.5).color(self.palette().muted));
                    ui.add_space(8.0);
                    let compact = ui.available_width() < 390.0;
                    if compact {
                        let width=ui.available_width();
                        ui.label("Cuadros por segundo");
                        egui::ComboBox::from_id_salt("fps").selected_text(format!("{} FPS",self.s.fps)).width(width).show_ui(ui,|ui|{
                            for v in [8u32, 12, 15, 20, 24, 30, 40, 45, 50, 60] {ui.selectable_value(&mut self.s.fps,v,format!("{v} FPS"));}
                        });
                        ui.add_space(7.0);
                        ui.label("Velocidad del efecto").on_hover_text("Cambia el ritmo de la animación, no los FPS enviados.");
                        ui.add_sized([width,20.0],Slider::new(&mut self.s.speed,25..=200).suffix(" %").trailing_fill(true));
                        ui.add_space(7.0);
                        ui.label("Brillo");
                        ui.add_sized([width,20.0],Slider::new(&mut self.s.bright,10..=100).suffix(" %").trailing_fill(true));
                        ui.add_space(7.0);
                        ui.label("Nivel de negro").on_hover_text("Apaga colores muy tenues que pueden dejar un fondo encendido.");
                        ui.add_sized([width,20.0],Slider::new(&mut self.s.floor,0..=40).suffix(" %").trailing_fill(true));
                        if audio {
                            ui.add_space(7.0);
                            ui.label("Sensibilidad general");
                            if ui.add_sized([width,20.0],Slider::new(&mut self.s.sens,50..=250).suffix(" %").trailing_fill(true)).changed() { self.sync_audio_sensitivity_links(); }
                            if ui.checkbox(&mut self.s.link_bass_sens,"Vincular graves a la general").changed() && self.s.link_bass_sens { self.s.bass_sens = self.s.sens; }
                            ui.label("Respuesta de graves").on_hover_text("Ganancia independiente para los golpes de baja frecuencia.");
                            ui.add_enabled(!self.s.link_bass_sens, Slider::new(&mut self.s.bass_sens,50..=300).suffix(" %").trailing_fill(true));
                            if ui.checkbox(&mut self.s.link_treble_sens,"Vincular agudos a la general").changed() && self.s.link_treble_sens { self.s.treble_sens = self.s.sens; }
                            ui.label("Sensibilidad de agudos").on_hover_text("Ganancia independiente para las frecuencias altas.");
                            ui.add_enabled(!self.s.link_treble_sens, Slider::new(&mut self.s.treble_sens,50..=300).suffix(" %").trailing_fill(true));
                            ui.checkbox(&mut self.s.shadow_keys,"Shadow: apagar brevemente al pulsar").on_hover_text("En presets de audio, atenúa una tecla iluminada cuando la pulsás y la recupera suavemente.");
                        }
                    } else {
                        egui::Grid::new("opts").num_columns(2).spacing([18.0,10.0]).show(ui,|ui|{
                            ui.label("Cuadros por segundo");
                            egui::ComboBox::from_id_salt("fps").selected_text(format!("{} FPS",self.s.fps)).show_ui(ui,|ui|{
                                for v in [8u32, 12, 15, 20, 24, 30, 40, 45, 50, 60] {ui.selectable_value(&mut self.s.fps,v,format!("{v} FPS"));}
                            });
                            ui.end_row();
                            ui.label("Velocidad del efecto").on_hover_text("Cambia el ritmo de la animación, no los FPS enviados.");
                            ui.add(Slider::new(&mut self.s.speed,25..=200).suffix(" %").trailing_fill(true));
                            ui.end_row();
                            ui.label("Brillo");
                            ui.add(Slider::new(&mut self.s.bright,10..=100).suffix(" %").trailing_fill(true));
                            ui.end_row();
                            ui.label("Nivel de negro").on_hover_text("Apaga colores muy tenues que pueden dejar un fondo encendido.");
                            ui.add(Slider::new(&mut self.s.floor,0..=40).suffix(" %").trailing_fill(true));
                            ui.end_row();
                            if audio {
                                ui.label("Sensibilidad general");
                                if ui.add(Slider::new(&mut self.s.sens,50..=250).suffix(" %").trailing_fill(true)).changed() { self.sync_audio_sensitivity_links(); }
                                ui.end_row();
                                ui.label("Respuesta de graves").on_hover_text("Ganancia independiente para los golpes de baja frecuencia.");
                                ui.add_enabled(!self.s.link_bass_sens, Slider::new(&mut self.s.bass_sens,50..=300).suffix(" %").trailing_fill(true));
                                ui.end_row();
                                ui.label("Vincular graves a sensibilidad general");
                                if ui.checkbox(&mut self.s.link_bass_sens,"Vincular").changed() && self.s.link_bass_sens { self.s.bass_sens = self.s.sens; }
                                ui.end_row();
                                ui.label("Sensibilidad de agudos").on_hover_text("Ganancia independiente para las frecuencias altas.");
                                ui.add_enabled(!self.s.link_treble_sens, Slider::new(&mut self.s.treble_sens,50..=300).suffix(" %").trailing_fill(true));
                                ui.end_row();
                                ui.label("Vincular agudos a sensibilidad general");
                                if ui.checkbox(&mut self.s.link_treble_sens,"Vincular").changed() && self.s.link_treble_sens { self.s.treble_sens = self.s.sens; }
                                ui.end_row();
                                ui.label("Shadow");
                                ui.checkbox(&mut self.s.shadow_keys,"Atenuar al pulsar una tecla iluminada");
                                ui.end_row();
                            }
                        });
                    }
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Color").size(15.0).strong());
                    ui.horizontal(|ui|{
                        ui.radio_value(&mut self.s.use_color,false,"Original del preset");
                        ui.radio_value(&mut self.s.use_color,true,"Un solo color");
                    });
                    if self.s.use_color {
                        ui.horizontal(|ui| {
                            ui.label("Selector");
                            egui::ComboBox::from_id_salt("color_picker_shape")
                                .selected_text(match self.s.color_picker_shape.as_str() { "circle" => "Círculo", "triangle" => "Triángulo", _ => "Cuadrado" })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.s.color_picker_shape, "square".into(), "Cuadrado");
                                    ui.selectable_value(&mut self.s.color_picker_shape, "circle".into(), "Círculo");
                                    ui.selectable_value(&mut self.s.color_picker_shape, "triangle".into(), "Triángulo");
                                });
                        });
                        ui.horizontal_wrapped(|ui| {
                            color_picker_shape(ui, &mut self.s.color, &self.s.color_picker_shape);
                            for (name,c) in SWATCHES {
                                let b=Button::new("").fill(Color32::from_rgb(c[0],c[1],c[2])).min_size(Vec2::new(23.0,23.0));
                                if ui.add(b).on_hover_text(name).clicked(){self.s.color=c;}
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("+ Guardar color").clicked() && !self.s.custom_colors.contains(&self.s.color) && self.s.custom_colors.len() < 12 {
                                self.s.custom_colors.push(self.s.color);
                            }
                            for index in 0..self.s.custom_colors.len() {
                                let rgb = self.s.custom_colors[index];
                                let response = ui.add(Button::new("").fill(Color32::from_rgb(rgb[0],rgb[1],rgb[2])).min_size(Vec2::new(24.0,24.0)))
                                    .on_hover_text("Color guardado, clic para usar, clic derecho para quitar");
                                if response.clicked() { self.s.color = rgb; }
                                if response.secondary_clicked() { self.s.custom_colors.remove(index); break; }
                            }
                            if self.s.custom_colors.len() >= 12 { ui.label("Máximo 12 colores guardados"); }
                        });
                    }
                });

    }

    fn app_settings_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, running: bool) {
        ui.label(RichText::new("CONFIGURACIÓN").size(10.0).strong().color(self.palette().accent));
        ui.heading("Preferencias de la aplicación");
        ui.label(RichText::new("Ajustes generales, apariencia y comportamiento.").size(12.0).color(self.palette().muted));
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Escala de interfaz").size(15.0).strong());
                    ui.horizontal(|ui|{
                        let scale_response = ui.add(Slider::new(&mut self.s.ui_scale, 75..=150).suffix(" %").trailing_fill(true));
                        self.scale_dragging = scale_response.dragged();
                        if ui.button("100 %").on_hover_text("Restablecer el tamaño").clicked() {
                            self.s.ui_scale = 100;
                        }
                    });
                    ui.label(RichText::new("También podés mantener Ctrl y mover la rueda del mouse.").size(11.0).color(self.palette().muted));
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Rendimiento y movimiento").size(15.0).strong());
                    ui.label("Frecuencia de la vista previa");
                    ui.add(Slider::new(&mut self.s.preview_fps,8..=30).suffix(" FPS").trailing_fill(true));
                    ui.checkbox(&mut self.s.reduce_animations,"Reducir animaciones de la interfaz");
                    ui.label(RichText::new("Desactiva las transiciones animadas de la interfaz, sin afectar la frecuencia del modo en vivo.").size(11.0).color(self.palette().muted));
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Tema visual").size(15.0).strong());
                    egui::ComboBox::from_id_salt("app_theme")
                        .width(240.0)
                        .height(240.0)
                        .selected_text(theme_label(&self.s.theme))
                        .show_ui(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(230.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.label(RichText::new("OSCUROS").size(9.0).strong().color(self.palette().muted));
                                    for (id, label) in [
                                        ("grafito", "Grafito"),
                                        ("carbon", "Carbón"),
                                        ("noche", "Noche"),
                                        ("obsidiana", "Obsidiana"),
                                        ("petroleo", "Petróleo"),
                                        ("bosque", "Bosque"),
                                        ("borgona", "Borgoña"),
                                        ("cobre", "Cobre"),
                                        ("pizarra", "Pizarra"),
                                    ] {
                                        ui.selectable_value(&mut self.s.theme, id.to_owned(), label);
                                    }
                                    ui.separator();
                                    ui.label(RichText::new("CLAROS").size(9.0).strong().color(self.palette().muted));
                                    for (id, label) in [
                                        ("marfil", "Marfil"),
                                        ("papel", "Papel"),
                                        ("arena", "Arena"),
                                        ("salvia", "Salvia"),
                                        ("lavanda", "Lavanda"),
                                        ("rosa", "Rosa antiguo"),
                                        ("celadon", "Celadón"),
                                        ("hielo", "Hielo"),
                                    ] {
                                        ui.selectable_value(&mut self.s.theme, id.to_owned(), label);
                                    }
                                });
                        });
                    ui.label(RichText::new("Paletas claras y oscuras con fondos, superficies y acentos diferenciados.").size(11.0).color(self.palette().muted));
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Estilo de ventana").size(15.0).strong());
                    egui::ComboBox::from_id_salt("glass_mode")
                        .width(240.0)
                        .height(170.0)
                        .selected_text(match self.s.glass_mode.as_str() {
                            "mica" => "Mica",
                            "blur" => "Desenfoque",
                            "none" => "Opaco",
                            _ => "Acrylic",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.s.glass_mode, "mica".into(), "Mica");
                            ui.selectable_value(&mut self.s.glass_mode, "acrylic".into(), "Acrylic");
                            ui.selectable_value(&mut self.s.glass_mode, "blur".into(), "Desenfoque");
                            ui.selectable_value(&mut self.s.glass_mode, "none".into(), "Opaco");
                        });
                    self.s.glass_enabled = self.s.glass_mode != "none";
                    let tint_enabled = self.s.glass_enabled && self.s.glass_mode != "mica";
                    ui.add_enabled(tint_enabled, Slider::new(&mut self.s.glass_opacity, 20..=90).suffix(" %").trailing_fill(true));
                    ui.label(RichText::new(match self.s.glass_mode.as_str() {
                        "mica" => "Material nativo de Windows 11. En Windows 10 o versiones anteriores se usa Acrylic como alternativa.",
                        "blur" => "Desenfoque básico de Windows, sin el tinte de Acrylic.",
                        "none" => "Fondo sólido, sin composición translúcida.",
                        _ => "Acrylic combina desenfoque y tinte translúcido. La intensidad controla el tinte."
                    }).size(11.0).color(self.palette().muted));
                });
                ui.add_space(12.0);
                card(ui, |ui| {
                    ui.label(RichText::new("Configuración del teclado").size(15.0).strong());
                    ui.label(RichText::new("Comprobar remapeo de teclas").size(13.0).strong());
                    ui.label(RichText::new("Consulta las capas base y Fn del firmware por USB. Es una prueba de lectura: no cambia ninguna tecla ni guarda nada en el teclado.").size(11.0).color(self.palette().muted));
                    ui.add_space(6.0);
                    ui.add_enabled_ui(!running, |ui| {
                        if ui.button("Comprobar compatibilidad").clicked() {
                            let _ = self.tx.send(Cmd::ProbeKeymap);
                        }
                    });
                    if running {
                        ui.label(RichText::new("Detené el modo en vivo para liberar la conexión USB.").size(10.5).color(self.palette().muted));
                    }
                    ui.label(RichText::new("El editor de remapeo y las macros se habilitarán únicamente cuando el protocolo de este firmware esté confirmado.").size(10.5).color(self.palette().muted));
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Actualizaciones").size(15.0).strong());
                    ui.horizontal(|ui|{
                        ui.label(RichText::new(format!("Versión instalada: {}", env!("CARGO_PKG_VERSION"))).size(11.0).color(self.palette().muted));
                        if ui.add_enabled(!self.update_busy, Button::new(if self.update_busy {"Buscando..."} else {"Buscar actualizaciones"})).clicked() {
                            self.update_busy = true;
                            self.update_status = "Consultando GitHub Releases...".into();
                            let tx = self.update_tx.clone();
                            std::thread::spawn(move || {
                                let result = update::check_latest();
                                let _ = tx.send(UpdateMessage::Checked(result));
                            });
                        }
                    });
                    if let Some(info) = self.update_available.clone() {
                        ui.label(RichText::new(format!("Versión {} disponible", info.version)).color(self.palette().accent));
                        if ui.add_enabled(!self.update_busy, Button::new("Descargar actualización")).clicked() {
                            self.update_busy = true;
                            self.update_status = "Descargando actualización...".into();
                            let tx = self.update_tx.clone();
                            std::thread::spawn(move || {
                                let result = update::download(&info);
                                let _ = tx.send(UpdateMessage::Downloaded(result));
                            });
                        }
                    }
                    if let Some(path) = self.update_downloaded.clone() {
                        if ui.button("Aplicar y reiniciar").clicked() {
                            match update::launch_installer(path) {
                                Ok(()) => {
                                    #[cfg(target_os = "windows")]
                                    { self.exit_requested = true; }
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                },
                                Err(error) => self.update_status = format!("No se pudo iniciar el instalador: {error}"),
                            }
                        }
                    }
                    if !self.update_status.is_empty() {
                        ui.label(RichText::new(&self.update_status).size(11.0).color(self.palette().muted));
                    }
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Comportamiento de la ventana").size(15.0).strong());
                    #[cfg(target_os = "windows")]
                    let tray_available=self.tray_icon.is_some();
                    #[cfg(not(target_os = "windows"))]
                    let tray_available=false;
                    ui.add_enabled(tray_available,egui::Checkbox::new(&mut self.s.minimize_to_tray,
                        "Al cerrar, mantener la aplicación en el área de notificación"));
                    let description=if tray_available {
                        "Clic izquierdo en el icono para abrir. Clic derecho para el menú."
                    } else {
                        "La integración con el área de notificación no está disponible en esta compilación."
                    };
                    ui.label(RichText::new(description).size(11.0).color(self.palette().muted));
                });
                ui.add_space(12.0);
                let keyboard_keys = self.keys.clone();
                card(ui,|ui|{
                    let ignored_count = self.s.ignored_keys.len();
                    ui.horizontal(|ui|{
                        ui.vertical(|ui|{
                            ui.label(RichText::new("Teclas ignoradas").size(15.0).strong());
                            ui.label(RichText::new(format!("{ignored_count} de {}",keyboard_keys.len())).size(11.0).color(self.palette().muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if ui.small_button("Limpiar").clicked(){self.s.ignored_keys.clear();}
                            if ui.small_button("Todas").clicked(){self.s.ignored_keys=keyboard_keys.iter().map(|k|k.label.clone()).collect();}
                        });
                    });
                    egui::CollapsingHeader::new("Distribución del teclado")
                        .default_open(false)
                        .show(ui,|ui|{
                        ui.label(RichText::new("Seleccioná las teclas que querés mantener apagadas. El diseño sigue la distribución física del teclado.").size(11.0).color(self.palette().muted));
                        ui.add_space(8.0);
                        let rows = [
                            (0.0, "F1–F12"),
                            (19.027, "Números"),
                            (35.398, "QWERTY"),
                            (52.212, "ASDF"),
                            (68.584, "ZXCV"),
                            (84.956, "Modificadoras y FN"),
                        ];
                        for (row_y, caption) in rows {
                            ui.label(RichText::new(caption).size(10.0).strong().color(self.palette().accent));
                            ui.add_space(3.0);
                            let mut row_keys: Vec<_> = keyboard_keys.iter()
                                .filter(|key| (key.y-row_y).abs() < 2.0)
                                .collect();
                            row_keys.sort_by(|a,b|a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
                            ui.horizontal_wrapped(|ui|{
                                for key in row_keys {
                                    let ignored=self.s.ignored_keys.iter().any(|label|label==&key.label);
                                    let width=match key.label.as_str(){
                                        "Backspace"|"CapsLock"|"Enter"|"LShift"|"RShift"|"Space" => 58.0,
                                        "FN"|"LCtrl"|"RCtrl"|"LWin"|"LAlt"|"RAlt" => 39.0,
                                        "Delete"|"Insert"|"PgUp"|"PgDn" => 43.0,
                                        _ => 31.0,
                                    };
                                    let fill=if ignored {Color32::from_rgb(91,43,45)} else {Color32::from_rgb(48,48,53)};
                                    let response=ui.add_sized([width,27.0],egui::Button::new(
                                        RichText::new(&key.label).size(10.0).strong()
                                    ).fill(fill).stroke(Stroke::new(1.0,if ignored {DANGER} else {self.palette().border})));
                                    if response.clicked(){
                                        if ignored {self.s.ignored_keys.retain(|label|label!=&key.label);}
                                        else if !self.s.ignored_keys.iter().any(|label|label==&key.label){self.s.ignored_keys.push(key.label.clone());}
                                    }
                                }
                            });
                            ui.add_space(5.0);
                        }
    
                        });
                    ui.label(RichText::new("Rojo oscuro: ignorada. Gris: activa.").size(10.0).color(self.palette().muted));
                });
                if self.pending&&!running {
                    ui.add_space(12.0);
                    ui.horizontal(|ui|{
                        ui.colored_label(Color32::from_rgb(238,184,99),"Quedó un modo en vivo sin cerrar.");
                        if ui.button("Restaurar configuración anterior").clicked(){let _=self.tx.send(Cmd::Recover);}
                    });
                }
                ui.add_space(10.0);
        ui.label(RichText::new("Usá el teclado por USB y cerrá la web de Redragon antes de iniciar. El audio se toma de la salida predeterminada de Windows.").small().color(self.palette().muted));
    }

    #[cfg(target_os = "windows")]
    fn process_tray(&mut self, ctx: &egui::Context) {
        // Crear el icono en el primer update, cuando el bucle nativo ya esta corriendo.
        if !self.tray_attempted {
            self.tray_attempted=true;
            if let Some(tx)=self.tray_tx.take() {
                match build_tray(ctx,tx) {
                    Ok((icon,window_item,live_item))=>{
                        self.tray_icon=Some(icon);
                        self.tray_window_item=Some(window_item);
                        self.tray_live_item=Some(live_item);
                    },
                    Err(e)=>session::log(&self.dir,&e),
                }
            }
        }
        while let Ok(action)=self.tray_rx.try_recv() {
            match action {
                TrayAction::Open=>{
                    self.window_hidden=false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::ToggleWindow=>{
                    self.window_hidden=!self.window_hidden;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(!self.window_hidden));
                    if !self.window_hidden { ctx.send_viewport_cmd(egui::ViewportCommand::Focus); }
                }
                TrayAction::ToggleLive=>{
                    let running=self.shared.lock().map(|s|s.running).unwrap_or(false);
                    let _=self.tx.send(if running {Cmd::Stop}else{Cmd::Start});
                }
                TrayAction::Quit=>{
                    self.exit_requested=true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if ctx.input(|i|i.viewport().close_requested()) {
            if !self.exit_requested && self.s.minimize_to_tray && self.tray_icon.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.window_hidden=true;
            } else { self.exit_requested=true; }
        }
        let running=self.shared.lock().map(|s|s.running).unwrap_or(false);
        if let Some(item)=&self.tray_window_item {
            item.set_text(if self.window_hidden {"Mostrar K673 en vivo"} else {"Ocultar ventana"});
        }
        if let Some(item)=&self.tray_live_item {
            item.set_text(if running {"Detener y restaurar teclado"} else {"Iniciar en el teclado"});
        }
        if self.window_hidden {ctx.request_repaint_after(Duration::from_secs(2));}
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    // eframe 0.34 ejecuta logic() aunque la ventana esté oculta. La bandeja se procesa aquí
    // para que los clics sigan llegando cuando no existe un pase visual.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "windows")]
        self.process_tray(ctx);
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx();
        while let Ok(message) = self.update_rx.try_recv() {
            self.update_busy = false;
            match message {
                UpdateMessage::Checked(Ok(update::CheckResult::Available(info))) => {
                    self.update_status = format!("Nueva versión disponible: {}", info.version);
                    self.update_available = Some(info);
                    self.update_downloaded = None;
                }
                UpdateMessage::Checked(Ok(update::CheckResult::UpToDate)) => {
                    self.update_status = format!("Ya tenés la última versión ({})", env!("CARGO_PKG_VERSION"));
                    self.update_available = None;
                    self.update_downloaded = None;
                }
                UpdateMessage::Checked(Ok(update::CheckResult::NoRelease)) => {
                    self.update_status = "Todavía no hay una versión publicada en GitHub Releases.".into();
                    self.update_available = None;
                    self.update_downloaded = None;
                }
                UpdateMessage::Checked(Err(error)) | UpdateMessage::Downloaded(Err(error)) => {
                    self.update_status = format!("No se pudo actualizar: {error}");
                    self.update_available = None;
                    self.update_downloaded = None;
                }
                UpdateMessage::Downloaded(Ok(path)) => {
                    self.update_status = "Descarga lista. Cerrá la app para aplicar la actualización.".into();
                    self.update_downloaded = Some(path);
                }
            }
        }
        // Ctrl + rueda cambia el zoom global de egui, incluidos texto, controles y paneles.
        #[cfg(target_os = "windows")]
        {
            let now = Instant::now();
            let startup_retry = now < self.glass_retry_until;
            let glass_mode = if self.s.glass_enabled { self.s.glass_mode.as_str() } else { "none" };
            let mode_code = match glass_mode {
                "acrylic" => 1u32,
                "blur" => 2u32,
                "mica" => 3u32,
                _ => 0u32,
            };
            let opacity = if mode_code == 1 || mode_code == 2 {
                self.s.glass_opacity.clamp(20, 90) as u8
            } else {
                0
            };
            let is_light = self.palette().light;
            let target_glass = (mode_code << 8) | opacity as u32 | ((is_light as u32) << 16);
            let settings_changed = self.glass_applied != target_glass;
            if (startup_retry || settings_changed) && now >= self.glass_next_attempt {
                if apply_window_backdrop(glass_mode, opacity, is_light) {
                    self.glass_applied = target_glass;
                }
                // Windows puede aceptar la política antes de que la ventana termine
                // de inicializar DWM. Reaplicarla brevemente evita arrancar sin blur.
                self.glass_next_attempt = now + Duration::from_millis(120);
            }
            if startup_retry || settings_changed {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
        let visual_key = format!("{}:{}", self.s.theme, self.s.glass_mode);
        if self.applied_theme != visual_key {
            configure_theme(ctx, &self.s.theme, &self.s.glass_mode);
            self.applied_theme = visual_key;
        }
        let animation_time = if self.s.reduce_animations { 0.0 } else { 0.28 };
        if (ctx.style().animation_time - animation_time).abs() > 0.001 {
            let mut style = (*ctx.style()).clone();
            style.animation_time = animation_time;
            ctx.set_style(style);
        }
        let zoom_delta = ctx.input(|input| input.zoom_delta());
        if zoom_delta.is_finite() && (zoom_delta - 1.0).abs() > 0.001 {
            let current = self.s.ui_scale as f32 / 100.0;
            self.s.ui_scale = ((current * zoom_delta).clamp(0.75, 1.50) * 100.0).round() as u32;
        }
        let target_zoom = self.s.ui_scale.clamp(75, 150) as f32 / 100.0;
        if !self.scale_dragging && (ctx.zoom_factor() - target_zoom).abs() > 0.005 {
            ctx.set_zoom_factor(target_zoom);
        }

        // El motor necesita una señal periódica, no una por cada repintado de egui.
        // Mientras Preferencias está abierta no hay vista previa que mantener activa.
        let preview_now = Instant::now();
        if !self.window_hidden && !self.settings_open
            && preview_now.duration_since(self.last_preview_ping) >= Duration::from_millis(250)
        {
            let _ = self.tx.send(Cmd::Ping);
            self.last_preview_ping = preview_now;
        }

        let (colors,status,running)={
            let sh=self.shared.lock().unwrap();
            (sh.colors.clone(),sh.status.clone(),sh.running)
        };
        if status!=self.last_status {
            self.pending=session::has_pending_base(&self.dir);
            self.last_status=status.clone();
        }
        let audio=self.presets.iter().any(|p|p.id==self.s.preset&&p.audio);
        let preset_name=self.presets.iter().find(|p|p.id==self.s.preset)
            .map(|p|p.name.replace(" (audio)","")).unwrap_or_else(||"Sin preset".into());
        // Navegación global. Estudio y Preferencias son pantallas distintas,
        // no paneles superpuestos sobre el contenido de trabajo.
        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(self.palette().sidebar)
                    .stroke(Stroke::new(1.0, self.palette().border))
                    .inner_margin(egui::Margin::symmetric(22, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("K673").size(20.0).strong().color(self.palette().text));
                            ui.label(RichText::new("STUDIO").size(9.0).strong().color(self.palette().muted));
                        });
                        ui.label(RichText::new("Control de iluminación").size(10.5).color(self.palette().muted));
                    });
                    ui.add_space(26.0);
                    ui.separator();
                    let nav_fill = self.palette().selected;
                    if ui.add(Button::new(RichText::new("Estudio").strong()).fill(if !self.settings_open { nav_fill } else { Color32::TRANSPARENT }).min_size(Vec2::new(86.0, 34.0))).clicked() {
                        self.settings_open = false;
                    }
                    if ui.add(Button::new("Preferencias").fill(if self.settings_open { nav_fill } else { Color32::TRANSPARENT }).min_size(Vec2::new(112.0, 34.0))).clicked() {
                        self.settings_open = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if running { "Detener y restaurar" } else { "Iniciar en el teclado" };
                        let fill = if running { DANGER } else { SUCCESS };
                        if ui.add(Button::new(RichText::new(label).strong().size(11.5)).fill(fill).stroke(Stroke::new(1.0, fill)).min_size(Vec2::new(178.0, 36.0))).clicked() {
                            let _ = self.tx.send(if running { Cmd::Stop } else { Cmd::Start });
                        }
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, if running { SUCCESS } else { self.palette().muted });
                        ui.label(RichText::new(if status.is_empty() { "Iniciando..." } else { &status }).size(10.5).color(self.palette().muted));
                    });
                });
            });

        // El estudio se divide en dos zonas persistentes: biblioteca a la izquierda
        // y escenario + controles a la derecha. La vista previa nunca comparte scroll
        // con la biblioteca ni desaparece al cambiar de preset.
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(self.palette().background).inner_margin(egui::Margin::symmetric(22, 16)))
            .show(ctx, |ui| {
                if self.settings_open {
                    ui.label(RichText::new("K673 STUDIO  /  APLICACIÓN").size(9.0).strong().color(self.palette().muted));
                    ui.add_space(5.0);
                    ui.heading(RichText::new("Preferencias").size(29.0).strong());
                    ui.label(RichText::new("Comportamiento, apariencia y mantenimiento de la aplicación.").size(12.0).color(self.palette().muted));
                    ui.add_space(16.0);
                    // El contenido usa todo el ancho disponible, sin una tarjeta angosta
                    // ni un max_width que deje la mayor parte de la ventana vacía.
                    egui::ScrollArea::vertical().id_salt("preferences_workspace").auto_shrink([false, false]).show(ui, |ui| {
                        self.app_settings_panel(ui, ctx, running);
                    });
                } else {
                    let workspace_height = ui.available_height();
                    // Reservar espacio para el encabezado y una parte útil de los controles.
                    // El máximo crece con la ventana en lugar de estar limitado a 290 px.
                    let max_preview_height = (workspace_height - 190.0).clamp(180.0, 520.0) as u32;
                    ui.horizontal(|ui| {
                        // Biblioteca independiente: cambiar de efecto no mueve el escenario.
                        ui.allocate_ui_with_layout(
                            Vec2::new(252.0, workspace_height),
                            Layout::top_down(Align::Min),
                            |library| {
                                library.label(RichText::new("BIBLIOTECA").size(9.0).strong().color(self.palette().muted));
                                library.add_space(8.0);
                                library.add_sized(
                                    [library.available_width(), 38.0],
                                    TextEdit::singleline(&mut self.preset_filter)
                                        .font(egui::FontId::proportional(14.0))
                                        .vertical_align(Align::Center)
                                        .margin(Vec2::new(12.0, 7.0))
                                        .hint_text("Buscar efectos"),
                                );
                                let query = self.preset_filter.trim().to_lowercase();
                                library.add_space(10.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("preset_library")
                                    .auto_shrink([false, false])
                                    .show(library, |library| {
                                    for (title, want_audio) in [("AUDIO", true), ("RGB", false)] {
                                        let matching: Vec<_> = self.presets.iter()
                                            .filter(|p| p.audio == want_audio && p.name.to_lowercase().contains(&query))
                                            .cloned().collect();
                                        library.horizontal(|ui| {
                                            ui.label(RichText::new(title).size(10.0).strong().color(self.palette().text));
                                            ui.label(RichText::new(format!("{:02}", matching.len())).size(9.0).color(self.palette().muted));
                                        });
                                        library.add_space(5.0);
                                        if matching.is_empty() {
                                            library.label(RichText::new("Sin resultados").size(10.0).color(self.palette().muted));
                                        } else {
                                            for p in matching {
                                                let selected = self.s.preset == p.id;
                                                let label = p.name.replace(" (audio)", "");
                                                // Realce interpolado al cambiar de preset, sin animar
                                                // el tamaño del panel ni provocar saltos en la biblioteca.
                                                let selection = library.ctx().animate_bool_with_time(
                                                    egui::Id::new(("preset-selection", p.id.clone())),
                                                    selected,
                                                    if self.s.reduce_animations { 0.0 } else { 0.18 },
                                                );
                                                let fill = Color32::from_rgb(
                                                    (29.0 + 24.0 * selection) as u8,
                                                    (29.0 + 24.0 * selection) as u8,
                                                    (33.0 + 26.0 * selection) as u8,
                                                );
                                                let stroke = Color32::from_gray((62.0 + 143.0 * selection) as u8);
                                                let response = library.add_sized(
                                                    [library.available_width(), 38.0],
                                                    Button::new(
                                                        RichText::new(label)
                                                            .size(11.5)
                                                            .strong()
                                                            .color(if selected { self.palette().text } else { self.palette().muted })
                                                    )
                                                    .fill(fill)
                                                    .stroke(Stroke::new(if selected { 1.4 } else { 0.7 }, stroke)),
                                                );
                                                if response.clicked() {
                                                    self.s.select_preset(&p.id);
                                                }
                                            }
                                        }
                                        library.add_space(13.0);
                                    }
                                });
                            },
                        );
                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(14.0);

                        let right_width = ui.available_width();
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_width, workspace_height),
                            Layout::top_down(Align::Min),
                            |stage| {
                                stage.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(if audio { "VISUALIZADOR DE AUDIO" } else { "EFECTO RGB" }).size(9.0).strong().color(self.palette().muted));
                                        ui.heading(RichText::new(&preset_name).size(24.0).strong());
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(if running { "EN EL TECLADO" } else { "VISTA PREVIA" })
                                            .size(9.0).strong().color(if running { SUCCESS } else { self.palette().muted }));
                                    });
                                });
                                stage.add_space(8.0);
                                stage.separator();
                                stage.add_space(8.0);
                                stage.horizontal(|ui| {
                                    ui.label(RichText::new("ESCENARIO").size(9.0).strong().color(self.palette().muted));
                                    ui.label(RichText::new("Vista del teclado en tiempo real").size(10.0).color(self.palette().muted));
                                });
                                stage.add_space(8.0);
                                let preview_height = self
                                    .preview_height_drag
                                    .unwrap_or(self.s.preview_height)
                                    .clamp(130, max_preview_height);
                                self.preview(stage, &colors, preview_height as f32);

                                // Separador arrastrable: subirlo da más espacio a los controles,
                                // bajarlo agranda el escenario. El ajuste queda guardado.
                                let splitter_width = stage.available_width();
                                let (splitter_rect, splitter_response) = stage.allocate_exact_size(
                                    Vec2::new(splitter_width, 28.0),
                                    Sense::click_and_drag(),
                                );
                                if splitter_response.drag_started() {
                                    self.preview_drag_origin = Some(self.s.preview_height);
                                    self.preview_height_drag = Some(self.s.preview_height);
                                }
                                if splitter_response.dragged() {
                                    let origin = self.preview_drag_origin.unwrap_or(self.s.preview_height);
                                    // drag_delta() solo informa el movimiento del frame actual.
                                    // total_drag_delta() conserva el desplazamiento completo desde
                                    // el inicio, que es lo necesario para calcular un tamaño absoluto.
                                    let total_y = splitter_response
                                        .total_drag_delta()
                                        .map(|delta| delta.y)
                                        .unwrap_or(0.0);
                                    self.preview_height_drag = Some(
                                        (origin as f32 + total_y)
                                            .round()
                                            .clamp(130.0, max_preview_height as f32) as u32,
                                    );
                                }
                                if splitter_response.drag_stopped() {
                                    if let Some(height) = self.preview_height_drag.take() {
                                        self.s.preview_height = height;
                                    }
                                    self.preview_drag_origin = None;
                                }
                                if splitter_response.double_clicked() {
                                    self.preview_height_drag = None;
                                    self.preview_drag_origin = None;
                                    self.s.preview_height = 210.min(max_preview_height).max(130);
                                }
                                let active = splitter_response.hovered() || splitter_response.dragged();
                                if active {
                                    stage.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                                }
                                let track = Rect::from_center_size(
                                    splitter_rect.center(),
                                    Vec2::new(72.0, 5.0),
                                );
                                stage.painter().rect_filled(
                                    track,
                                    2.5,
                                    if active { self.palette().accent } else { Color32::from_gray(78) },
                                );
                                splitter_response.on_hover_text(
                                    "Arrastrá para cambiar el tamaño. Doble clic para restablecer.",
                                );

                                // El panel de ajustes tiene su propio scroll, independiente
                                // de la biblioteca y del escenario.
                                egui::ScrollArea::vertical().id_salt("effect_controls").auto_shrink([false, false]).show(stage, |controls| {
                                    self.settings_panel(controls, audio);
                                });
                            },
                        );
                    });
                }
            });

        self.s.ui_scale = self.s.ui_scale.clamp(75, 150);
        self.s.sidebar_width = self.s.sidebar_width.clamp(160, 420);
        self.s.preview_height = self.s.preview_height.clamp(130, 520);

        self.s.sidebar_width = self.s.sidebar_width.clamp(160, 420);
        self.s.sync_active_preset();
        let target_zoom = self.s.ui_scale as f32 / 100.0;
        if !self.scale_dragging && (ctx.zoom_factor() - target_zoom).abs() > 0.005 {
            ctx.set_zoom_factor(target_zoom);
        }
        if self.s!=self.sent {
            let _=self.tx.send(Cmd::Settings(self.s.clone()));
            self.sent=self.s.clone();
        }
    }

    fn on_exit(&mut self,_gl:Option<&eframe::glow::Context>){
        let _=self.tx.send(Cmd::Quit);
        if let Some(h)=self.handle.take(){let _=h.join();}
    }
}

fn icon()->egui::IconData{
    let n=64usize;let mut px=vec![0u8;n*n*4];
    for y in 0..n{for x in 0..n{
        let dx=x as f32+0.5-31.5;let dy=y as f32+0.5-31.5;
        let radius=(dx*dx+dy*dy).sqrt();
        let hue=dy.atan2(dx)/(2.0*std::f32::consts::PI);
        let h=hue.rem_euclid(1.0)*6.0;
        let v=(1.0-(h.rem_euclid(2.0)-1.0).abs())*255.0;
        let rgb=match h as u32{
            0=>[255.0,v,0.0],1=>[v,255.0,0.0],2=>[0.0,255.0,v],
            3=>[0.0,v,255.0],4=>[v,0.0,255.0],_=>[255.0,0.0,v]
        };
        let ring=((1.0-(radius-22.0).abs()/5.0).clamp(0.0,1.0)*255.0) as u8;
        let core=((5.0-radius).clamp(0.0,1.0)*255.0) as u8;
        let (color,alpha)=if ring>0{([rgb[0] as u8,rgb[1] as u8,rgb[2] as u8],ring)}
            else if core>0{([245,239,226],core)}else{([0,0,0],0)};
        let i=(y*n+x)*4;px[i..i+4].copy_from_slice(&[color[0],color[1],color[2],alpha]);
    }}
    egui::IconData{rgba:px,width:n as u32,height:n as u32}
}

fn main()->eframe::Result{
    let Ok(_single)=TcpListener::bind("127.0.0.1:47673")else{return Ok(());};
    let dir=session::app_dir();let hook_dir=dir.clone();
    std::panic::set_hook(Box::new(move|i|session::log(&hook_dir,&format!("panic: {i}"))));
    let options=eframe::NativeOptions{
        viewport:egui::ViewportBuilder::default().with_inner_size([1160.0,760.0]).with_min_inner_size([900.0,620.0]).with_title("K673 en vivo").with_icon(icon()).with_transparent(true),
        ..Default::default()
    };
    let log_dir=dir.clone();
    let r=eframe::run_native("K673 en vivo",options,Box::new(move|cc|{
        App::new(cc,dir.clone()).map(|a|Box::new(a)as Box<dyn eframe::App>).map_err(|e|{
            session::log(&dir,&format!("no arrancó: {e}"));e.into()
        })
    }));
    if let Err(e)=&r{session::log(&log_dir,&format!("la ventana no pudo abrirse: {e}"));}
    r
}
