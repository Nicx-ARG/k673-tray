//! K673 en vivo: presets propios y reactivos al audio para el Redragon K673SP, desde la bandeja de Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod engine;
mod hidio;
mod proto;
mod session;

use session::{Cmd, Settings, Status};
use std::{collections::HashMap, net::TcpListener, sync::mpsc, thread};
use tao::{
    event::{Event, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
};
use tray_icon::{
    menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu},
    Icon, TrayIconBuilder,
};

enum UserEvent {
    Menu(MenuEvent),
    Status(Status),
}

#[derive(Clone)]
enum Action {
    Toggle,
    Preset(String),
    Fps(u32),
    Bright(u32),
    Sens(u32),
    Recover,
    Quit,
}

type Group<T> = Vec<(T, CheckMenuItem)>;
struct Ui {
    map: HashMap<MenuId, Action>,
    presets: Group<String>,
    fps: Group<u32>,
    bright: Group<u32>,
    sens: Group<u32>,
    toggle: MenuItem,
    status: MenuItem,
}

fn check_group<T: Clone + PartialEq>(parent: &Submenu, map: &mut HashMap<MenuId, Action>, items: &[(T, String)], current: &T, act: impl Fn(&T) -> Action) -> Group<T> {
    items
        .iter()
        .map(|(v, label)| {
            let it = CheckMenuItem::new(label, true, v == current, None);
            parent.append(&it).unwrap();
            map.insert(it.id().clone(), act(v));
            (v.clone(), it)
        })
        .collect()
}
fn sync<T: PartialEq>(g: &Group<T>, current: &T) {
    for (v, it) in g {
        it.set_checked(v == current);
    }
}

fn build(s: &Settings, presets: &[engine::PresetInfo]) -> (Menu, Ui) {
    let menu = Menu::new();
    let mut map = HashMap::new();
    let status = MenuItem::new("Detenido", false, None);
    let toggle = MenuItem::new("Iniciar en vivo", true, None);
    map.insert(toggle.id().clone(), Action::Toggle);
    let mk = |audio: bool| -> Vec<(String, String)> { presets.iter().filter(|p| p.audio == audio).map(|p| (p.id.clone(), p.name.replace(" (audio)", ""))).collect() };
    let sub_plain = Submenu::new("Presets", true);
    let sub_audio = Submenu::new("Presets de audio", true);
    let sub_fps = Submenu::new("Cuadros por segundo", true);
    let sub_bright = Submenu::new("Brillo", true);
    let sub_sens = Submenu::new("Sensibilidad del audio", true);
    let mut p = check_group(&sub_plain, &mut map, &mk(false), &s.preset, |v| Action::Preset(v.clone()));
    p.extend(check_group(&sub_audio, &mut map, &mk(true), &s.preset, |v| Action::Preset(v.clone())));
    let lab = |v: &[u32], u: &str| -> Vec<(u32, String)> { v.iter().map(|&x| (x, format!("{x}{u}"))).collect() };
    let fps = check_group(&sub_fps, &mut map, &lab(&[8, 12, 15, 20, 30, 45, 60], ""), &s.fps, |&v| Action::Fps(v));
    let bright = check_group(&sub_bright, &mut map, &lab(&[25, 50, 75, 100], "%"), &s.bright, |&v| Action::Bright(v));
    let sens = check_group(&sub_sens, &mut map, &lab(&[50, 75, 100, 150, 200], "%"), &s.sens, |&v| Action::Sens(v));
    let recover = MenuItem::new("Restaurar configuracion anterior", true, None);
    let quit = MenuItem::new("Salir", true, None);
    map.insert(recover.id().clone(), Action::Recover);
    map.insert(quit.id().clone(), Action::Quit);
    menu.append_items(&[&status, &toggle, &PredefinedMenuItem::separator(), &sub_plain, &sub_audio, &sub_fps, &sub_bright, &sub_sens, &PredefinedMenuItem::separator(), &recover, &quit]).unwrap();
    (menu, Ui { map, presets: p, fps, bright, sens, toggle, status })
}

fn icon() -> Icon {
    let n = 32usize;
    let mut px = vec![0u8; n * n * 4];
    let ch = |h: f32, k: f32| (((h * 6.0 + k) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let d = (dx * dx + dy * dy).sqrt();
            if (8.0..=15.0).contains(&d) {
                let h = (dy.atan2(dx) / std::f32::consts::TAU + 0.5) % 1.0;
                let i = (y * n + x) * 4;
                px[i..i + 4].copy_from_slice(&[(ch(h, 0.0) * 255.0) as u8, (ch(h, 4.0) * 255.0) as u8, (ch(h, 2.0) * 255.0) as u8, 255]);
            }
        }
    }
    Icon::from_rgba(px, n as u32, n as u32).expect("icono")
}

fn main() {
    let _single = match TcpListener::bind("127.0.0.1:47673") {
        Ok(l) => l,
        Err(_) => return,  // ya hay una instancia corriendo
    };
    let dir = session::app_dir();
    let hook_dir = dir.clone();
    std::panic::set_hook(Box::new(move |i| session::log(&hook_dir, &format!("panic: {i}"))));
    let presets = match engine::Engine::new() {
        Ok(e) => e.list().to_vec(),
        Err(e) => {
            session::log(&dir, &format!("no arranco el motor de presets: {e}"));
            return;
        }
    };
    let mut settings = session::load_settings(&dir);
    if !presets.iter().any(|p| p.id == settings.preset) {
        settings = Settings::default();
    }
    let (menu, ui) = build(&settings, &presets);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let p2 = proxy.clone();
    MenuEvent::set_event_handler(Some(move |e| {
        let _ = p2.send_event(UserEvent::Menu(e));
    }));
    let (tx, rx) = mpsc::channel::<Cmd>();
    let wdir = dir.clone();
    thread::spawn(move || session::run(rx, hidio::opener(), wdir, Box::new(move |s| drop(proxy.send_event(UserEvent::Status(s))))));

    let mut menu = Some(menu);
    let mut tray = None;
    let mut running = false;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                tray = TrayIconBuilder::new()
                    .with_menu(Box::new(menu.take().unwrap()))
                    .with_menu_on_left_click(true)
                    .with_tooltip("K673 en vivo: detenido")
                    .with_icon(icon())
                    .build()
                    .map_err(|e| session::log(&dir, &format!("no se pudo crear el icono de bandeja: {e}")))
                    .ok();
            }
            Event::UserEvent(UserEvent::Menu(e)) => {
                let Some(a) = ui.map.get(&e.id).cloned() else { return };
                match a {
                    Action::Toggle => drop(tx.send(if running { Cmd::Stop } else { Cmd::Start })),
                    Action::Preset(id) => {
                        sync(&ui.presets, &id);
                        let _ = tx.send(Cmd::Preset(id));
                        if !running {
                            let _ = tx.send(Cmd::Start);
                        }
                    }
                    Action::Fps(v) => {
                        sync(&ui.fps, &v);
                        let _ = tx.send(Cmd::Fps(v));
                    }
                    Action::Bright(v) => {
                        sync(&ui.bright, &v);
                        let _ = tx.send(Cmd::Bright(v));
                    }
                    Action::Sens(v) => {
                        sync(&ui.sens, &v);
                        let _ = tx.send(Cmd::Sens(v));
                    }
                    Action::Recover => drop(tx.send(Cmd::Recover)),
                    Action::Quit => {
                        ui.status.set_text("Cerrando y restaurando...");
                        if tx.send(Cmd::Quit).is_err() {
                            *flow = ControlFlow::Exit;
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::Status(Status::Text(t))) => {
                ui.status.set_text(&t);
                if let Some(tr) = &tray {
                    let _ = tr.set_tooltip(Some(t.chars().take(120).collect::<String>()));
                }
            }
            Event::UserEvent(UserEvent::Status(Status::Running(b))) => {
                running = b;
                ui.toggle.set_text(if b { "Detener y restaurar" } else { "Iniciar en vivo" });
            }
            Event::UserEvent(UserEvent::Status(Status::Done)) => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}
