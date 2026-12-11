//! Vista previa 3D nativa del K673, dibujada con egui::Painter.
//!
//! No toca el motor de efectos ni crea un segundo hilo. La cámara vive en el
//! almacenamiento temporal de egui y el buffer RGB se consume como slice.
//! La proyección usa las coordenadas normalizadas de K673.KEYS.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke};
use crate::engine::KeyInfo;

#[derive(Clone, Copy)]
struct Orbit { yaw: f32, pitch: f32 }
impl Default for Orbit {
    fn default() -> Self { Self { yaw: -0.22, pitch: 0.83 } }
}
#[derive(Clone, Copy)]
struct V3 { x: f32, y: f32, z: f32 }
#[derive(Clone)]
struct Face { depth: f32, points: Vec<Pos2>, fill: Color32, stroke: Color32 }

fn rotate(v: V3, orbit: Orbit) -> V3 {
    let (sy, cy) = orbit.yaw.sin_cos();
    let (sp, cp) = orbit.pitch.sin_cos();
    let x = v.x * cy - v.y * sy;
    let y = v.x * sy + v.y * cy;
    V3 { x, y: y * cp - v.z * sp, z: y * sp + v.z * cp }
}
fn project(v: V3, orbit: Orbit, center: Pos2, scale: f32) -> (Pos2, f32) {
    let r = rotate(v, orbit);
    let perspective = (1.0 + r.z * 0.018).clamp(0.82, 1.18);
    (Pos2::new(center.x + r.x * scale * perspective,
               center.y + r.y * scale * perspective), r.z)
}
fn shade(rgb: [u8;3], factor: f32) -> Color32 {
    Color32::from_rgb(
        (rgb[0] as f32 * factor).clamp(0.0,255.0) as u8,
        (rgb[1] as f32 * factor).clamp(0.0,255.0) as u8,
        (rgb[2] as f32 * factor).clamp(0.0,255.0) as u8,
    )
}
fn key_label(label: &str) -> &str {
    match label {
        "Backspace"=>"Back", "CapsLock"=>"Caps", "Insert"=>"Ins", "Delete"=>"Del",
        "LShift"|"RShift"=>"Shift", "LCtrl"|"RCtrl"=>"Ctrl", "LWin"=>"Win",
        "LAlt"|"RAlt"=>"Alt", "Left"=>"←", "Right"=>"→", "Up"=>"↑", "Down"=>"↓",
        "PgUp"=>"PU", "PgDn"=>"PD", "Space"=>"", other=>other,
    }
}

fn add_face(faces: &mut Vec<Face>, vertices: &[V3], fill: Color32, stroke: Color32, orbit: Orbit, center: Pos2, scale: f32) {
    let projected: Vec<(Pos2,f32)> = vertices.iter().map(|v| project(*v, orbit, center, scale)).collect();
    let depth = projected.iter().map(|p| p.1).sum::<f32>() / projected.len() as f32;
    faces.push(Face { depth, points: projected.into_iter().map(|p|p.0).collect(), fill, stroke });
}

pub fn draw(ui: &mut egui::Ui, rect: Rect, keys: &[KeyInfo], colors: &[[u8;3]]) {
    let id = ui.id().with("k673-preview-3d-orbit");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let mut orbit = ui.ctx().data(|data| data.get_temp::<Orbit>(id)).unwrap_or_default();
    if response.double_clicked() {
        orbit = Orbit::default();
    } else if response.dragged_by(egui::PointerButton::Primary) {
        let delta = response.drag_delta();
        orbit.yaw = (orbit.yaw + delta.x * 0.006).clamp(-1.15, 1.15);
        orbit.pitch = (orbit.pitch + delta.y * 0.005).clamp(0.28, 1.28);
    }
    ui.ctx().data_mut(|data| data.insert_temp(id, orbit));
    if response.hovered() {
        ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, Color32::from_rgb(13, 15, 18));
    let board_w = 15.5_f32;
    let board_h = 5.85_f32;
    let scale = (rect.width() / (board_w + 2.4))
        .min(rect.height() / (board_h + 4.6)) * 0.91;
    let center = Pos2::new(rect.center().x, rect.center().y + scale * 0.20);
    let mut faces: Vec<Face> = Vec::with_capacity(keys.len() * 5 + 10);

    let x0 = -board_w * 0.5 - 0.42;
    let x1 = board_w * 0.5 + 0.42;
    let y0 = -board_h * 0.5 - 0.42;
    let y1 = board_h * 0.5 + 0.42;
    let case_bottom = -0.24;
    let case_top = -0.02;
    let corners = [
        V3{x:x0,y:y0,z:case_top}, V3{x:x1,y:y0,z:case_top},
        V3{x:x1,y:y1,z:case_top}, V3{x:x0,y:y1,z:case_top},
    ];
    let bottom = corners.map(|p| V3{x:p.x,y:p.y,z:case_bottom});
    add_face(&mut faces, &[bottom[0],bottom[1],bottom[2],bottom[3]], Color32::from_rgb(22,24,28), Color32::from_rgb(48,51,57), orbit, center, scale);
    for i in 0..4 {
        let j=(i+1)%4;
        add_face(&mut faces, &[corners[i],corners[j],bottom[j],bottom[i]], Color32::from_rgb(31,34,39), Color32::from_rgb(61,64,70), orbit, center, scale);
    }
    add_face(&mut faces, &corners, Color32::from_rgb(19,22,26), Color32::from_rgb(56,61,68), orbit, center, scale);
    let glow = [
        V3{x:x0+0.12,y:y0+0.12,z:case_top+0.012}, V3{x:x1-0.12,y:y0+0.12,z:case_top+0.012},
        V3{x:x1-0.12,y:y1-0.12,z:case_top+0.012}, V3{x:x0+0.12,y:y1-0.12,z:case_top+0.012},
    ];
    add_face(&mut faces, &glow, Color32::from_rgb(23,27,32), Color32::from_rgb(38,42,48), orbit, center, scale);

    let mut labels: Vec<(Pos2,String,f32)> = Vec::with_capacity(keys.len());
    for (index,key) in keys.iter().enumerate() {
        let rgb = colors.get(index).copied().unwrap_or([0,0,0]);
        let brightness = rgb[0].max(rgb[1]).max(rgb[2]) as f32 / 255.0;
        let cx = (key.x + key.w * 0.5) / 100.0 * board_w - board_w * 0.5;
        let cy = (key.y + key.h * 0.5) / 100.0 * board_h - board_h * 0.5;
        let kw = key.w / 100.0 * board_w;
        let kh = key.h / 100.0 * board_h;
        let row = (key.y / 20.0).floor().clamp(0.0,4.0);
        let row_height = [0.105,0.145,0.185,0.225,0.255][row as usize];
        let bevel = 0.045_f32;
        let z = case_top + 0.055 + row_height;
        let slope = (row - 2.0) * 0.006;
        let x_left = cx-kw*0.5+0.025;
        let x_right = cx+kw*0.5-0.025;
        let y_front = cy+kh*0.5-0.025;
        let y_back = cy-kh*0.5+0.025;
        let top = [
            V3{x:x_left+bevel,y:y_back+bevel,z:z+slope},
            V3{x:x_right-bevel,y:y_back+bevel,z:z+slope},
            V3{x:x_right-bevel,y:y_front-bevel,z:z-slope},
            V3{x:x_left+bevel,y:y_front-bevel,z:z-slope},
        ];
        let lower = top.map(|p| V3{x:p.x,y:p.y,z:p.z-0.17});
        let side_factor = 0.28 + brightness * 0.12;
        let cap_top = if brightness > 0.01 { shade(rgb, 0.74 + brightness*0.34) } else { Color32::from_rgb(45,48,54) };
        let side = if brightness > 0.01 { shade(rgb, side_factor) } else { Color32::from_rgb(27,29,34) };
        add_face(&mut faces, &top, cap_top, Color32::from_rgb(82,86,94), orbit, center, scale);
        for edge in 0..4 {
            let next=(edge+1)%4;
            add_face(&mut faces, &[top[edge],top[next],lower[next],lower[edge]], side, Color32::from_rgb(17,19,23), orbit, center, scale);
        }
        let (label_pos,depth)=project(V3{x:cx,y:cy,z:z+0.008}, orbit, center, scale);
        let label=key_label(&key.label);
        if !label.is_empty() { labels.push((label_pos,label.to_owned(),depth)); }
        if brightness > 0.04 {
            let halo = [
                V3{x:cx-kw*0.42,y:cy-kh*0.42,z:case_top+0.018},
                V3{x:cx+kw*0.42,y:cy-kh*0.42,z:case_top+0.018},
                V3{x:cx+kw*0.42,y:cy+kh*0.42,z:case_top+0.018},
                V3{x:cx-kw*0.42,y:cy+kh*0.42,z:case_top+0.018},
            ];
            let projected: Vec<(Pos2,f32)> = halo.iter().map(|v|project(*v, orbit, center, scale)).collect();
            let depth = projected.iter().map(|p|p.1).sum::<f32>()/4.0-0.001;
            faces.push(Face {
                depth, points: projected.into_iter().map(|p|p.0).collect(),
                fill: Color32::from_rgba_unmultiplied(rgb[0],rgb[1],rgb[2],(brightness*22.0) as u8),
                stroke: Color32::TRANSPARENT,
            });
        }
    }
    faces.sort_by(|a,b| a.depth.total_cmp(&b.depth));
    for face in faces {
        painter.add(Shape::convex_polygon(face.points,face.fill,Stroke::new(0.65,face.stroke)));
    }
    labels.sort_by(|a,b| a.2.total_cmp(&b.2));
    for (pos,label,_) in labels {
        let font_size = (scale * 0.115).clamp(6.0,10.5);
        painter.text(pos,Align2::CENTER_CENTER,label,FontId::proportional(font_size),Color32::from_rgb(203,207,214));
    }
    painter.text(
        Pos2::new(rect.left()+12.0,rect.bottom()-10.0), Align2::LEFT_BOTTOM,
        "ARRASTRAR · ROTAR     DOBLE CLIC · RESTABLECER",
        FontId::proportional(9.0), Color32::from_rgba_unmultiplied(180,188,198,145),
    );
}
