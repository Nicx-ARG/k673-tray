//! K673 en vivo: control, vista previa y visualizadores para el Redragon K673SP.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod engine;
mod hidio;
mod keymap;
mod proto;
mod preview_3d;
#[cfg(target_os = "windows")]
mod raw_input;
mod session;
mod update;

use eframe::egui::{self, Align, Button, Color32, Layout, Pos2, Rect, RichText, Sense, Slider, Stroke, StrokeKind, TextEdit, Vec2};
use engine::{Engine, KeyInfo, PresetInfo};
use session::{Cmd, Settings, Shared};
use std::{io::{Read, Write}, net::{TcpListener, TcpStream}, path::PathBuf, sync::{mpsc, Arc, Mutex}, thread::JoinHandle, time::{Duration, Instant}};

#[cfg(target_os = "windows")]
use tray_icon::{menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem}, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

// Los colores de interfaz viven en ThemePalette. La vista previa conserva
// los colores propios de cada efecto.
const DANGER: Color32 = Color32::from_rgb(177, 119, 96);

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
        "carbon-calido" | "cobre" | "calido" => make_palette(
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
        "carbon-calido" => "Carbón cálido",
        "cobre" => "Cobre",
        "calido" => "Cálido",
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
"square" => {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(184.0, 132.0), Sense::hover());
            let sv_rect = Rect::from_min_max(
                rect.left_top(),
                Pos2::new(rect.right() - 22.0, rect.bottom()),
            );
            let hue_rect = Rect::from_min_max(
                Pos2::new(rect.right() - 14.0, rect.top()),
                rect.right_bottom(),
            );
            let sv_response = ui.interact(
                sv_rect,
                ui.id().with("color-square-sv"),
                Sense::click_and_drag(),
            );
            let hue_response = ui.interact(
                hue_rect,
                ui.id().with("color-square-hue"),
                Sense::click_and_drag(),
            );

            let (mut hue, mut saturation, mut value) = rgb_hsv(*color);
            if hue_response.clicked() || hue_response.dragged() {
                if let Some(pointer) = hue_response.interact_pointer_pos() {
                    hue = (1.0 - (pointer.y - hue_rect.top()) / hue_rect.height()).clamp(0.0, 1.0);
                    *color = hsv_rgb(hue, saturation, value);
                }
            }
            if sv_response.clicked() || sv_response.dragged() {
                if let Some(pointer) = sv_response.interact_pointer_pos() {
                    saturation = ((pointer.x - sv_rect.left()) / sv_rect.width()).clamp(0.0, 1.0);
                    value = (1.0 - (pointer.y - sv_rect.top()) / sv_rect.height()).clamp(0.0, 1.0);
                    *color = hsv_rgb(hue, saturation, value);
                }
            }

            let painter = ui.painter_at(rect);
            let hue_rgb = hsv_rgb(hue, 1.0, 1.0);
            let mut mesh = egui::epaint::Mesh::default();
            mesh.vertices.push(egui::epaint::Vertex::untextured(sv_rect.left_top(), Color32::WHITE));
            mesh.vertices.push(egui::epaint::Vertex::untextured(sv_rect.right_top(), Color32::from_rgb(hue_rgb[0], hue_rgb[1], hue_rgb[2])));
            mesh.vertices.push(egui::epaint::Vertex::untextured(sv_rect.left_bottom(), Color32::BLACK));
            mesh.vertices.push(egui::epaint::Vertex::untextured(sv_rect.right_bottom(), Color32::BLACK));
            mesh.indices.extend_from_slice(&[0, 1, 2, 1, 3, 2]);
            painter.add(egui::Shape::mesh(mesh));
            painter.rect_stroke(sv_rect, 3.0, Stroke::new(1.0, Color32::from_gray(205)), StrokeKind::Inside);

            for segment in 0..48 {
                let y0 = hue_rect.top() + hue_rect.height() * segment as f32 / 48.0;
                let y1 = hue_rect.top() + hue_rect.height() * (segment + 1) as f32 / 48.0;
                let rgb = hsv_rgb(1.0 - segment as f32 / 48.0, 1.0, 1.0);
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(hue_rect.left(), y0), Pos2::new(hue_rect.right(), y1 + 0.5)),
                    1.0,
                    Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                );
            }
            painter.rect_stroke(hue_rect, 3.0, Stroke::new(1.0, Color32::from_gray(205)), StrokeKind::Inside);
            let marker = Pos2::new(
                sv_rect.left() + saturation * sv_rect.width(),
                sv_rect.top() + (1.0 - value) * sv_rect.height(),
            );
            painter.circle_filled(marker, 5.0, Color32::from_rgba_unmultiplied(0, 0, 0, 180));
            painter.circle_stroke(marker, 4.0, Stroke::new(1.5, Color32::WHITE));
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
    keymap_open: bool,
    selected_keymap_layer: usize,
    selected_keymap_entry: usize,
    keymap_draft_layer: Option<usize>,
    keymap_draft: Vec<crate::keymap::RawEntry>,
    keymap_undo: Vec<Vec<crate::keymap::RawEntry>>,
    keymap_redo: Vec<Vec<crate::keymap::RawEntry>>,
    keymap_original: Vec<crate::keymap::RawEntry>,
    keymap_saved: Vec<crate::keymap::RawEntry>,
    keymap_draft_status: String,
    scale_dragging: bool,
    preset_filter: String,
    preview_drag_origin: Option<u32>,
    preview_height_drag: Option<u32>,
    applied_theme: String,
    last_preview_ping: Instant,
    ipc_open_rx: mpsc::Receiver<()>,
    ui_perf_since: Instant,
    ui_perf_frames: u64,
    ui_perf_total_ns: u128,
    ui_perf_max_ns: u128,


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
    last_tray_window_hidden: Option<bool>,
    #[cfg(target_os = "windows")]
    last_tray_running: Option<bool>,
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
    fn ShowWindow(hwnd: *mut std::ffi::c_void, command: i32) -> i32;
    fn SetForegroundWindow(hwnd: *mut std::ffi::c_void) -> i32;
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
unsafe extern "system" fn find_app_window_any(hwnd: *mut std::ffi::c_void, data: isize) -> i32 {
    let search = &mut *(data as *mut WindowSearch);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == search.pid { search.hwnd = hwnd; 0 } else { 1 }
}

#[cfg(target_os = "windows")]
fn restore_native_window() -> bool {
    let mut search = WindowSearch { pid: unsafe { GetCurrentProcessId() }, hwnd: std::ptr::null_mut() };
    unsafe { EnumWindows(Some(find_app_window_any), &mut search as *mut _ as isize); }
    if search.hwnd.is_null() { return false; }
    unsafe {
        ShowWindow(search.hwnd, 9); // SW_RESTORE
        ShowWindow(search.hwnd, 5); // SW_SHOW
        SetForegroundWindow(search.hwnd);
    }
    true
}

#[cfg(target_os = "windows")]
fn set_accent_policy(hwnd: *mut std::ffi::c_void, policy: &mut AccentPolicy) -> bool {
    let mut data = WindowCompositionAttributeData {
        attribute: 19, // WCA_ACCENT_POLICY
        data: policy as *mut _ as *mut std::ffi::c_void,
        size: std::mem::size_of::<AccentPolicy>(),
    };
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
    style.spacing.item_spacing = Vec2::new(12.0, 9.0);
    style.spacing.button_padding = Vec2::new(11.0, 7.0);
    style.spacing.slider_width = 190.0;
    style.spacing.interact_size.y = 27.0;
    style.animation_time = 0.20;
    style.interaction.resize_grab_radius_side = 12.0;
    // Scrollbars sólidos reservan su propio espacio y nunca se dibujan encima
    // de los elementos de la biblioteca.
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(5);
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(5);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(5);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(5);
    ctx.set_style(style);
}

fn section_heading(ui: &mut egui::Ui, title: &str, palette: ThemePalette) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(12.5).strong().color(palette.text));
        ui.add_space(10.0);
        let (line, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 1.0),
            Sense::hover(),
        );
        ui.painter().line_segment(
            [line.left_center(), line.right_center()],
            Stroke::new(1.0, palette.border),
        );
    });
    ui.add_space(7.0);
}

fn mix_color(from: Color32, to: Color32, amount: f32) -> Color32 {
    let blend = |a: u8, b: u8| {
        (a as f32 + (b as f32 - a as f32) * amount.clamp(0.0, 1.0)).round() as u8
    };
    Color32::from_rgba_premultiplied(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
        blend(from.a(), to.a()),
    )
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // Superficies discretas: agrupan ajustes sin líneas que atraviesen toda la ventana.
    let surface = mix_color(ui.visuals().panel_fill, Color32::WHITE, 0.035);
    let outline = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
    egui::Frame::new()
        .fill(surface)
        .stroke(Stroke::new(1.0, outline))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14))
        .show(ui, add);
}

macro_rules! slider_row {
    ($ui:expr, $label:expr, $value:expr, $range:expr, $unit:expr, $palette:expr) => {{
        $ui.label($label);
        let palette = $palette;
        $ui.horizontal(|ui| {
            let value_width = 68.0;
            let slider_width = (ui.available_width() - value_width - 8.0).max(72.0);
            let response = ui.add_sized(
                [slider_width, 22.0],
                Slider::new($value, $range).show_value(false).trailing_fill(true),
            );
            ui.allocate_ui_with_layout(
                Vec2::new(value_width, 22.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(format!("{} {}", *$value, $unit))
                            .size(11.5)
                            .monospace()
                            .color(palette.text),
                    );
                },
            );
            response
        }).inner
    }};
}

fn segmented_control(
    ui: &mut egui::Ui,
    id_source: &str,
    first: &str,
    second: &str,
    selected_second: &mut bool,
    width: f32,
    palette: ThemePalette,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    if response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            *selected_second = pointer.x >= rect.center().x;
        }
    }

    let t = ui.ctx().animate_bool_with_time(
        egui::Id::new(("segmented-control", id_source)),
        *selected_second,
        0.18,
    );
    let inner = rect.shrink(3.0);
    let slot_width = inner.width() * 0.5;
    let indicator_x = egui::lerp(inner.left()..=inner.right() - slot_width, t);
    let indicator = Rect::from_min_size(
        Pos2::new(indicator_x, inner.top()),
        Vec2::new(slot_width, inner.height()),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 7.0, palette.card);
    painter.rect_stroke(rect, 7.0, Stroke::new(1.0, palette.border), StrokeKind::Inside);
    painter.rect_filled(indicator, 5.0, mix_color(palette.selected, palette.accent, 0.10));
    painter.text(
        Pos2::new(inner.left() + slot_width * 0.5, inner.center().y),
        egui::Align2::CENTER_CENTER,
        first,
        egui::FontId::proportional(11.5),
        if !*selected_second { palette.text } else { palette.muted },
    );
    painter.text(
        Pos2::new(inner.left() + slot_width * 1.5, inner.center().y),
        egui::Align2::CENTER_CENTER,
        second,
        egui::FontId::proportional(11.5),
        if *selected_second { palette.text } else { palette.muted },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}

fn preset_row(
    ui: &mut egui::Ui,
    label: &str,
    id: &str,
    selected: bool,
    reduce_animations: bool,
    palette: ThemePalette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 28.0),
        Sense::click(),
    );
    let t = ui.ctx().animate_bool_with_time(
        egui::Id::new(("preset-row", id)),
        selected,
        if reduce_animations { 0.0 } else { 0.16 },
    );
    let fill = if selected {
        mix_color(palette.card, palette.selected, t.max(0.85))
    } else if response.hovered() {
        mix_color(palette.card, palette.border, 0.22)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, fill);
    if selected {
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.left(), rect.top() + 5.0),
                Pos2::new(rect.left() + 2.5, rect.bottom() - 5.0),
            ),
            1.0,
            palette.accent,
        );
    }
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.5),
        if selected { palette.text } else { palette.muted },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_keymap_keyboard_canvas(
    ui: &mut egui::Ui,
    rect: Rect,
    keys: &[KeyInfo],
    selected_index: &mut usize,
    palette: ThemePalette,
) {
    let board_width = (rect.width() - 28.0).min((rect.height() - 28.0).max(60.0) * 2.615);
    let board_height = board_width / 2.615;
    let chassis = Rect::from_center_size(rect.center(), Vec2::new(board_width + 28.0, board_height + 28.0));
    let painter = ui.painter_at(rect);
    painter.rect_filled(chassis, 7.0, palette.sidebar);
    painter.rect_stroke(chassis, 7.0, Stroke::new(1.0, palette.border), StrokeKind::Inside);
    let board = chassis.shrink(14.0);
    painter.rect_filled(board, 4.0, palette.background);
    painter.rect_stroke(board, 4.0, Stroke::new(0.8, palette.border), StrokeKind::Inside);
    let key_area = board.shrink(3.0);

    for key in keys {
        let Some(matrix_index) = crate::keymap::physical_key_index(&key.label) else { continue };
        let min = Pos2::new(
            key_area.left() + key.x / 100.0 * key_area.width(),
            key_area.top() + key.y / 100.0 * key_area.height(),
        );
        let key_rect = Rect::from_min_size(min, Vec2::new(
            key.w / 100.0 * key_area.width(),
            key.h / 100.0 * key_area.height(),
        )).shrink(0.3);
        let selected = *selected_index == matrix_index;
        let fill = if selected { palette.selected } else { palette.card };
        let edge = if selected { palette.accent } else { palette.border };
        painter.rect_filled(key_rect, 3.0, fill);
        painter.rect_stroke(key_rect, 3.0, Stroke::new(if selected { 1.3 } else { 0.7 }, edge), StrokeKind::Inside);
        let font_size = (key_rect.height() * 0.42).clamp(6.5, 9.0);
        painter.text(
            key_rect.center(),
            egui::Align2::CENTER_CENTER,
            &key.label,
            egui::FontId::proportional(font_size),
            palette.text,
        );
        let response = ui.interact(
            key_rect,
            ui.id().with(("keymap-physical-key", key.label.as_str())),
            Sense::click(),
        ).on_hover_text(format!("{} · índice de matriz {}", key.label, matrix_index));
        if response.clicked() {
            *selected_index = matrix_index;
        }
    }
}


/// Editor semántico limitado a ramas EncodeKey cuya disposición de bytes
/// está confirmada. Las acciones desconocidas siguen editándose como bytes.
fn draw_key_action_editor(ui: &mut egui::Ui, entry: &mut crate::keymap::RawEntry, palette: ThemePalette) -> bool {
    use crate::keymap::KeyAction;
    let mut changed = false;
    let current = entry.decode_known();
    let mut kind = match current {
        KeyAction::HidKey { .. } => 0,
        KeyAction::Consumer { .. } => 1,
        KeyAction::Mouse { .. } => 2,
        KeyAction::Macro { .. } => 3,
        KeyAction::Fn => 4,
        KeyAction::Raw(_) => 5,
        KeyAction::Empty => 6,
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Tipo de acción").size(10.0).color(palette.muted));
        egui::ComboBox::from_id_salt("keymap_action_kind")
            .selected_text(["HID / tecla", "Consumer", "Mouse", "Macro", "Fn", "Sin decodificar", "Vacío"][kind])
            .show_ui(ui, |ui| {
                for (index, label) in ["HID / tecla", "Consumer", "Mouse", "Macro", "Fn", "Sin decodificar", "Vacío"].iter().enumerate() {
                    ui.selectable_value(&mut kind, index, *label);
                }
            });
    });
    let mut action = match (kind, current) {
        (0, KeyAction::HidKey { modifier, vk2, vk1 }) => KeyAction::HidKey { modifier, vk2, vk1 },
        (1, KeyAction::Consumer { usage }) => KeyAction::Consumer { usage },
        (2, KeyAction::Mouse { button, mode, parameter }) => KeyAction::Mouse { button, mode, parameter },
        (3, KeyAction::Macro { loop_mode, repeat, index }) => KeyAction::Macro { loop_mode, repeat, index },
        (4, KeyAction::Fn) => KeyAction::Fn,
        (5, KeyAction::Raw(bytes)) => KeyAction::Raw(bytes),
        (6, KeyAction::Empty) => KeyAction::Empty,
        (0, _) => KeyAction::HidKey { modifier: 0, vk2: 0, vk1: 0 },
        (1, _) => KeyAction::Consumer { usage: 0 },
        (2, _) => KeyAction::Mouse { button: 0, mode: 0, parameter: 0 },
        (3, _) => KeyAction::Macro { loop_mode: 0, repeat: 0, index: 0 },
        (4, _) => KeyAction::Fn,
        _ => KeyAction::Raw(entry.0),
    };
    match &mut action {
        KeyAction::Empty => {
            ui.label(RichText::new("Entrada sin asignación.").size(10.0).color(palette.muted));
        }
        KeyAction::HidKey { modifier, vk2, vk1 } => {
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [("Mod", modifier), ("VK2", vk2), ("VK1", vk1)] {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(label).size(9.0).color(palette.muted));
                        changed |= ui.add(egui::DragValue::new(value).range(0..=255).hexadecimal(2, false, true)).changed();
                    });
                }
            });
        }
        KeyAction::Consumer { usage } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Usage ID").size(10.0).color(palette.muted));
                changed |= ui.add(egui::DragValue::new(usage).range(0..=u16::MAX).hexadecimal(4, false, true)).changed();
            });
        }
        KeyAction::Mouse { button, mode, parameter } => {
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [("Botón", button), ("Modo", mode), ("Parámetro", parameter)] {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(label).size(9.0).color(palette.muted));
                        changed |= ui.add(egui::DragValue::new(value).range(0..=255).hexadecimal(2, false, true)).changed();
                    });
                }
            });
        }
        KeyAction::Macro { loop_mode, repeat, index } => {
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [("Loop", loop_mode), ("Repetir", repeat), ("Índice", index)] {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(label).size(9.0).color(palette.muted));
                        changed |= ui.add(egui::DragValue::new(value).range(0..=255).hexadecimal(2, false, true)).changed();
                    });
                }
            });
        }
        KeyAction::Fn => {
            ui.label(RichText::new("Función Fn, registro fijo 08 00 00 00.").size(10.0).color(palette.muted));
        }
        KeyAction::Raw(_) => {
            ui.label(RichText::new("Registro no interpretado. Editá los cuatro bytes en el panel hexadecimal.").size(10.0).color(palette.muted));
        }
    }
    if let Some(encoded) = action.encode_known() {
        if encoded != *entry {
            *entry = encoded;
            changed = true;
        }
    }
    changed
}

fn draw_keyboard_canvas(
    ui: &mut egui::Ui,
    rect: Rect,
    keys: &[KeyInfo],
    led_colors: Option<&[[u8; 3]]>,
    ignored_labels: &[String],
    ignored_keys: Option<&mut Vec<String>>,
    palette: ThemePalette,
    use_3d: bool,
    table: bool,
) {
    if use_3d && ignored_keys.is_none() {
        if let Some(colors) = led_colors {
            preview_3d::draw(ui, rect, keys, colors, table);
            return;
        }
    }
    let mut ignored_keys = ignored_keys;
    let board_width_limit = (rect.width() - 28.0).max(120.0);
    let board_height_limit = (rect.height() - 28.0).max(60.0);
    let board_width = board_width_limit.min(board_height_limit * 2.615);
    let board_height = board_width / 2.615;
    let chassis = Rect::from_center_size(
        rect.center(),
        Vec2::new(board_width + 28.0, board_height + 28.0),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(chassis, 7.0, Color32::from_rgb(24, 24, 27));
    painter.rect_stroke(
        chassis,
        7.0,
        Stroke::new(1.0, Color32::from_rgb(65, 63, 59)),
        StrokeKind::Inside,
    );

    let board = chassis.shrink(14.0);
    painter.rect_filled(board, 4.0, Color32::from_rgb(18, 19, 22));
    painter.rect_stroke(
        board,
        4.0,
        Stroke::new(0.8, Color32::from_rgb(43, 44, 48)),
        StrokeKind::Inside,
    );

    let key_area = board.shrink(3.0);
    let interactive = ignored_keys.is_some();
    for (index, key) in keys.iter().enumerate() {
        let (kx,ky,kw,kh)=match key.label.as_str() {
            "Enter" => (key.x,35.398,key.w,33.186),
            "\\" => (7.846,68.584,4.174,key.h),
            "LShift" => (key.x,key.y,7.346,key.h),
            _ => (key.x,key.y,key.w,key.h),
        };
        let min = Pos2::new(
            key_area.left() + kx / 100.0 * key_area.width(),
            key_area.top() + ky / 100.0 * key_area.height(),
        );
        let key_rect = Rect::from_min_size(
            min,
            Vec2::new(kw / 100.0 * key_area.width(),kh / 100.0 * key_area.height()),
        ).shrink(0.25);
        let iso_enter=key.label=="Enter";

        let is_ignored = ignored_labels.iter().any(|label| label == &key.label);
        let response = if interactive {
            Some(ui.interact(
                key_rect,
                ui.id().with(("ignored-key", key.label.as_str())),
                Sense::click(),
            ))
        } else {
            None
        };
        if response.as_ref().is_some_and(|response| response.hovered()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.as_ref().is_some_and(|response| response.clicked()) {
            if let Some(list) = ignored_keys.as_deref_mut() {
                if is_ignored {
                    list.retain(|label| label != &key.label);
                } else {
                    list.push(key.label.clone());
                }
            }
        }

        let rgb = led_colors
            .and_then(|colors| colors.get(index).copied())
            .unwrap_or([0, 0, 0]);
        let brightness = rgb[0].max(rgb[1]).max(rgb[2]) as f32 / 255.0;
        let led = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let base = Color32::from_rgb(20, 21, 24);

        if !interactive && brightness > 0.025 {
            let alpha = (18.0 + brightness * 34.0).round() as u8;
            painter.rect_filled(
                key_rect.expand(3.5),
                4.0,
                Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], alpha),
            );
        }

        let fill = if interactive {
            if is_ignored {
                mix_color(base, palette.selected, 0.78)
            } else {
                base
            }
        } else {
            mix_color(base, led, (brightness * 0.86).clamp(0.0, 0.86))
        };
        let edge = if is_ignored {
            if interactive { palette.accent } else { mix_color(palette.accent, base, 0.42) }
        } else if brightness > 0.08 {
            mix_color(Color32::from_rgb(58, 58, 62), led, 0.35)
        } else {
            Color32::from_rgb(53, 54, 58)
        };
        if iso_enter {
            let left=key_rect.left()+0.35;let right=key_rect.right()-0.35;
            let top=key_rect.top()+0.35;let bottom=key_rect.bottom()-0.35;
            let mid_x=left+key_rect.width()*0.38;let mid_y=top+key_rect.height()*0.5;
            // ES-ISO: tramo superior corto a la derecha y tramo inferior completo.
            painter.rect_filled(Rect::from_min_max(Pos2::new(mid_x,top),Pos2::new(right,mid_y)),0.0,fill);
            painter.rect_filled(Rect::from_min_max(Pos2::new(left,mid_y),Pos2::new(right,bottom)),0.0,fill);
            let outline=Stroke::new(if is_ignored && !interactive {1.1}else{0.8},edge);
            let corners=[
                (Pos2::new(mid_x,top),Pos2::new(right,top)),
                (Pos2::new(right,top),Pos2::new(right,bottom)),
                (Pos2::new(right,bottom),Pos2::new(left,bottom)),
                (Pos2::new(left,bottom),Pos2::new(left,mid_y)),
                (Pos2::new(left,mid_y),Pos2::new(mid_x,mid_y)),
                (Pos2::new(mid_x,mid_y),Pos2::new(mid_x,top))
            ];
            for (a,b) in corners { painter.line_segment([a,b],outline); }
            painter.line_segment([Pos2::new(left+2.0,top+1.0),Pos2::new(right-2.0,top+1.0)],
                Stroke::new(0.6,Color32::from_rgba_unmultiplied(255,255,255,20)));
        } else {
            painter.rect_filled(key_rect,3.0,fill);
            painter.line_segment(
                [key_rect.left_top()+Vec2::new(2.0,1.0),key_rect.right_top()+Vec2::new(-2.0,1.0)],
                Stroke::new(0.6,Color32::from_rgba_unmultiplied(255,255,255,20)),
            );
            painter.rect_stroke(key_rect,3.0,
                Stroke::new(if is_ignored && !interactive {1.1}else{0.8},edge),StrokeKind::Inside);
        }
        if is_ignored && !interactive {
            painter.circle_filled(
                key_rect.right_top() + Vec2::new(-3.0, 3.0),
                1.35,
                palette.accent,
            );
        }

        let display_label = match key.label.as_str() {
            "`" => "ºª",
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
            "PgUp" => "PU",
            "PgDn" => "PD",
            "[" => "^¨",
            "]" => "+*",
            "'" => "´¨",
            "\\" => "< >",
            "Space" => "Space",
            other => other,
        };
        if !display_label.is_empty() {
            let luminance =
                0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32;
            let ink = if interactive && is_ignored {
                palette.accent
            } else if interactive {
                Color32::from_gray(155)
            } else if brightness > 0.45 && luminance > 145.0 {
                Color32::from_gray(28)
            } else if brightness > 0.06 {
                Color32::from_gray(220)
            } else {
                Color32::from_gray(95)
            };
            let natural_size = (key_rect.height() * 0.38).clamp(7.0, 10.0);
            let width_fit = ((key_rect.width() - 6.0).max(7.0)
                / (display_label.chars().count().max(1) as f32 * 0.62))
                .clamp(7.0, 10.0);
            let label_size = natural_size.min(width_fit);
            let (label_pos,align)=if iso_enter {
                (Pos2::new(key_rect.left()+key_rect.width()*0.69,key_rect.top()+key_rect.height()*0.72),egui::Align2::CENTER_CENTER)
            } else {
                (key_rect.left_top()+Vec2::new(3.0,2.0),egui::Align2::LEFT_TOP)
            };
            painter.text(label_pos,align,display_label,egui::FontId::proportional(label_size),ink);
        }
    }
    // Perilla e indicadores del K673, visibles en la vista previa 2D.
    // No se dibujan en el editor interactivo para no tapar zonas clicables.
    if !interactive {
        let knob_center=Pos2::new(key_area.left()+key_area.width()*0.962,key_area.top()+key_area.height()*0.075);
        let knob_radius=(key_area.height()*0.052).clamp(4.0,9.0);
        painter.circle_filled(knob_center+Vec2::new(0.0,1.8),knob_radius+1.2,Color32::from_black_alpha(150));
        painter.circle_filled(knob_center,knob_radius,Color32::from_rgb(49,53,61));
        painter.circle_stroke(knob_center,knob_radius,Stroke::new(1.1,Color32::from_rgb(105,112,124)));
        painter.circle_filled(knob_center,knob_radius*0.66,Color32::from_rgb(31,35,42));
        painter.line_segment([
            knob_center+Vec2::new(-knob_radius*0.28,-knob_radius*0.48),
            knob_center+Vec2::new(knob_radius*0.18,-knob_radius*0.68)
        ],Stroke::new(1.2,Color32::from_rgb(174,181,191)));
        let indicator_x=key_area.left()+key_area.width()*0.928;
        for (i,label) in ["A","M","B"].iter().enumerate() {
            let center=Pos2::new(indicator_x,key_area.top()+key_area.height()*(0.285+i as f32*0.085));
            let color=match i {0=>Color32::from_rgb(205,78,67),1=>Color32::from_rgb(95,206,137),_=>Color32::from_rgb(92,177,224)};
            painter.circle_filled(center,2.0,color);
            painter.text(center-Vec2::new(0.0,5.0),egui::Align2::CENTER_BOTTOM,*label,
                egui::FontId::proportional(6.5),Color32::from_rgb(160,168,179));
        }
    }
}


fn chain_link_points(center: Pos2, half_length: f32, half_width: f32, angle: f32) -> Vec<Pos2> {
    let radius = half_width;
    let straight = (half_length - radius).max(0.5);
    let mut points = Vec::with_capacity(22);
    for step in 0..=10 {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * step as f32 / 10.0;
        points.push(Pos2::new(straight + radius * a.cos(), radius * a.sin()));
    }
    for step in 0..=10 {
        let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * step as f32 / 10.0;
        points.push(Pos2::new(-straight + radius * a.cos(), radius * a.sin()));
    }
    let (sin, cos) = angle.sin_cos();
    for point in &mut points {
        let x = point.x;
        let y = point.y;
        *point = Pos2::new(center.x + x * cos - y * sin, center.y + x * sin + y * cos);
    }
    points
}

fn link_control(ui: &mut egui::Ui, linked: bool, label: &str, palette: ThemePalette) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(142.0, 28.0), Sense::click());
    let id = ui.id().with(("link_chain", rect.min.x.to_bits(), rect.min.y.to_bits()));
    let joined = ui.ctx().animate_bool(id, linked);
    let color = if linked { palette.accent } else { palette.muted };
    let painter = ui.painter();
    let center = Pos2::new(rect.left() + 12.0, rect.center().y);
    let gap = egui::lerp(12.0..=4.5, joined);
    let angle = egui::lerp(0.08..=0.66, joined);
    let left = Pos2::new(center.x - gap * 0.5, center.y);
    let right = Pos2::new(center.x + gap * 0.5, center.y);
    let stroke = Stroke::new(1.8, color);
    painter.add(egui::Shape::line(chain_link_points(left, 7.0, 3.1, -angle), stroke));
    painter.add(egui::Shape::line(chain_link_points(right, 7.0, 3.1, angle), stroke));
    painter.text(
        Pos2::new(rect.left() + 31.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        color,
    );
    response.on_hover_text(if linked {
        "Desvincular para ajustar esta banda por separado."
    } else {
        "Vincular esta banda a la sensibilidad general."
    }).clicked()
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
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(true)
        .with_menu_on_right_click(true)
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
        let open = matches!(event, TrayIconEvent::DoubleClick { button: MouseButton::Left, .. });
        if open { let _ = action_tx.send(TrayAction::Open); }
        icon_ctx.request_repaint();
    }));
    Ok((tray, window_item, live_item))
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf, single_listener: TcpListener) -> Result<App, String> {
        configure_system_font(&cc.egui_ctx);
        let eng = Engine::new()?;
        let (presets, keys) = (eng.list().to_vec(), eng.keys().to_vec());
        drop(eng);
        let mut s = session::load_settings(&dir);
        if !s.glass_enabled { s.glass_mode = "none".into(); }
        if s.glass_mode == "none" { s.glass_enabled = false; }
        // La versión anterior guardaba "grafito" aunque el tema visible fuera carbón cálido.
        // Migrarlo conserva la apariencia actual y deja disponibles las variantes anteriores.
        if s.theme == "grafito" { s.theme = "carbon-calido".into(); }
        // La configuración anterior usaba 24 FPS por defecto. Llevar ese valor
        // predeterminado a 30 hace más fluidas la vista previa y las animaciones.
        if s.preview_fps == 24 { s.preview_fps = 30; }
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
        let (ipc_open_tx, ipc_open_rx) = mpsc::channel();
        let ipc_ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || {
            for incoming in single_listener.incoming() {
                let Ok(mut stream) = incoming else { continue; };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut request = [0u8; 5];
                if stream.read_exact(&mut request).is_ok() && &request == b"OPEN\n" {
                    let _ = ipc_open_tx.send(());
                    ipc_ctx.request_repaint();
                }
            }
        });
        let ctx = cc.egui_ctx.clone();
        let (d, sh) = (dir.clone(), shared.clone());
        let handle = std::thread::spawn(move || {
            session::run(rx, hidio::opener(), d, sh, Box::new(move || ctx.request_repaint()));
        });
        // Sincronizar el ajuste inicial con el worker, que carga su propia copia.
        let _ = tx.send(Cmd::Settings(s.clone()));
        let pending = session::has_pending_base(&dir);
        #[cfg(target_os = "windows")]
        let (tray_tx, tray_rx) = mpsc::channel();
        #[cfg(target_os = "windows")]
        let glass_start = Instant::now();
        let applied_theme = format!("{}:{}", s.theme, s.glass_mode);
        Ok(App {
            sent:s.clone(), s, shared, tx, handle:Some(handle), presets, keys, dir,
            pending, last_status:String::new(), window_hidden:false, settings_open:false, keymap_open:false, selected_keymap_layer:0, selected_keymap_entry:0, keymap_draft_layer:None, keymap_draft:Vec::new(), keymap_undo:Vec::new(), keymap_redo:Vec::new(), keymap_original:Vec::new(), keymap_saved:Vec::new(), keymap_draft_status:String::new(), scale_dragging:false, preset_filter:String::new(), preview_drag_origin:None, preview_height_drag:None, applied_theme, last_preview_ping:Instant::now(), ipc_open_rx,
            ui_perf_since:Instant::now(), ui_perf_frames:0, ui_perf_total_ns:0, ui_perf_max_ns:0,
            update_tx, update_rx, update_busy:false, update_status:String::new(),
            update_available:None, update_downloaded:None,
            #[cfg(target_os = "windows")] tray_icon:None,
            #[cfg(target_os = "windows")] tray_window_item:None,
            #[cfg(target_os = "windows")] tray_live_item:None,
            #[cfg(target_os = "windows")] tray_tx:Some(tray_tx),
            #[cfg(target_os = "windows")] tray_rx,
            #[cfg(target_os = "windows")] tray_attempted:false,
            #[cfg(target_os = "windows")] last_tray_window_hidden:None,
            #[cfg(target_os = "windows")] last_tray_running:None,
            #[cfg(target_os = "windows")] glass_applied:u32::MAX,
            #[cfg(target_os = "windows")] glass_retry_until:glass_start + Duration::from_millis(1600),
            #[cfg(target_os = "windows")] glass_next_attempt:glass_start,
            #[cfg(target_os = "windows")] exit_requested:false,
        })
    }

    fn palette(&self)->ThemePalette { palette_with_backdrop(&self.s.theme, &self.s.glass_mode) }

    fn sync_audio_sensitivity_links(&mut self) {
        if self.s.link_bass_sens { self.s.bass_sens = self.s.sens; }
        if self.s.link_treble_sens { self.s.treble_sens = self.s.sens; }
    }

    fn preview(&self, ui: &mut egui::Ui, colors: &[[u8; 3]], requested_height: f32) {
        let width = ui.available_width().min(1240.0);
        let height = requested_height.clamp(130.0, 520.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        // El lienzo es transparente. El chasis se calcula desde la proporción real
        // del teclado, no desde el ancho completo del panel.
        draw_keyboard_canvas(
            ui,
            rect,
            &self.keys,
            Some(colors),
            &self.s.ignored_keys,
            None,
            self.palette(),
            self.s.preview_3d,
            self.s.preview_table,
        );
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui, audio: bool) {
        let palette = self.palette();
        ui.columns(2, |columns| {
            let (left_column, right_column) = columns.split_at_mut(1);
            let controls = &mut left_column[0];
            let color_controls = &mut right_column[0];

            card(controls, |ui| {
                ui.label(RichText::new("Ajustes del efecto").size(15.0).strong().color(palette.text));
                let mut independent = self.s.per_preset;
                if ui.checkbox(&mut independent, "Guardar ajustes independientes por preset").changed() {
                    self.s.set_per_preset(independent);
                }
                ui.label(
                    RichText::new(if self.s.per_preset {
                        "Cada preset conserva sus propios valores."
                    } else {
                        "Todos los presets comparten estos valores."
                    })
                    .size(11.0)
                    .color(palette.muted),
                );

                ui.add_space(8.0);
                section_heading(ui, "Ritmo e iluminación", palette);
                egui::ComboBox::from_id_salt("fps")
                    .selected_text(format!("{} FPS", self.s.fps))
                    .show_ui(ui, |ui| {
                        for value in [8u32, 12, 15, 20, 30, 45, 60] {
                            ui.selectable_value(&mut self.s.fps, value, format!("{value} FPS"));
                        }
                    });
                slider_row!(ui, "Velocidad de animación", &mut self.s.speed, 25..=200, "%", palette);
                slider_row!(ui, "Brillo", &mut self.s.bright, 10..=100, "%", palette);
                slider_row!(ui, "Nivel de negro", &mut self.s.floor, 0..=40, "%", palette);

                if audio {
                    ui.add_space(8.0);
                    section_heading(ui, "Respuesta de audio", palette);
                    if slider_row!(ui, "Sensibilidad general", &mut self.s.sens, 50..=250, "%", palette).changed() {
                        self.sync_audio_sensitivity_links();
                    }

                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Graves").strong().color(palette.text));
                        if link_control(
                            ui,
                            self.s.link_bass_sens,
                            if self.s.link_bass_sens { "Vinculados" } else { "Independientes" },
                            palette,
                        ) {
                            self.s.link_bass_sens = !self.s.link_bass_sens;
                            if self.s.link_bass_sens {
                                self.s.bass_sens = self.s.sens;
                            }
                        }
                    });
                    ui.label(
                        RichText::new(if self.s.link_bass_sens {
                            "Siguen la sensibilidad general."
                        } else {
                            "Ajuste propio para golpes y frecuencias bajas."
                        })
                        .size(11.0)
                        .color(palette.muted),
                    );
                    ui.add_enabled_ui(!self.s.link_bass_sens, |ui| {
                        slider_row!(ui, "Sensibilidad de graves", &mut self.s.bass_sens, 50..=300, "%", palette);
                    });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Agudos").strong().color(palette.text));
                        if link_control(
                            ui,
                            self.s.link_treble_sens,
                            if self.s.link_treble_sens { "Vinculados" } else { "Independientes" },
                            palette,
                        ) {
                            self.s.link_treble_sens = !self.s.link_treble_sens;
                            if self.s.link_treble_sens {
                                self.s.treble_sens = self.s.sens;
                            }
                        }
                    });
                    ui.label(
                        RichText::new(if self.s.link_treble_sens {
                            "Siguen la sensibilidad general."
                        } else {
                            "Ajuste propio para frecuencias altas."
                        })
                        .size(11.0)
                        .color(palette.muted),
                    );
                    ui.add_enabled_ui(!self.s.link_treble_sens, |ui| {
                        slider_row!(ui, "Sensibilidad de agudos", &mut self.s.treble_sens, 50..=300, "%", palette);
                    });

                    ui.add_space(8.0);
                    section_heading(ui, "Al pulsar una tecla", palette);
                    ui.checkbox(
                        &mut self.s.shadow_keys,
                        "Atenuar teclas iluminadas al pulsarlas",
                    )
                    .on_hover_text("Reduce brevemente la luz de la tecla pulsada y luego la recupera.");
                    if self.s.shadow_keys {
                        slider_row!(ui, "Intensidad", &mut self.s.shadow_strength, 0..=100, "%", palette);
                        slider_row!(ui, "Duración de recuperación", &mut self.s.shadow_duration_ms, 80..=1500, "ms", palette);
                    }
                }

                let key_reactive = matches!(
                    self.s.preset.as_str(),
                    "onda-tecla" | "destello-tecla" | "rastro-teclas" | "halo-tecla" | "eco-tecla"
                );
                if key_reactive || (audio && self.s.shadow_keys) {
                    ui.add_space(8.0);
                    section_heading(ui, "Respuesta a pulsaciones", palette);
                    slider_row!(ui, "Retardo", &mut self.s.key_delay_ms, 0..=150, "ms", palette);
                    ui.label(
                        RichText::new("Tiempo entre la pulsación física y la reacción visual.")
                            .size(11.0)
                            .color(palette.muted),
                    );
                }
            });

            card(color_controls, |ui| {
                ui.label(RichText::new("Color").size(15.0).strong().color(palette.text));
                segmented_control(
                    ui,
                    "effect-color-mode",
                    "Original del preset",
                    "Un solo color",
                    &mut self.s.use_color,
                    278.0,
                    palette,
                );
                let color_reveal=ui.ctx().animate_bool(ui.id().with("color-mode-reveal"),self.s.use_color);
                if color_reveal>0.01 {
                    ui.set_opacity(color_reveal);
                    ui.add_space(8.0*color_reveal);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Selector").color(palette.muted));
                        egui::ComboBox::from_id_salt("color_picker_shape")
                            .selected_text(match self.s.color_picker_shape.as_str() {
                                "circle" => "Círculo",
                                "triangle" => "Triángulo",
                                _ => "Cuadrado",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.s.color_picker_shape, "square".into(), "Cuadrado");
                                ui.selectable_value(&mut self.s.color_picker_shape, "circle".into(), "Círculo");
                                ui.selectable_value(&mut self.s.color_picker_shape, "triangle".into(), "Triángulo");
                            });
                    });
                    ui.horizontal(|ui| {
                        color_picker_shape(ui, &mut self.s.color, &self.s.color_picker_shape);
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        for (name, color) in SWATCHES {
                            let swatch = Button::new("")
                                .fill(Color32::from_rgb(color[0], color[1], color[2]))
                                .min_size(Vec2::new(24.0, 24.0));
                            if ui.add(swatch).on_hover_text(name).clicked() {
                                self.s.color = color;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("+ Guardar color").clicked()
                            && !self.s.custom_colors.contains(&self.s.color)
                            && self.s.custom_colors.len() < 12
                        {
                            self.s.custom_colors.push(self.s.color);
                        }
                        for index in 0..self.s.custom_colors.len() {
                            let rgb = self.s.custom_colors[index];
                            let response = ui
                                .add(
                                    Button::new("")
                                        .fill(Color32::from_rgb(rgb[0], rgb[1], rgb[2]))
                                        .min_size(Vec2::new(24.0, 24.0)),
                                )
                                .on_hover_text("Clic para usar, clic derecho para quitar");
                            if response.clicked() {
                                self.s.color = rgb;
                            }
                            if response.secondary_clicked() {
                                self.s.custom_colors.remove(index);
                                break;
                            }
                        }
                    });
                }
            });
        });
    }

    fn keymap_panel(&mut self, ui: &mut egui::Ui, running: bool, keymap_layers: &[Option<Vec<u8>>]) {
        let keyboard_keys = self.keys.clone();
        let palette = self.palette();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            card(ui, |ui| {
                            ui.label(RichText::new("Editor de remapeo").size(18.0).strong().color(palette.text));
                            ui.label(RichText::new("Comprobar remapeo de teclas").size(13.0).strong().color(palette.text));
                            ui.label(RichText::new("Consulta las cuatro capas del firmware por USB (Base, Fn1, Fn2 y Tap). Es una prueba de lectura: no cambia ninguna tecla ni guarda nada en el teclado.").size(11.0).color(palette.muted));
                            let has_unsaved = self.keymap_draft.iter().zip(&self.keymap_saved)
                                .any(|(draft, saved)| draft != saved);
                            ui.add_space(6.0);
                            ui.add_enabled_ui(!running && !has_unsaved, |ui| {
                                if ui.button("Comprobar compatibilidad").clicked() {
                                    let _ = self.tx.send(Cmd::ProbeKeymap);
                                }
                            });
                            if running {
                                ui.label(RichText::new("Detené el modo en vivo para liberar la conexión USB.").size(10.5).color(palette.muted));
                            }
                            if has_unsaved {
                                ui.label(RichText::new("Guardá o descartá los cambios antes de volver a leer el teclado.").size(10.0).color(palette.muted));
                            }
                            let layer_names = ["Base", "Fn1", "Fn2", "Tap"];
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Matriz leída").size(12.0).strong().color(palette.text));
                                ui.add_enabled_ui(!has_unsaved, |ui| {
                                    egui::ComboBox::from_id_salt("keymap_inspector_layer")
                                        .selected_text(layer_names[self.selected_keymap_layer.min(3)])
                                        .show_ui(ui, |ui| {
                                            for (index, name) in layer_names.iter().enumerate() {
                                                ui.selectable_value(&mut self.selected_keymap_layer, index, *name);
                                            }
                                        });
                                });
                                if has_unsaved {
                                    ui.label(RichText::new("Guardá o descartá el borrador antes de cambiar de capa.").size(10.0).color(palette.muted));
                                }
                            });
                            if let Some(Some(bytes)) = keymap_layers.get(self.selected_keymap_layer) {
                                match crate::keymap::decode_matrix(bytes) {
                                    Ok(entries) => {
                                        if self.keymap_draft_layer != Some(self.selected_keymap_layer)
                                            || self.keymap_original != entries
                                        {
                                            self.keymap_original = entries.clone();
                                            let draft_path = self.dir.join(format!("keymap-layer-{}-draft.json", self.selected_keymap_layer));
                                            let saved_exists = draft_path.exists();
                                            let restored = std::fs::read(&draft_path)
                                                .ok()
                                                .and_then(|data| serde_json::from_slice::<crate::keymap::KeymapDraftFile>(&data).ok())
                                                .and_then(|draft| draft.validate(self.selected_keymap_layer, &entries).ok());
                                            let restored_valid = restored.is_some();
                                            let initial_draft = restored.unwrap_or_else(|| entries.clone());
                                            self.keymap_saved = initial_draft.clone();
                                            self.keymap_draft = initial_draft;
                                            self.keymap_undo.clear();
                                            self.keymap_redo.clear();
                                            self.keymap_draft_layer = Some(self.selected_keymap_layer);
                                            self.selected_keymap_entry = 0;
                                            self.keymap_draft_status = if saved_exists && restored_valid {
                                                format!("Borrador local restaurado: {}", draft_path.display())
                                            } else if saved_exists {
                                                "El archivo de borrador no pasó la validación, se usa la lectura del teclado.".into()
                                            } else {
                                                String::new()
                                            };
                                        }
                                        let empty = self.keymap_draft.iter().filter(|entry| entry.is_empty()).count();
                                        let changed = self.keymap_draft.iter().zip(&self.keymap_saved)
                                            .filter(|(draft, saved)| draft != saved).count();
                                        ui.label(RichText::new(format!(
                                            "{} registros · {} vacíos · {} modificados",
                                            self.keymap_draft.len(), empty, changed
                                        )).size(10.5).color(palette.muted));
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Entrada").size(11.0).strong().color(palette.text));
                                            let max_index = self.keymap_draft.len().saturating_sub(1);
                                            ui.add(egui::DragValue::new(&mut self.selected_keymap_entry).range(0..=max_index));
                                            ui.label(RichText::new(format!("/ {}", max_index)).size(10.5).color(palette.muted));
                                        });
                                        let before_edit = self.keymap_draft.clone();
                                        let mut entry_changed = false;
                                        if let Some(entry) = self.keymap_draft.get_mut(self.selected_keymap_entry) {
                                            entry_changed |= draw_key_action_editor(ui, entry, palette);
                                            ui.collapsing("Edición hexadecimal avanzada", |ui| {
                                                ui.horizontal_wrapped(|ui| {
                                                    for byte_index in 0..4 {
                                                        ui.vertical(|ui| {
                                                            ui.label(RichText::new(format!("Byte {}", byte_index)).size(9.5).color(palette.muted));
                                                            let response = ui.add(egui::DragValue::new(&mut entry.0[byte_index]).range(0..=255).hexadecimal(2, false, true));
                                                            entry_changed |= response.changed();
                                                        });
                                                    }
                                                });
                                            });
                                            ui.label(RichText::new(entry.decode_known().description()).size(10.0).color(palette.muted));
                                            if let Some(original) = self.keymap_original.get(self.selected_keymap_entry) {
                                                ui.label(RichText::new(format!(
                                                    "Original: {:02X} {:02X} {:02X} {:02X}",
                                                    original.0[0], original.0[1], original.0[2], original.0[3]
                                                )).size(10.0).monospace().color(palette.muted));
                                            }
                                        }
                                        if entry_changed {
                                            self.keymap_undo.push(before_edit);
                                            if self.keymap_undo.len() > 100 { self.keymap_undo.remove(0); }
                                            self.keymap_redo.clear();
                                        }
                                        ui.horizontal_wrapped(|ui| {
                                            if ui.add_enabled(!self.keymap_undo.is_empty(), Button::new("Deshacer")).clicked() {
                                                self.keymap_redo.push(self.keymap_draft.clone());
                                                if let Some(previous) = self.keymap_undo.pop() { self.keymap_draft = previous; }
                                            }
                                            if ui.add_enabled(!self.keymap_redo.is_empty(), Button::new("Rehacer")).clicked() {
                                                self.keymap_undo.push(self.keymap_draft.clone());
                                                if let Some(next) = self.keymap_redo.pop() { self.keymap_draft = next; }
                                            }
                                            if ui.add_enabled(changed > 0, Button::new("Descartar cambios")).clicked() {
                                                self.keymap_draft.clone_from(&self.keymap_saved);
                                                self.keymap_undo.clear();
                                                self.keymap_redo.clear();
                                                self.keymap_draft_status = "Borrador restaurado al último guardado.".into();
                                            }
                                            if ui.add_enabled(changed > 0, Button::new("Guardar borrador")).clicked() {
                                                let payload = crate::keymap::KeymapDraftFile::new(self.selected_keymap_layer, &self.keymap_draft, &self.keymap_original);
                                                let path = self.dir.join(format!("keymap-layer-{}-draft.json", self.selected_keymap_layer));
                                                match serde_json::to_vec_pretty(&payload)
                                                    .map_err(|error| error.to_string())
                                                    .and_then(|data| crate::session::atomic_write(&path, &data))
                                                {
                                                    Ok(()) => {
                                                        self.keymap_saved.clone_from(&self.keymap_draft);
                                                        self.keymap_draft_status = format!("Borrador guardado: {}", path.display());
                                                    },
                                                    Err(error) => self.keymap_draft_status = format!("No se pudo guardar: {error}"),
                                                }
                                            }
                                            if ui.button("Cargar borrador").clicked() {
                                                let path = self.dir.join(format!("keymap-layer-{}-draft.json", self.selected_keymap_layer));
                                                let loaded = std::fs::read(&path)
                                                    .map_err(|error| error.to_string())
                                                    .and_then(|data| serde_json::from_slice::<crate::keymap::KeymapDraftFile>(&data).map_err(|error| error.to_string()))
                                                    .and_then(|draft| draft.validate(self.selected_keymap_layer, &self.keymap_original));
                                                match loaded {
                                                    Ok(entries) => {
                                                        self.keymap_undo.push(self.keymap_draft.clone());
                                                        self.keymap_redo.clear();
                                                        self.keymap_draft = entries;
                                                        self.keymap_draft_status = format!("Borrador cargado: {}", path.display());
                                                    }
                                                    Err(error) => self.keymap_draft_status = format!("No se pudo cargar el borrador: {error}"),
                                                }
                                            }
                                        });
                                        if !self.keymap_draft_status.is_empty() {
                                            ui.label(RichText::new(&self.keymap_draft_status).size(10.0).color(palette.muted));
                                        }
                                        ui.separator();
                                        ui.label(RichText::new("Distribución física · seleccioná una tecla").size(10.5).strong().color(palette.text));
                                        let canvas_width = ui.available_width();
                                        let canvas_size = Vec2::new(canvas_width, canvas_width / 2.615 + 30.0);
                                        let (keyboard_rect, _) = ui.allocate_exact_size(canvas_size, Sense::hover());
                                        draw_keymap_keyboard_canvas(ui, keyboard_rect, &keyboard_keys, &mut self.selected_keymap_entry, palette);
                                        ui.horizontal_wrapped(|ui| {
                                            let selected = self.selected_keymap_entry == 90;
                                            if ui.selectable_label(selected, "Mute · índice 090").clicked() {
                                                self.selected_keymap_entry = 90;
                                            }
                                        });
                                        ui.separator();
                                        ui.label(RichText::new("Vista de matriz lógica · el índice no representa una posición física del teclado").size(9.5).color(palette.muted));
                                        egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, false]).show(ui, |ui| {
                                            egui::Grid::new("keymap_matrix_grid").spacing([3.0, 3.0]).num_columns(12).show(ui, |ui| {
                                                for (index, entry) in self.keymap_draft.iter().enumerate() {
                                                    let slot_label = crate::keymap::physical_key_short_label(index)
                                                        .map(str::to_owned)
                                                        .unwrap_or_else(|| format!("{:02X}", entry.0[0]));
                                                    let label = format!("{index:03}\n{slot_label}");
                                                    let mut cell = Button::new(RichText::new(label).monospace().size(9.5))
                                                        .min_size(Vec2::new(39.0, 32.0));
                                                    if self.selected_keymap_entry == index {
                                                        cell = cell.fill(palette.selected).stroke(Stroke::new(1.0, palette.accent));
                                                    }
                                                    if ui.add(cell).clicked() {
                                                        self.selected_keymap_entry = index;
                                                    }
                                                    if (index + 1) % 12 == 0 { ui.end_row(); }
                                                }
                                            });
                                        });
                                    }
                                    Err(error) => {
                                        ui.label(RichText::new(format!("No se puede mostrar la matriz: {error}")).color(palette.muted));
                                    }
                                }
                            } else {
                                ui.label(RichText::new("Todavía no hay datos. Ejecutá «Comprobar compatibilidad» para leer las matrices.").size(10.5).color(palette.muted));
                            }
                            ui.label(RichText::new("Editor de borradores en memoria. Los bytes se pueden inspeccionar y guardar como JSON local, pero nunca se escriben en el teclado.").size(10.5).color(palette.muted));
                        });
        });
    }

    fn app_settings_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, running: bool, keymap_layers: &[Option<Vec<u8>>]) {
        let content_width = ui.available_width().min(1060.0);
        let side_space = ((ui.available_width() - content_width) * 0.5).max(0.0);
        let keyboard_keys = self.keys.clone();
        let palette = self.palette();
        let content_height = ui.available_height();

        ui.horizontal(|row| {
            row.add_space(side_space);
            row.allocate_ui_with_layout(
                Vec2::new(content_width, content_height),
                Layout::top_down(Align::Min),
                |content| {
                    content.spacing_mut().item_spacing.x = 16.0;
                    content.columns(2, |columns| {
                        let (left_column, right_column) = columns.split_at_mut(1);
                        let appearance = &mut left_column[0];
                        let system = &mut right_column[0];

                        card(appearance, |ui| {
                            ui.label(RichText::new("Escala de interfaz").size(15.0).strong().color(palette.text));
                            ui.horizontal(|ui| {
                                let value_width = 54.0;
                                let reset_width = 78.0;
                                let slider_width = (ui.available_width() - value_width - reset_width - 18.0).max(80.0);
                                let scale_response = ui.add_sized(
                                    [slider_width, 22.0],
                                    Slider::new(&mut self.s.ui_scale, 75..=150)
                                        .show_value(false)
                                        .trailing_fill(true),
                                );
                                self.scale_dragging = scale_response.dragged();
                                ui.add_sized(
                                    [value_width, 22.0],
                                    egui::Label::new(
                                        RichText::new(format!("{} %", self.s.ui_scale))
                                            .size(11.5)
                                            .monospace()
                                            .color(palette.text),
                                    ),
                                );
                                if ui.add_sized([reset_width, 26.0], Button::new("Restablecer"))
                                    .on_hover_text("Volver al 100 %")
                                    .clicked()
                                {
                                    self.s.ui_scale = 100;
                                }
                            });
                            ui.label(
                                RichText::new("También podés mantener Ctrl y mover la rueda del mouse.")
                                    .size(11.0)
                                    .color(palette.muted),
                            );
                        });
                        appearance.add_space(10.0);

                        card(appearance, |ui| {
                            ui.label(RichText::new("Rendimiento y movimiento").size(15.0).strong().color(palette.text));
                            slider_row!(ui, "Frecuencia de la vista previa", &mut self.s.preview_fps, 8..=30, "FPS", palette);
                            ui.checkbox(&mut self.s.reduce_animations, "Reducir animaciones de la interfaz");
                            ui.label(
                                RichText::new("Reduce transiciones de la interfaz, sin alterar la frecuencia del modo en vivo.")
                                    .size(11.0)
                                    .color(palette.muted),
                            );
                        });
                        appearance.add_space(10.0);

                        card(appearance, |ui| {
                            ui.label(RichText::new("Vista previa del teclado").size(15.0).strong().color(palette.text));
                            ui.checkbox(&mut self.s.preview_3d, "Usar vista 3D");
                            ui.add_enabled_ui(self.s.preview_3d, |ui| {
                                ui.checkbox(&mut self.s.preview_table, "Mostrar una mesa debajo del teclado");
                            });
                            ui.label(RichText::new("La vista 2D clásica sigue disponible y no modifica los efectos RGB.").size(11.0).color(palette.muted));
                        });
                        appearance.add_space(10.0);

                        card(appearance, |ui| {
                            ui.label(RichText::new("Tema visual").size(15.0).strong().color(palette.text));
                            egui::ComboBox::from_id_salt("app_theme")
                                .width(240.0)
                                .height(250.0)
                                .selected_text(theme_label(&self.s.theme))
                                .show_ui(ui, |ui| {
                                    egui::ScrollArea::vertical().max_height(250.0).auto_shrink([false, false]).show(ui, |ui| {
                                        ui.label(RichText::new("OSCUROS").size(9.0).strong().color(palette.muted));
                                        ui.selectable_value(&mut self.s.theme, "carbon".into(), "Carbón");
                                        ui.selectable_value(&mut self.s.theme, "noche".into(), "Noche");
                                        ui.selectable_value(&mut self.s.theme, "obsidiana".into(), "Obsidiana");
                                        ui.selectable_value(&mut self.s.theme, "petroleo".into(), "Petróleo");
                                        ui.selectable_value(&mut self.s.theme, "bosque".into(), "Bosque");
                                        ui.selectable_value(&mut self.s.theme, "borgona".into(), "Borgoña");
                                        ui.selectable_value(&mut self.s.theme, "cobre".into(), "Cobre");
                                        ui.selectable_value(&mut self.s.theme, "pizarra".into(), "Pizarra");
                                        ui.selectable_value(&mut self.s.theme, "grafito".into(), "Grafito");
                                        ui.separator();
                                        ui.label(RichText::new("CLAROS").size(9.0).strong().color(palette.muted));
                                        ui.selectable_value(&mut self.s.theme, "papel".into(), "Papel");
                                        ui.selectable_value(&mut self.s.theme, "arena".into(), "Arena");
                                        ui.selectable_value(&mut self.s.theme, "salvia".into(), "Salvia");
                                        ui.selectable_value(&mut self.s.theme, "lavanda".into(), "Lavanda");
                                        ui.selectable_value(&mut self.s.theme, "rosa".into(), "Rosa antiguo");
                                        ui.selectable_value(&mut self.s.theme, "celadon".into(), "Celadón");
                                        ui.selectable_value(&mut self.s.theme, "hielo".into(), "Hielo");
                                        ui.selectable_value(&mut self.s.theme, "marfil".into(), "Marfil");
                                    });
                                });
                            ui.label(
                                RichText::new("La apariencia no altera los colores de los efectos.")
                                    .size(11.0)
                                    .color(palette.muted),
                            );
                        });
                        appearance.add_space(10.0);

                        system.add_space(10.0);

                        card(system, |ui| {
                            ui.label(RichText::new("Actualizaciones").size(15.0).strong().color(palette.text));
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("Versión {}", env!("CARGO_PKG_VERSION")))
                                        .size(11.0)
                                        .color(palette.muted),
                                );
                                if ui.add_enabled(
                                    !self.update_busy,
                                    Button::new(if self.update_busy { "Buscando..." } else { "Buscar actualizaciones" }),
                                ).clicked() {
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
                                ui.label(RichText::new(format!("Versión {} disponible", info.version)).color(palette.accent));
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
                                        }
                                        Err(error) => self.update_status = format!("No se pudo iniciar el instalador: {error}"),
                                    }
                                }
                            }
                            if !self.update_status.is_empty() {
                                ui.label(RichText::new(&self.update_status).size(11.0).color(palette.muted));
                            }
                        });
                        system.add_space(10.0);

                        card(system, |ui| {
                            ui.label(RichText::new("Comportamiento de la ventana").size(15.0).strong().color(palette.text));
                            #[cfg(target_os = "windows")]
                            let tray_available = self.tray_icon.is_some();
                            #[cfg(not(target_os = "windows"))]
                            let tray_available = false;
                            ui.add_enabled(
                                tray_available,
                                egui::Checkbox::new(
                                    &mut self.s.minimize_to_tray,
                                    "Al cerrar, mantener la aplicación en el área de notificación",
                                ),
                            );
                            let description = if tray_available {
                                "Clic izquierdo en el icono para abrir. Clic derecho para el menú."
                            } else {
                                "La integración con el área de notificación no está disponible en esta compilación."
                            };
                            ui.label(RichText::new(description).size(11.0).color(palette.muted));
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Usá el teclado por USB y cerrá la web de Redragon antes de iniciar. El audio se toma de la salida predeterminada de Windows.")
                                    .small()
                                    .color(palette.muted),
                            );
                        });
                        system.add_space(10.0);

                        system.add_space(10.0);

                        card(appearance, |ui| {
                            ui.label(RichText::new("Estilo de ventana").size(15.0).strong().color(palette.text));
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
                                    egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                                        ui.selectable_value(&mut self.s.glass_mode, "mica".into(), "Mica");
                                        ui.selectable_value(&mut self.s.glass_mode, "acrylic".into(), "Acrylic");
                                        ui.selectable_value(&mut self.s.glass_mode, "blur".into(), "Desenfoque");
                                        ui.selectable_value(&mut self.s.glass_mode, "none".into(), "Opaco");
                                    });
                                });
                            self.s.glass_enabled = self.s.glass_mode != "none";
                            let tint_enabled = self.s.glass_enabled && self.s.glass_mode != "mica";
                            ui.add_enabled(tint_enabled, Slider::new(&mut self.s.glass_opacity, 20..=90).suffix(" %").trailing_fill(true));
                            ui.label(
                                RichText::new(match self.s.glass_mode.as_str() {
                                    "mica" => "Material nativo de Windows 11 22H2. En Windows 10 se usa Acrylic como alternativa.",
                                    "blur" => "Desenfoque básico de Windows, sin el tinte de Acrylic.",
                                    "none" => "Fondo sólido, sin composición translúcida.",
                                    _ => "Acrylic combina desenfoque y tinte translúcido. La intensidad controla el tinte.",
                                })
                                .size(11.0)
                                .color(palette.muted),
                            );
                        });

                        system.add_space(10.0);

                        card(system, |ui| {
                            let ignored_count = self.s.ignored_keys.len();
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("Teclas ignoradas").size(15.0).strong().color(palette.text));
                                    ui.label(RichText::new(format!("{ignored_count} de {}", keyboard_keys.len())).size(11.0).color(palette.muted));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Limpiar").clicked() {
                                        self.s.ignored_keys.clear();
                                    }
                                    if ui.small_button("Todas").clicked() {
                                        self.s.ignored_keys = keyboard_keys.iter().map(|key| key.label.clone()).collect();
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Clic en una tecla para alternar si queda apagada.")
                                    .size(11.0)
                                    .color(palette.muted),
                            );
                            let (keyboard_rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 190.0),
                                Sense::hover(),
                            );
                            let ignored_snapshot = self.s.ignored_keys.clone();
                            draw_keyboard_canvas(
                                ui,
                                keyboard_rect,
                                &keyboard_keys,
                                None,
                                &ignored_snapshot,
                                Some(&mut self.s.ignored_keys),
                                palette,
                                false,
                                false,
                            );
                            ui.label(RichText::new("Resaltadas: ignoradas. Neutras: activas.").size(10.0).color(palette.muted));
                        });

                        if self.pending && !running {
                            system.add_space(10.0);
                            card(system, |ui| {
                                ui.horizontal(|ui| {
                                    ui.colored_label(Color32::from_rgb(238, 184, 99), "Quedó un modo en vivo sin cerrar.");
                                    if ui.button("Restaurar configuración anterior").clicked() {
                                        let _ = self.tx.send(Cmd::Recover);
                                    }
                                });
                            });
                        }

                    });
                },
            );
        });
    }

    #[cfg(target_os = "windows")]
    fn process_tray(&mut self, ctx: &egui::Context) {
        let mut open_requested = false;
        while self.ipc_open_rx.try_recv().is_ok() {
            open_requested = true;
        }
        if open_requested {
            self.window_hidden = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            #[cfg(target_os = "windows")]
            let _ = restore_native_window();
        }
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
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            #[cfg(target_os = "windows")]
            let _ = restore_native_window();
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
        if self.last_tray_window_hidden != Some(self.window_hidden) {
            if let Some(item) = &self.tray_window_item {
                item.set_text(if self.window_hidden { "Mostrar K673 en vivo" } else { "Ocultar ventana" });
            }
            self.last_tray_window_hidden = Some(self.window_hidden);
        }
        if self.last_tray_running != Some(running) {
            if let Some(item) = &self.tray_live_item {
                item.set_text(if running { "Detener y restaurar teclado" } else { "Iniciar en el teclado" });
            }
            self.last_tray_running = Some(running);
        }
        if self.window_hidden {ctx.request_repaint_after(Duration::from_secs(2));}
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.s.glass_enabled && self.s.glass_mode != "none" {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let bg = self.palette().background;
            [bg.r() as f32 / 255.0, bg.g() as f32 / 255.0, bg.b() as f32 / 255.0, 1.0]
        }
    }

    // eframe 0.34 ejecuta logic() aunque la ventana esté oculta. La bandeja se procesa aquí
    // para que los clics sigan llegando cuando no existe un pase visual.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        static FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        let first = FIRST.swap(false, std::sync::atomic::Ordering::Relaxed);
        if first { session::log(&self.dir, "trace: primer logic()"); }
        #[cfg(target_os = "windows")]
        self.process_tray(ctx);
        #[cfg(target_os = "windows")]
        if first { session::log(&self.dir, &format!("trace: bandeja creada = {}", self.tray_icon.is_some())); }
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ui_started = Instant::now();
        static UI_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if UI_START.swap(false, std::sync::atomic::Ordering::Relaxed) { session::log(&self.dir, "trace: primer ui() empieza"); }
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
                let applied = apply_window_backdrop(glass_mode, opacity, is_light);
                static BACKDROP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
                if BACKDROP.swap(false, std::sync::atomic::Ordering::Relaxed) { session::log(&self.dir, &format!("trace: primer intento de fondo translúcido ({glass_mode}) = {applied}")); }
                if applied { self.glass_applied = target_glass; }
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

        let (colors,status,running,keymap_layers)={
            let sh=self.shared.lock().unwrap();
            (sh.colors.clone(),sh.status.clone(),sh.running,sh.keymap_layers.clone())
        };
        if status!=self.last_status {
            self.pending=session::has_pending_base(&self.dir);
            self.last_status=status.clone();
        }
        let audio=self.presets.iter().any(|p|p.id==self.s.preset&&p.audio);
        let preset_name=self.presets.iter().find(|p|p.id==self.s.preset)
            .map(|p|p.name.replace(" (audio)","")).unwrap_or_else(||"Sin preset".into());
        // Navegación principal: marca, selector segmentado y estado compacto.
        let palette = self.palette();
        let status_lower = status.to_lowercase();
        let status_label = if status_lower.contains("reiniciando") || status_lower.contains("sin datos") {
            "Audio reiniciando"
        } else if status_lower.contains("error") || status_lower.contains("no se pudo") {
            "Audio con error"
        } else if running {
            "En teclado"
        } else if status_lower.contains("audio") {
            "Audio activo"
        } else {
            "Listo"
        };
        let status_color = if status_label == "Audio con error" {
            DANGER
        } else if running {
            palette.accent
        } else {
            palette.muted
        };
        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(palette.sidebar)
                    .stroke(Stroke::new(1.0, palette.border))
                    .inner_margin(egui::Margin::symmetric(22, 9)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("K673")
                            .size(20.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.add_space(18.0);
                    segmented_control(
                        ui,
                        "main-navigation",
                        "Estudio",
                        "Preferencias",
                        &mut self.settings_open,
                        202.0,
                        palette,
                    );
                    if ui.button("Remapeo de teclas").clicked() {
                        self.keymap_open = !self.keymap_open;
                        self.settings_open = false;
                    }
                    if self.settings_open { self.keymap_open = false; }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if running { "Detener y restaurar" } else { "Iniciar en el teclado" };
                        let fill = if running { palette.selected } else { palette.accent };
                        let text_color = if running { palette.text } else { Color32::from_rgb(30, 26, 21) };
                        let stroke = if running { palette.border } else { palette.accent };
                        if ui.add(
                            Button::new(RichText::new(label).strong().size(11.5).color(text_color))
                                .fill(fill)
                                .stroke(Stroke::new(1.0, stroke))
                                .min_size(Vec2::new(178.0, 34.0)),
                        ).clicked() {
                            let _ = self.tx.send(if running { Cmd::Stop } else { Cmd::Start });
                        }

                        let pill = egui::Frame::new()
                            .fill(palette.card)
                            .stroke(Stroke::new(1.0, palette.border))
                            .corner_radius(egui::CornerRadius::same(12))
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 3.5, status_color);
                                    ui.label(
                                        RichText::new(status_label)
                                            .size(10.5)
                                            .color(palette.text),
                                    );
                                });
                            });
                        pill.response.on_hover_text(if status.is_empty() { "Estado de la aplicación" } else { status.as_str() });
                    });
                });
            });

        // El estudio se divide en dos zonas persistentes: biblioteca a la izquierda
        // y escenario + controles a la derecha. La vista previa nunca comparte scroll
        // con la biblioteca ni desaparece al cambiar de preset.
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(self.palette().background).inner_margin(egui::Margin::symmetric(22, 16)))
            .show(ctx, |ui| {
                if self.keymap_open {
                    ui.heading(RichText::new("Remapeo de teclas").size(27.0).strong().color(self.palette().text));
                    ui.label(RichText::new("Editor de capas del firmware, separado de las preferencias generales.").size(12.0).color(self.palette().muted));
                    ui.add_space(12.0);
                    self.keymap_panel(ui, running, &keymap_layers);
                } else if self.settings_open {
                    ui.heading(RichText::new("Preferencias").size(27.0).strong().color(self.palette().text));
                    ui.label(RichText::new("Comportamiento, apariencia y mantenimiento de la aplicación.").size(12.0).color(self.palette().muted));
                    ui.add_space(16.0);
                    // El contenido usa todo el ancho disponible, sin una tarjeta angosta
                    // ni un max_width que deje la mayor parte de la ventana vacía.
                    egui::ScrollArea::vertical().id_salt("preferences_workspace").auto_shrink([false, false]).show(ui, |ui| {
                        ui.add_space(4.0);
                        self.app_settings_panel(ui, ctx, running, &keymap_layers);
                        ui.add_space(4.0);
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
                                library.label(RichText::new("Efectos").size(12.0).strong().color(self.palette().text));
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
                                        let matching: Vec<usize> = self.presets.iter().enumerate()
                                            .filter_map(|(index, p)| {
                                                (p.audio == want_audio && p.name.to_lowercase().contains(&query))
                                                    .then_some(index)
                                            })
                                            .collect();
                                        library.horizontal(|ui| {
                                            ui.label(RichText::new(title).size(10.5).strong().color(self.palette().muted));
                                            ui.label(RichText::new(format!("{:02}", matching.len())).size(9.0).color(self.palette().muted));
                                        });
                                        library.add_space(5.0);
                                        if matching.is_empty() {
                                            library.label(RichText::new("Sin resultados").size(10.0).color(self.palette().muted));
                                        } else {
                                            for preset_index in matching {
                                                let p = &self.presets[preset_index];
                                                let selected = self.s.preset == p.id;
                                                let label = p.name.strip_suffix(" (audio)").unwrap_or(&p.name);
                                                // La biblioteca trabaja con referencias, evita clonar
                                                // cada definición de preset en cada repintado.
                                                let palette = self.palette();
                                                let response = preset_row(
                                                    library,
                                                    label,
                                                    &p.id,
                                                    selected,
                                                    self.s.reduce_animations,
                                                    palette,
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
                                        ui.label(RichText::new(if audio { "Audio" } else { "RGB" }).size(10.0).strong().color(self.palette().muted));
                                        ui.heading(RichText::new(&preset_name).size(24.0).strong().color(self.palette().text));
                                    });
                                });
                                stage.add_space(8.0);
                                stage.separator();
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
                                    Vec2::new(splitter_width, 18.0),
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
                                    Vec2::new(46.0, 3.0),
                                );
                                stage.painter().rect_filled(
                                    track,
                                    1.5,
                                    if active { self.palette().accent } else { Color32::from_rgba_premultiplied(self.palette().border.r(), self.palette().border.g(), self.palette().border.b(), 150) },
                                );
                                splitter_response.on_hover_text(
                                    "Arrastrá para cambiar el tamaño. Doble clic para restablecer.",
                                );

                                // El panel de ajustes tiene su propio scroll, independiente
                                // de la biblioteca y del escenario.
                                egui::ScrollArea::vertical().id_salt("effect_controls").auto_shrink([false, false]).show(stage, |controls| {
                                    controls.add_space(4.0);
                                    self.settings_panel(controls, audio);
                                    controls.add_space(4.0);
                                });
                            },
                        );
                    });
                }
            });

        self.s.ui_scale = self.s.ui_scale.clamp(75, 150);
        self.s.preview_height = self.s.preview_height.clamp(130, 520);
        let target_zoom = self.s.ui_scale as f32 / 100.0;
        if !self.scale_dragging && (ctx.zoom_factor() - target_zoom).abs() > 0.005 {
            ctx.set_zoom_factor(target_zoom);
        }
        if self.s!=self.sent {
            self.s.sync_active_preset();
            let _=self.tx.send(Cmd::Settings(self.s.clone()));
            self.sent=self.s.clone();
        }

        static UI_END: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if UI_END.swap(false, std::sync::atomic::Ordering::Relaxed) { session::log(&self.dir, "trace: primer ui() terminó"); }
        let ui_ns = ui_started.elapsed().as_nanos();
        self.ui_perf_frames += 1;
        self.ui_perf_total_ns += ui_ns;
        self.ui_perf_max_ns = self.ui_perf_max_ns.max(ui_ns);
        let ui_now = Instant::now();
        if ui_now.duration_since(self.ui_perf_since) >= Duration::from_secs(5) && self.ui_perf_frames > 0 {
            let count = self.ui_perf_frames as f64;
            session::log(&self.dir, &format!(
                "Perf UI: {:.2} ms promedio, {:.2} ms máximo, {} repintados",
                self.ui_perf_total_ns as f64 / count / 1_000_000.0,
                self.ui_perf_max_ns as f64 / 1_000_000.0,
                self.ui_perf_frames
            ));
            self.ui_perf_since = ui_now;
            self.ui_perf_frames = 0;
            self.ui_perf_total_ns = 0;
            self.ui_perf_max_ns = 0;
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
    let single = match TcpListener::bind("127.0.0.1:47673") {
        Ok(listener) => listener,
        Err(_) => {
            session::log(&session::app_dir(), "trace: puerto 47673 ocupado, pido abrir la instancia viva y salgo");
            if let Ok(mut stream) = TcpStream::connect_timeout(
                &"127.0.0.1:47673".parse().unwrap(),
                Duration::from_millis(400),
            ) {
                let _ = stream.write_all(b"OPEN\n");
            }
            return Ok(());
        }
    };
    let dir=session::app_dir();let hook_dir=dir.clone();
    std::panic::set_hook(Box::new(move|i|session::log(&hook_dir,&format!("panic: {i}"))));
    let initial_settings = session::load_settings(&dir);
    let transparent = initial_settings.glass_enabled && initial_settings.glass_mode != "none";
    session::log(&dir, &format!("trace: main, transparent={transparent}, glass_mode={}", initial_settings.glass_mode));
    let options=eframe::NativeOptions{
        viewport:egui::ViewportBuilder::default().with_inner_size([1160.0,760.0]).with_min_inner_size([900.0,620.0]).with_title("K673 en vivo").with_icon(icon()).with_visible(true).with_transparent(transparent),
        ..Default::default()
    };
    let log_dir=dir.clone();
    let mut single_opt = Some(single);
    let r=eframe::run_native("K673 en vivo",options,Box::new(move|cc|{
        session::log(&dir,"trace: eframe llama al creador de App");
        let listener = single_opt.take().expect("eframe app creator called once");
        let result = App::new(cc,dir.clone(),listener);
        session::log(&dir, if result.is_ok() {"trace: App::new ok"} else {"trace: App::new fallo"});
        result.map(|a|Box::new(a)as Box<dyn eframe::App>).map_err(|e|{
            session::log(&dir,&format!("no arrancó: {e}"));e.into()
        })
    }));
    if let Err(e)=&r{session::log(&log_dir,&format!("la ventana no pudo abrirse: {e}"));}
    r
}