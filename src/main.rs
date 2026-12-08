//! K673 en vivo: control, vista previa y visualizadores para el Redragon K673SP.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod engine;
mod hidio;
mod proto;
mod session;
mod update;

use eframe::egui::{self, Align, Button, Color32, Layout, Pos2, Rect, RichText, Sense, Slider, Stroke, StrokeKind, Vec2};
use engine::{Engine, KeyInfo, PresetInfo};
use session::{Cmd, Settings, Shared};
use std::{net::TcpListener, path::PathBuf, sync::{mpsc, Arc, Mutex}, thread::JoinHandle, time::Duration};
#[cfg(target_os = "windows")]
use std::time::Instant;

#[cfg(target_os = "windows")]
use tray_icon::{menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem}, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const ACCENT: Color32 = Color32::from_rgb(204, 151, 112);
const TEXT: Color32 = Color32::from_rgb(242, 234, 221);
const MUTED: Color32 = Color32::from_rgb(177, 164, 147);
const BACKGROUND: Color32 = Color32::from_rgba_premultiplied(20, 17, 14, 174);
const SIDEBAR: Color32 = Color32::from_rgba_premultiplied(25, 22, 19, 214);
const CARD: Color32 = Color32::from_rgba_premultiplied(37, 31, 25, 224);
const BORDER: Color32 = Color32::from_rgb(83, 68, 54);
const SAGE: Color32 = Color32::from_rgb(157, 176, 145);
const SAGE_DARK: Color32 = Color32::from_rgb(42, 58, 45);
const TERRACOTTA_DARK: Color32 = Color32::from_rgb(72, 48, 39);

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
fn apply_acrylic_backdrop(opacity: u8) -> bool {
    let mut search = WindowSearch { pid: unsafe { GetCurrentProcessId() }, hwnd: std::ptr::null_mut() };
    unsafe { EnumWindows(Some(find_app_window), &mut search as *mut _ as isize); }
    if search.hwnd.is_null() { return false; }

    // Windows 10 Acrylic blur. The alpha controls the dark tint, not the blur radius.
    let alpha = ((opacity as u32 * 255) / 100).min(255);
    let mut policy = AccentPolicy {
        accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
        accent_flags: 0,
        gradient_color: (alpha << 24) | (20 << 16) | (22 << 8) | 24,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttributeData {
        attribute: 19, // WCA_ACCENT_POLICY
        data: &mut policy as *mut _ as *mut std::ffi::c_void,
        size: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe {
        let user32_name: Vec<u16> = "user32.dll".encode_utf16().chain(Some(0)).collect();
        let module = GetModuleHandleW(user32_name.as_ptr());
        if module.is_null() { return false; }
        let symbol = GetProcAddress(module, b"SetWindowCompositionAttribute\0".as_ptr());
        if symbol.is_null() { return false; }
        let set_attribute: unsafe extern "system" fn(*mut std::ffi::c_void, *mut WindowCompositionAttributeData) -> i32 =
            std::mem::transmute(symbol);
        set_attribute(search.hwnd, &mut data) != 0
    }
}

fn configure_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(MUTED);
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = Color32::from_rgb(17, 15, 13);
    visuals.faint_bg_color = Color32::from_rgb(43, 36, 29);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.selection.bg_fill = TERRACOTTA_DARK;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(43, 36, 29);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(60, 49, 39);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.bg_fill = Color32::from_rgb(76, 56, 41);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.slider_trailing_fill = true;
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(13.0, 12.0);
    style.spacing.button_padding = Vec2::new(12.0, 8.0);
    style.spacing.slider_width = 190.0;
    style.animation_time = 0.28;
    style.interaction.resize_grab_radius_side = 12.0;
    style.spacing.scroll.bar_inner_margin = 15.0;
    style.visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(9);
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(9);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(9);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(9);
    ctx.set_style(style);
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(18)
        .show(ui, add);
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
        configure_theme(&cc.egui_ctx);
        let eng = Engine::new()?;
        let (presets, keys) = (eng.list().to_vec(), eng.keys().to_vec());
        drop(eng);
        let mut s = session::load_settings(&dir);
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
        Ok(App {
            sent:s.clone(), s, shared, tx, handle:Some(handle), presets, keys, dir,
            pending, last_status:String::new(), window_hidden:false, settings_open:false, scale_dragging:false,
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

    fn preview(&self, ui: &mut egui::Ui, colors: &[[u8;3]]) {
        let w=ui.available_width().min(1240.0);
        let (rect,_)=ui.allocate_exact_size(Vec2::new(w,w/2.615),Sense::hover());
        let painter=ui.painter_at(rect);
        painter.rect_filled(rect,7.0,Color32::from_rgb(16,17,16));
        painter.rect_stroke(rect,7.0,Stroke::new(1.0,Color32::from_rgb(48,45,40)),StrokeKind::Inside);
        // Un margen pequeño evita recortar las teclas exteriores sin exagerar la separación.
        let board=rect.shrink(5.5);
        for (i,k) in self.keys.iter().enumerate() {
            let min=Pos2::new(board.left()+k.x/100.0*board.width(),board.top()+k.y/100.0*board.height());
            let kr=Rect::from_min_size(min,Vec2::new(k.w/100.0*board.width(),k.h/100.0*board.height())).shrink(0.3);
            let c=colors.get(i).copied().unwrap_or([0,0,0]);
            let key_color=Color32::from_rgb(c[0],c[1],c[2]);
            painter.rect_filled(kr,2.0,key_color);
            let edge=if c[0].max(c[1]).max(c[2])>80 {Color32::from_gray(55)} else {Color32::from_gray(38)};
            painter.rect_stroke(kr,2.0,Stroke::new(0.8,edge),StrokeKind::Inside);
            let lum=0.299*c[0] as f32+0.587*c[1] as f32+0.114*c[2] as f32;
            let ink=if lum>140.0 {Color32::from_gray(20)} else {Color32::from_gray(165)};
            painter.text(kr.center(),egui::Align2::CENTER_CENTER,&k.label,
                egui::FontId::proportional((kr.width()*0.37).clamp(7.5,14.0)),ink);
        }
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, audio: bool, running: bool) {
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
                    ).size(11.0).color(MUTED));
                    ui.add_space(8.0);
                    let compact = ui.available_width() < 390.0;
                    if compact {
                        let width=ui.available_width();
                        ui.label("Cuadros por segundo");
                        egui::ComboBox::from_id_salt("fps").selected_text(format!("{} FPS",self.s.fps)).width(width).show_ui(ui,|ui|{
                            for v in [8u32,12,15,20,30,45,60] {ui.selectable_value(&mut self.s.fps,v,format!("{v} FPS"));}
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
                            ui.add_sized([width,20.0],Slider::new(&mut self.s.sens,50..=250).suffix(" %").trailing_fill(true));
                            ui.add_space(7.0);
                            ui.label("Respuesta de graves").on_hover_text("Ganancia independiente para los golpes de baja frecuencia.");
                            ui.add_sized([width,20.0],Slider::new(&mut self.s.bass_sens,50..=300).suffix(" %").trailing_fill(true));
                        }
                    } else {
                        egui::Grid::new("opts").num_columns(2).spacing([18.0,10.0]).show(ui,|ui|{
                            ui.label("Cuadros por segundo");
                            egui::ComboBox::from_id_salt("fps").selected_text(format!("{} FPS",self.s.fps)).show_ui(ui,|ui|{
                                for v in [8u32,12,15,20,30,45,60] {ui.selectable_value(&mut self.s.fps,v,format!("{v} FPS"));}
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
                                ui.add(Slider::new(&mut self.s.sens,50..=250).suffix(" %").trailing_fill(true));
                                ui.end_row();
                                ui.label("Respuesta de graves").on_hover_text("Ganancia independiente para los golpes de baja frecuencia.");
                                ui.add(Slider::new(&mut self.s.bass_sens,50..=300).suffix(" %").trailing_fill(true));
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
                        ui.horizontal_wrapped(|ui|{
                            ui.color_edit_button_srgb(&mut self.s.color);
                            for (name,c) in SWATCHES {
                                let b=Button::new("").fill(Color32::from_rgb(c[0],c[1],c[2])).min_size(Vec2::new(23.0,23.0));
                                if ui.add(b).on_hover_text(name).clicked(){self.s.color=c;}
                            }
                        });
                    }
                });

    }

    fn app_settings_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, running: bool) {
        ui.label(RichText::new("CONFIGURACIÓN").size(10.0).strong().color(ACCENT));
        ui.heading("Preferencias de la aplicación");
        ui.label(RichText::new("Ajustes generales, apariencia y comportamiento.").size(12.0).color(MUTED));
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
                    ui.label(RichText::new("También podés mantener Ctrl y mover la rueda del mouse.").size(11.0).color(MUTED));
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Fondo de vidrio").size(15.0).strong());
                    ui.add(Slider::new(&mut self.s.glass_opacity, 45..=90).suffix(" %").trailing_fill(true));
                    ui.label(RichText::new("Ajusta la intensidad del tinte translúcido. El desenfoque lo aplica Windows.").size(11.0).color(MUTED));
                });
                ui.add_space(12.0);
                card(ui,|ui|{
                    ui.label(RichText::new("Actualizaciones").size(15.0).strong());
                    ui.horizontal(|ui|{
                        ui.label(RichText::new(format!("Versión instalada: {}", env!("CARGO_PKG_VERSION"))).size(11.0).color(MUTED));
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
                        ui.label(RichText::new(format!("Versión {} disponible", info.version)).color(ACCENT));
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
                        ui.label(RichText::new(&self.update_status).size(11.0).color(MUTED));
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
                    ui.label(RichText::new(description).size(11.0).color(MUTED));
                });
                ui.add_space(12.0);
                let keyboard_keys = self.keys.clone();
                card(ui,|ui|{
                    let ignored_count = self.s.ignored_keys.len();
                    ui.horizontal(|ui|{
                        ui.vertical(|ui|{
                            ui.label(RichText::new("Teclas ignoradas").size(15.0).strong());
                            ui.label(RichText::new(format!("{ignored_count} de {}",keyboard_keys.len())).size(11.0).color(MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if ui.small_button("Limpiar").clicked(){self.s.ignored_keys.clear();}
                            if ui.small_button("Todas").clicked(){self.s.ignored_keys=keyboard_keys.iter().map(|k|k.label.clone()).collect();}
                        });
                    });
                    egui::CollapsingHeader::new("Distribución del teclado")
                        .default_open(false)
                        .show(ui,|ui|{
                        ui.label(RichText::new("Seleccioná las teclas que querés mantener apagadas. El diseño sigue la distribución física del teclado.").size(11.0).color(MUTED));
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
                            ui.label(RichText::new(caption).size(10.0).strong().color(ACCENT));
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
                                    let fill=if ignored {Color32::from_rgb(112,67,56)} else {Color32::from_rgb(48,50,50)};
                                    let response=ui.add_sized([width,27.0],egui::Button::new(
                                        RichText::new(&key.label).size(10.0).strong()
                                    ).fill(fill).stroke(Stroke::new(1.0,if ignored {ACCENT} else {BORDER})));
                                    if response.clicked(){
                                        if ignored {self.s.ignored_keys.retain(|label|label!=&key.label);}
                                        else if !self.s.ignored_keys.iter().any(|label|label==&key.label){self.s.ignored_keys.push(key.label.clone());}
                                    }
                                }
                            });
                            ui.add_space(5.0);
                        }
    
                        });
                    ui.label(RichText::new("Marrón: ignorada. Gris: activa.").size(10.0).color(MUTED));
                });
                if self.pending&&!running {
                    ui.add_space(12.0);
                    ui.horizontal(|ui|{
                        ui.colored_label(Color32::from_rgb(238,184,99),"Quedó un modo en vivo sin cerrar.");
                        if ui.button("Restaurar configuración anterior").clicked(){let _=self.tx.send(Cmd::Recover);}
                    });
                }
                ui.add_space(10.0);
        ui.label(RichText::new("Usá el teclado por USB y cerrá la web de Redragon antes de iniciar. El audio se toma de la salida predeterminada de Windows.").small().color(MUTED));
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
            let settings_changed = self.glass_applied != self.s.glass_opacity;
            if (startup_retry || settings_changed) && now >= self.glass_next_attempt {
                if apply_acrylic_backdrop(self.s.glass_opacity.clamp(45, 90) as u8) {
                    self.glass_applied = self.s.glass_opacity;
                }
                // Windows puede aceptar la política antes de que la ventana termine
                // de inicializar DWM. Reaplicarla brevemente evita arrancar sin blur.
                self.glass_next_attempt = now + Duration::from_millis(120);
            }
            if startup_retry || settings_changed {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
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

        if !self.window_hidden {let _=self.tx.send(Cmd::Ping);}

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
        let status_color=if running {ACCENT}
            else if status.to_lowercase().contains("error")||status.to_lowercase().contains("no se pudo") {
                Color32::from_rgb(230,112,119)
            } else {MUTED};

        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(SIDEBAR)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(egui::Margin::symmetric(20, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            Button::new(RichText::new("☰").size(17.0))
                                .fill(CARD)
                                .min_size(Vec2::splat(36.0)),
                        )
                        .on_hover_text(if self.s.sidebar_open {
                            "Ocultar biblioteca"
                        } else {
                            "Mostrar biblioteca"
                        })
                        .clicked()
                    {
                        self.s.sidebar_open = !self.s.sidebar_open;
                    }

                    ui.add_space(3.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("K673").size(21.0).strong().color(TEXT));
                            ui.label(RichText::new("STUDIO").size(9.0).strong().color(ACCENT));
                        });
                        ui.label(
                            RichText::new("Control de iluminación")
                                .size(11.0)
                                .color(MUTED),
                        );
                    });

                    ui.add_space(18.0);
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                    let status_color = if running { SAGE } else { MUTED };
                    ui.painter().circle_filled(dot.center(), 4.0, status_color);
                    ui.label(
                        RichText::new(if status.is_empty() {
                            "Iniciando..."
                        } else {
                            &status
                        })
                        .size(11.0)
                        .color(MUTED),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new("⚙")
                                    .fill(if self.settings_open { TERRACOTTA_DARK } else { CARD })
                                    .min_size(Vec2::splat(36.0)),
                            )
                            .on_hover_text("Configuración")
                            .clicked()
                        {
                            self.settings_open = !self.settings_open;
                        }

                        let label = if running {
                            "Detener y restaurar"
                        } else {
                            "Iniciar en el teclado"
                        };
                        let fill = if running { TERRACOTTA_DARK } else { SAGE_DARK };
                        if ui
                            .add(
                                Button::new(RichText::new(label).strong().size(12.0))
                                    .fill(fill)
                                    .min_size(Vec2::new(188.0, 36.0)),
                            )
                            .clicked()
                        {
                            let _ = self.tx.send(if running { Cmd::Stop } else { Cmd::Start });
                        }
                    });
                });
            });

        let wide_layout = ctx.input(|i| i.screen_rect().width() >= 1280.0);
        if wide_layout && !self.settings_open {
            egui::SidePanel::right("effect_settings")
                .resizable(true)
                .default_width(340.0)
                .width_range(285.0..=430.0)
                .frame(egui::Frame::new().fill(SIDEBAR).stroke(Stroke::new(1.0, BORDER)).inner_margin(egui::Margin::same(14)))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.settings_panel(ui, ctx, audio, running));
                });
        }

        let fade = ctx.animate_bool(
            egui::Id::new("sidebar_content_opacity"),
            self.s.sidebar_open,
        );
        // El panel y su contenido se mueven como una sola pieza. El contenido conserva
        // su ancho completo durante la transición, así no reacomoda ni recorta textos
        // por cambios de layout mientras el panel se pliega.
        let sidebar_response = egui::SidePanel::left("presets")
            .resizable(true)
            .show_separator_line(false)
            .default_width(self.s.sidebar_width as f32)
            .width_range(160.0..=420.0)
            .frame(
                egui::Frame::new()
                    .fill(SIDEBAR)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show_animated(ctx, self.s.sidebar_open, |ui| {
                let progress = fade.clamp(0.0, 1.0);
                let eased = progress * progress * (3.0 - 2.0 * progress);
                let inner_rect = ui.max_rect();
                let panel_clip = ui.clip_rect();
                let content_width = (self.s.sidebar_width as f32 - 28.0).max(132.0);
                let slide = (1.0 - eased) * (content_width + 22.0);
                let content_rect = Rect::from_min_size(
                    Pos2::new(inner_rect.left() - slide, inner_rect.top()),
                    Vec2::new(content_width, inner_rect.height()),
                );

                let mut content = ui.new_child(egui::UiBuilder::new().max_rect(content_rect));
                content.set_clip_rect(panel_clip);
                content.set_opacity(eased);
                content.take_available_width();

                content.label(
                    RichText::new("BIBLIOTECA")
                        .size(10.0)
                        .strong()
                        .color(ACCENT),
                );
                content.add_space(5.0);
                content.heading(RichText::new("Efectos").size(22.0));
                content.label(
                    RichText::new(format!("{} presets disponibles", self.presets.len()))
                        .size(11.0)
                        .color(MUTED),
                );
                content.add_space(20.0);

                for (title, want_audio) in [
                    ("REACTIVOS AL AUDIO", true),
                    ("EFECTOS RGB", false),
                ] {
                    let count = self.presets.iter().filter(|p| p.audio == want_audio).count();
                    content.horizontal(|ui| {
                        ui.label(
                            RichText::new(title)
                                .size(9.0)
                                .strong()
                                .color(MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{count:02}"))
                                    .size(9.0)
                                    .color(ACCENT),
                            );
                        });
                    });
                    content.add_space(7.0);

                    for p in self.presets.iter().filter(|p| p.audio == want_audio) {
                        let label = p.name.replace(" (audio)", "");
                        let selected = self.s.preset == p.id;
                        let text_color = if selected { TEXT } else { MUTED };
                        let fill = if selected {
                            TERRACOTTA_DARK
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if selected {
                            Stroke::new(1.0, Color32::from_rgb(112, 78, 58))
                        } else {
                            Stroke::new(1.0, Color32::TRANSPARENT)
                        };
                        let response = content.add_sized(
                            [content.available_width(), 32.0],
                            Button::new(
                                RichText::new(label)
                                    .size(12.5)
                                    .color(text_color),
                            )
                            .fill(fill)
                            .stroke(stroke),
                        );
                        if response.clicked() {
                            self.s.select_preset(&p.id);
                        }
                    }
                    content.add_space(17.0);
                }

                content.add_space(4.0);
                content.separator();
                content.add_space(12.0);
                content.label(
                    RichText::new("REDRAGON K673SP")
                        .size(9.0)
                        .strong()
                        .color(ACCENT),
                );
                content.label(
                    RichText::new("Conexión por cable USB")
                        .size(11.0)
                        .color(MUTED),
                );
            });

        if self.s.sidebar_open && fade >= 0.99 {
            if let Some(panel) = sidebar_response {
                let width = panel.response.rect.width();
                // Guardar el ancho solo cuando el panel ya terminó de abrirse.
                if (160.0..=420.0).contains(&width) {
                    self.s.sidebar_width = width.round() as u32;
                }
            }
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(22, 20)),
            )
            .show(ctx, |ui| {
                if self.settings_open {
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| self.app_settings_panel(ui, ctx, running));
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("ESTUDIO / ILUMINACIÓN")
                                        .size(9.0)
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.add_space(2.0);
                                ui.heading(RichText::new(&preset_name).size(28.0));
                                ui.label(
                                    RichText::new(if audio {
                                        "Respuesta visual en tiempo real al sonido"
                                    } else {
                                        "Animación y color para tu teclado"
                                    })
                                    .size(12.0)
                                    .color(MUTED),
                                );
                            });

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (state, state_color, state_fill) = if running {
                                    ("EN EL TECLADO", SAGE, SAGE_DARK)
                                } else {
                                    ("VISTA PREVIA", MUTED, CARD)
                                };
                                egui::Frame::new()
                                    .fill(state_fill)
                                    .stroke(Stroke::new(1.0, BORDER))
                                    .corner_radius(egui::CornerRadius::same(20))
                                    .inner_margin(egui::Margin::symmetric(12, 7))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(state)
                                                .size(9.0)
                                                .strong()
                                                .color(state_color),
                                        );
                                    });
                            });
                        });

                        ui.add_space(18.0);
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("VISTA DEL TECLADO")
                                            .size(9.0)
                                            .strong()
                                            .color(ACCENT),
                                    );
                                    ui.label(
                                        RichText::new("Distribución K673SP")
                                            .size(15.0)
                                            .strong()
                                            .color(TEXT),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new("81 TECLAS")
                                            .size(9.0)
                                            .strong()
                                            .color(MUTED),
                                    );
                                });
                            });

                            ui.add_space(13.0);
                            self.preview(ui, &colors);
                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(10.0);

                            ui.horizontal_wrapped(|ui| {
                                let (label, color) = if running {
                                    ("ILUMINACIÓN ACTIVA", SAGE)
                                } else {
                                    ("SOLO VISTA PREVIA", MUTED)
                                };
                                ui.label(
                                    RichText::new(label)
                                        .size(9.0)
                                        .strong()
                                        .color(color),
                                );
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(format!("{} FPS", self.s.fps))
                                        .size(10.0)
                                        .color(MUTED),
                                );
                                if !self.s.ignored_keys.is_empty() {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} teclas excluidas",
                                            self.s.ignored_keys.len()
                                        ))
                                        .size(10.0)
                                        .color(MUTED),
                                    );
                                }
                                if audio {
                                    ui.label(
                                        RichText::new("REACTIVO AL AUDIO")
                                            .size(9.0)
                                            .strong()
                                            .color(ACCENT),
                                    );
                                }
                            });
                        });

                        ui.add_space(17.0);
                        if !wide_layout {
                            self.settings_panel(ui, ctx, audio, running);
                        }
                    });
                }
            });

        self.s.ui_scale = self.s.ui_scale.clamp(75, 150);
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
