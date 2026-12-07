//! K673 en vivo: presets propios y reactivos al audio para el Redragon K673SP, con vista previa.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod engine;
mod hidio;
mod proto;
mod session;

use eframe::egui::{self, Align, Button, Color32, Layout, Pos2, Rect, RichText, Sense, Slider, Stroke, StrokeKind, Vec2};
use engine::{Engine, KeyInfo, PresetInfo};
use session::{Cmd, Settings, Shared};
use std::{
    net::TcpListener,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    thread::JoinHandle,
};

const SWATCHES: [(&str, [u8; 3]); 10] = [
    ("Blanco", [255, 255, 255]),
    ("Blanco calido", [255, 214, 170]),
    ("Rojo", [255, 0, 0]),
    ("Naranja", [255, 100, 0]),
    ("Amarillo", [255, 220, 0]),
    ("Verde", [0, 255, 40]),
    ("Cian", [0, 230, 255]),
    ("Azul", [0, 60, 255]),
    ("Violeta", [150, 0, 255]),
    ("Rosa", [255, 40, 150]),
];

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
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf) -> Result<App, String> {
        let eng = Engine::new()?;
        let (presets, keys) = (eng.list().to_vec(), eng.keys().to_vec());
        drop(eng);
        let mut s = session::load_settings(&dir);
        if !presets.iter().any(|p| p.id == s.preset) {
            s.preset = Settings::default().preset;
        }
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, rx) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        let (d, sh) = (dir.clone(), shared.clone());
        let handle = std::thread::spawn(move || session::run(rx, hidio::opener(), d, sh, Box::new(move || ctx.request_repaint())));
        let pending = session::has_pending_base(&dir);
        Ok(App { sent: s.clone(), s, shared, tx, handle: Some(handle), presets, keys, dir, pending, last_status: String::new() })
    }

    fn preview(&self, ui: &mut egui::Ui, colors: &[[u8; 3]]) {
        let w = ui.available_width().min(940.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w / 2.615), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8.0, Color32::from_rgb(16, 18, 24));
        for (i, k) in self.keys.iter().enumerate() {
            let min = Pos2::new(rect.left() + k.x / 100.0 * rect.width(), rect.top() + k.y / 100.0 * rect.height());
            let kr = Rect::from_min_size(min, Vec2::new(k.w / 100.0 * rect.width(), k.h / 100.0 * rect.height())).shrink(1.5);
            let c = colors.get(i).copied().unwrap_or([0, 0, 0]);
            p.rect_filled(kr, 3.0, Color32::from_rgb(c[0], c[1], c[2]));
            p.rect_stroke(kr, 3.0, Stroke::new(1.0_f32, Color32::from_gray(46)), StrokeKind::Inside);
            let lum = 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
            let ink = if lum > 140.0 { Color32::from_gray(20) } else { Color32::from_gray(150) };
            p.text(kr.center(), egui::Align2::CENTER_CENTER, &k.label, egui::FontId::proportional((kr.width() * 0.34).clamp(7.0, 13.0)), ink);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if !ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            let _ = self.tx.send(Cmd::Ping);  // la vista previa solo se calcula si la ventana se ve
        }
        let (colors, status, running) = {
            let sh = self.shared.lock().unwrap();
            (sh.colors.clone(), sh.status.clone(), sh.running)
        };
        if status != self.last_status {
            self.pending = session::has_pending_base(&self.dir);
            self.last_status = status.clone();
        }
        let audio = self.presets.iter().any(|p| p.id == self.s.preset && p.audio);

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("K673 en vivo");
                ui.separator();
                ui.label(if status.is_empty() { "Iniciando..." } else { &status });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if running { "Detener y restaurar" } else { "Iniciar en el teclado" };
                    if ui.add(Button::new(RichText::new(label).strong()).min_size(Vec2::new(190.0, 30.0))).clicked() {
                        let _ = self.tx.send(if running { Cmd::Stop } else { Cmd::Start });
                    }
                });
            });
            ui.add_space(6.0);
        });
        egui::SidePanel::left("presets").default_width(230.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                for (title, want_audio) in [("Propios", false), ("Reactivos al audio", true)] {
                    ui.label(RichText::new(title).strong());
                    for p in self.presets.iter().filter(|p| p.audio == want_audio) {
                        ui.selectable_value(&mut self.s.preset, p.id.clone(), p.name.replace(" (audio)", ""));
                    }
                    ui.add_space(10.0);
                }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            self.preview(ui, &colors);
            ui.add_space(12.0);
            egui::Grid::new("opts").num_columns(2).spacing([14.0, 9.0]).show(ui, |ui| {
                ui.label("Cuadros por segundo");
                egui::ComboBox::from_id_salt("fps").selected_text(self.s.fps.to_string()).show_ui(ui, |ui| {
                    for v in [8u32, 12, 15, 20, 30, 45, 60] {
                        ui.selectable_value(&mut self.s.fps, v, v.to_string());
                    }
                });
                ui.end_row();
                ui.label("Velocidad del efecto").on_hover_text("Cambia el ritmo de la animacion, no los cuadros por segundo ni la deteccion del audio.");
                ui.add(Slider::new(&mut self.s.speed, 25..=200).suffix(" %"));
                ui.end_row();
                ui.label("Brillo");
                ui.add(Slider::new(&mut self.s.bright, 10..=100).suffix(" %"));
                ui.end_row();
                ui.label("Nivel de negro").on_hover_text("Apaga del todo los colores muy tenues. Subilo si queda un fondo de color.");
                ui.add(Slider::new(&mut self.s.floor, 0..=40).suffix(" %"));
                ui.end_row();
                if audio {
                    ui.label("Sensibilidad del audio");
                    ui.add(Slider::new(&mut self.s.sens, 50..=250).suffix(" %"));
                    ui.end_row();
                }
                ui.label("Color");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.s.use_color, false, "Original del preset");
                    ui.radio_value(&mut self.s.use_color, true, "Un solo color");
                });
                ui.end_row();
                if self.s.use_color {
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgb(&mut self.s.color);
                        for (name, c) in SWATCHES {
                            let b = Button::new("").fill(Color32::from_rgb(c[0], c[1], c[2])).min_size(Vec2::new(22.0, 22.0));
                            if ui.add(b).on_hover_text(name).clicked() {
                                self.s.color = c;
                            }
                        }
                    });
                    ui.end_row();
                }
            });
            if self.pending && !running {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(230, 180, 80), "Quedo un modo en vivo sin cerrar.");
                    if ui.button("Restaurar configuracion anterior").clicked() {
                        let _ = self.tx.send(Cmd::Recover);
                    }
                });
            }
            ui.add_space(12.0);
            ui.label(RichText::new("Con el teclado por cable USB y la pagina web cerrada. El audio es lo que suena por la salida predeterminada. Podes minimizar la ventana: el efecto sigue.").weak().small());
        });
        if self.s != self.sent {
            let _ = self.tx.send(Cmd::Settings(self.s.clone()));
            self.sent = self.s.clone();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.tx.send(Cmd::Quit);  // restaura la configuracion del teclado antes de cerrar
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn icon() -> egui::IconData {
    let n = 32usize;
    let mut px = vec![0u8; n * n * 4];
    let ch = |h: f32, k: f32| (((h * 6.0 + k) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            if (8.0..=15.0).contains(&(dx * dx + dy * dy).sqrt()) {
                let h = (dy.atan2(dx) / std::f32::consts::TAU + 0.5) % 1.0;
                let i = (y * n + x) * 4;
                px[i..i + 4].copy_from_slice(&[(ch(h, 0.0) * 255.0) as u8, (ch(h, 4.0) * 255.0) as u8, (ch(h, 2.0) * 255.0) as u8, 255]);
            }
        }
    }
    egui::IconData { rgba: px, width: n as u32, height: n as u32 }
}

fn main() -> eframe::Result {
    let Ok(_single) = TcpListener::bind("127.0.0.1:47673") else { return Ok(()) };  // ya hay una instancia abierta
    let dir = session::app_dir();
    let hook_dir = dir.clone();
    std::panic::set_hook(Box::new(move |i| session::log(&hook_dir, &format!("panic: {i}"))));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1040.0, 620.0]).with_min_inner_size([800.0, 520.0]).with_title("K673 en vivo").with_icon(icon()),
        ..Default::default()
    };
    let log_dir = dir.clone();
    let r = eframe::run_native(
        "K673 en vivo",
        options,
        Box::new(move |cc| {
            App::new(cc, dir.clone()).map(|a| Box::new(a) as Box<dyn eframe::App>).map_err(|e| {
                session::log(&dir, &format!("no arranco: {e}"));
                e.into()
            })
        }),
    );
    if let Err(e) = &r {
        session::log(&log_dir, &format!("la ventana no pudo abrirse: {e}"));  // por ejemplo si falta OpenGL
    }
    r
}
