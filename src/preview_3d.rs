//! Renderizado 3D del K673 mediante egui::Painter.
//! Proyección perspectiva con clipping near-plane, descarte de caras por normal
//! y depth-sort separado para carcasa, underglow y keycaps.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke};
use crate::engine::KeyInfo;

const NEAR_Z: f32 = 0.20;
const CAMERA_DISTANCE: f32 = 25.0;

#[derive(Clone, Copy)]
struct Orbit { yaw: f32, pitch: f32 }
impl Default for Orbit {
    fn default() -> Self { Self { yaw: -0.22, pitch: 0.82 } }
}
#[derive(Clone, Copy, Debug)]
struct V3 { x: f32, y: f32, z: f32 }
impl V3 {
    fn add(self,b:Self)->Self { Self{x:self.x+b.x,y:self.y+b.y,z:self.z+b.z} }
    fn sub(self,b:Self)->Self { Self{x:self.x-b.x,y:self.y-b.y,z:self.z-b.z} }
    fn mul(self,k:f32)->Self { Self{x:self.x*k,y:self.y*k,z:self.z*k} }
    fn dot(self,b:Self)->f32 { self.x*b.x+self.y*b.y+self.z*b.z }
    fn cross(self,b:Self)->Self { Self{x:self.y*b.z-self.z*b.y,y:self.z*b.x-self.x*b.z,z:self.x*b.y-self.y*b.x} }
    fn length(self)->f32 { self.dot(self).sqrt() }
    fn normalized(self)->Self { let l=self.length().max(1.0e-6); self.mul(1.0/l) }
    fn finite(self)->bool { self.x.is_finite()&&self.y.is_finite()&&self.z.is_finite() }
}
#[derive(Clone)]
struct Face { depth:f32, points:Vec<Pos2>, fill:Color32, stroke:Color32 }

fn rotate(v:V3,o:Orbit)->V3 {
    let (sy,cy)=o.yaw.sin_cos();
    let (sp,cp)=o.pitch.sin_cos();
    let x=v.x*cy-v.y*sy;
    let y=v.x*sy+v.y*cy;
    V3{x,y:y*cp-v.z*sp,z:y*sp+v.z*cp}
}
fn camera_space(v:V3,o:Orbit)->V3 {
    let r=rotate(v,o);
    V3{x:r.x,y:r.y,z:CAMERA_DISTANCE-r.z}
}
fn project_camera(v:V3,center:Pos2,focal:f32)->Option<(Pos2,f32)> {
    if !v.finite() || v.z<NEAR_Z { return None; }
    let x=center.x+v.x*focal/v.z;
    let y=center.y+v.y*focal/v.z;
    if !x.is_finite()||!y.is_finite() { return None; }
    Some((Pos2::new(x,y),v.z))
}
fn clip_near(poly:&[V3])->Vec<V3> {
    if poly.is_empty(){return Vec::new();}
    let mut out=Vec::with_capacity(poly.len()+2);
    let mut prev=*poly.last().unwrap();
    let mut prev_in=prev.z>=NEAR_Z;
    for &curr in poly {
        let curr_in=curr.z>=NEAR_Z;
        if curr_in!=prev_in {
            let denom=curr.z-prev.z;
            if denom.abs()>1.0e-7 {
                let t=((NEAR_Z-prev.z)/denom).clamp(0.0,1.0);
                let hit=V3{x:prev.x+(curr.x-prev.x)*t,y:prev.y+(curr.y-prev.y)*t,z:NEAR_Z};
                if hit.finite(){out.push(hit);}
            }
        }
        if curr_in { out.push(curr); }
        prev=curr;
        prev_in=curr_in;
    }
    out
}
fn polygon_area(points:&[Pos2])->f32 {
    if points.len()<3{return 0.0;}
    let mut twice=0.0;
    for i in 0..points.len(){
        let a=points[i];let b=points[(i+1)%points.len()];
        twice+=a.x*b.y-b.x*a.y;
    }
    twice.abs()*0.5
}
fn face_visible(camera_vertices:&[V3])->bool {
    if camera_vertices.len()<3{return false;}
    let normal=camera_vertices[1].sub(camera_vertices[0]).cross(camera_vertices[2].sub(camera_vertices[0]));
    let center=camera_vertices.iter().fold(V3{x:0.0,y:0.0,z:0.0},|a,v|a.add(*v)).mul(1.0/camera_vertices.len() as f32);
    let camera=V3{x:0.0,y:0.0,z:0.0};
    normal.finite() && normal.length()>1.0e-6 && normal.dot(camera.sub(center))>1.0e-5
}
fn add_face(out:&mut Vec<Face>,vertices:&[V3],fill:Color32,edge:Color32,orbit:Orbit,center:Pos2,focal:f32) {
    if vertices.len()<3 || vertices.iter().any(|v|!v.finite()){return;}
    let camera_poly:Vec<V3>=vertices.iter().map(|v|camera_space(*v,orbit)).collect();
    if !face_visible(&camera_poly){return;}
    let clipped=clip_near(&camera_poly);
    if clipped.len()<3{return;}
    let projected:Option<Vec<(Pos2,f32)>>=clipped.iter().map(|v|project_camera(*v,center,focal)).collect();
    let Some(projected)=projected else{return;};
    let points:Vec<Pos2>=projected.iter().map(|p|p.0).collect();
    if points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite())||polygon_area(&points)<0.35{return;}
    let depth=projected.iter().map(|p|p.1).sum::<f32>()/projected.len() as f32;
    if !depth.is_finite(){return;}
    out.push(Face{depth,points,fill,stroke:edge});
}
fn draw_faces(painter:&egui::Painter,faces:&mut Vec<Face>){
    faces.sort_by(|a,b|b.depth.total_cmp(&a.depth));
    draw_faces_in_order(painter,faces);
}
fn draw_faces_in_order(painter:&egui::Painter,faces:&mut Vec<Face>){
    for face in faces.drain(..){painter.add(Shape::convex_polygon(face.points,face.fill,Stroke::new(0.7,face.stroke)));}
}
fn orient_outward(mut vertices:Vec<V3>,inside:V3)->Vec<V3>{
    if vertices.len()>=3 {
        let n=vertices[1].sub(vertices[0]).cross(vertices[2].sub(vertices[0]));
        let c=vertices.iter().fold(V3{x:0.0,y:0.0,z:0.0},|a,v|a.add(*v)).mul(1.0/vertices.len() as f32);
        if n.dot(c.sub(inside))<0.0 {vertices.reverse();}
    }
    vertices
}
fn shade(rgb:[u8;3],factor:f32)->Color32 {
    Color32::from_rgb((rgb[0] as f32*factor).clamp(0.0,255.0) as u8,
        (rgb[1] as f32*factor).clamp(0.0,255.0) as u8,
        (rgb[2] as f32*factor).clamp(0.0,255.0) as u8)
}
fn key_label(label:&str)->&str {
    match label {
        "Backspace"=>"Back","CapsLock"=>"Caps","Insert"=>"Ins","Delete"=>"Del",
        "LShift"|"RShift"=>"Shift","LCtrl"|"RCtrl"=>"Ctrl","LWin"=>"Win",
        "LAlt"|"RAlt"=>"Alt","Left"=>"←","Right"=>"→","Up"=>"↑","Down"=>"↓",
        "PgUp"=>"PU","PgDn"=>"PD","Space"=>"",other=>other,
    }
}

pub fn draw(ui:&mut egui::Ui,rect:Rect,keys:&[KeyInfo],colors:&[[u8;3]]) {
    let id=ui.id().with("k673-preview-3d-orbit");
    let response=ui.interact(rect,id,Sense::click_and_drag());
    let mut orbit=ui.ctx().data(|d|d.get_temp::<Orbit>(id)).unwrap_or_default();
    if response.double_clicked(){orbit=Orbit::default();}
    else if response.dragged_by(egui::PointerButton::Primary) {
        let delta=response.drag_delta();
        orbit.yaw=(orbit.yaw+delta.x*0.0055).clamp(-1.30,1.30);
        orbit.pitch=(orbit.pitch+delta.y*0.0045).clamp(0.38,1.22);
    }
    ui.ctx().data_mut(|d|d.insert_temp(id,orbit));
    if response.hovered(){ui.ctx().set_cursor_icon(if response.dragged(){egui::CursorIcon::Grabbing}else{egui::CursorIcon::Grab});}

    // El clip rect es explícito, además del clip heredado del contenedor.
    let painter=ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect,8.0,Color32::from_rgb(13,15,18));

    let board_w=15.5_f32;
    let board_h=5.85_f32;
    let scale=(rect.width()*0.78/(board_w+0.96)).min(rect.height()*0.72/(board_h+1.15));
    let focal=scale*CAMERA_DISTANCE;
    let center=Pos2::new(rect.center().x,rect.center().y+scale*0.10);

    let x0=-board_w*0.5-0.48;let x1=board_w*0.5+0.48;
    let y0=-board_h*0.5-0.48;let y1=board_h*0.5+0.48;
    let z_bottom=-0.43;let z_top=-0.015;let z_plate=-0.10;
    let mut body:Vec<Face>=Vec::with_capacity(24);
    let outer_top=[V3{x:x0,y:y0,z:z_top},V3{x:x1,y:y0,z:z_top},V3{x:x1,y:y1,z:z_top},V3{x:x0,y:y1,z:z_top}];
    let outer_bottom=outer_top.map(|p|V3{x:p.x,y:p.y,z:z_bottom});
    let body_center=V3{x:0.0,y:0.0,z:(z_bottom+z_top)*0.5};
    // Base inferior y cuatro paredes, orientadas hacia el exterior para culling por cara.
    let base=orient_outward(outer_bottom.to_vec(),V3{x:0.0,y:0.0,z:z_bottom+0.01});
    add_face(&mut body,&base,Color32::from_rgb(20,22,26),Color32::from_rgb(42,45,51),orbit,center,focal);
    for i in 0..4 {
        let j=(i+1)%4;
        let wall=orient_outward(vec![outer_top[i],outer_top[j],outer_bottom[j],outer_bottom[i]],body_center);
        let factor=[0.56,0.38,0.30,0.48][i];
        add_face(&mut body,&wall,shade([76,81,90],factor),Color32::from_rgb(14,16,19),orbit,center,focal);
    }
    // Marco superior: anillo oscuro y plate hundido, nunca mezclados con las teclas.
    let inset=0.22;
    let inner=[
        V3{x:x0+inset,y:y0+inset,z:z_plate},V3{x:x1-inset,y:y0+inset,z:z_plate},
        V3{x:x1-inset,y:y1-inset,z:z_plate},V3{x:x0+inset,y:y1-inset,z:z_plate},
    ];
    for i in 0..4 {
        let j=(i+1)%4;
        let rim=orient_outward(vec![outer_top[i],outer_top[j],inner[j],inner[i]],V3{x:0.0,y:0.0,z:z_plate});
        add_face(&mut body,&rim,Color32::from_rgb(29,32,38),Color32::from_rgb(67,71,79),orbit,center,focal);
    }
    let plate=orient_outward(inner.to_vec(),V3{x:0.0,y:0.0,z:z_plate-0.01});
    add_face(&mut body,&plate,Color32::from_rgb(17,20,24),Color32::from_rgb(39,43,50),orbit,center,focal);
    draw_faces(&painter,&mut body);

    // Under-glow se dibuja sobre el plate después de la carcasa y antes de los keycaps.
    let mut glows:Vec<Face>=Vec::with_capacity(keys.len());
    let mut key_models:Vec<(f32,Vec<Face>,Option<(Pos2,String,f32)>)>=Vec::with_capacity(keys.len());
    for (index,key) in keys.iter().enumerate() {
        let rgb=colors.get(index).copied().unwrap_or([0,0,0]);
        let brightness=rgb[0].max(rgb[1]).max(rgb[2]) as f32/255.0;
        let cx=(key.x+key.w*0.5)/100.0*board_w-board_w*0.5;
        let cy=(key.y+key.h*0.5)/100.0*board_h-board_h*0.5;
        let kw=key.w/100.0*board_w;
        let kh=key.h/100.0*board_h;
        if !cx.is_finite()||!cy.is_finite()||kw<=0.0||kh<=0.0||!kw.is_finite()||!kh.is_finite(){continue;}
        let row=(key.y/20.0).floor().clamp(0.0,4.0);
        let height=[0.34,0.37,0.40,0.43,0.45][row as usize];
        let z_base=z_plate+0.035;
        let z_top=z_base+height;
        let bottom=[
            V3{x:cx-kw*0.5,y:cy-kh*0.5,z:z_base},
            V3{x:cx+kw*0.5,y:cy-kh*0.5,z:z_base},
            V3{x:cx+kw*0.5,y:cy+kh*0.5,z:z_base},
            V3{x:cx-kw*0.5,y:cy+kh*0.5,z:z_base},
        ];
        let taper=0.085_f32;
        let top=[
            V3{x:cx-kw*0.5+taper,y:cy-kh*0.5+taper,z:z_top},
            V3{x:cx+kw*0.5-taper,y:cy-kh*0.5+taper,z:z_top},
            V3{x:cx+kw*0.5-taper,y:cy+kh*0.5-taper,z:z_top},
            V3{x:cx-kw*0.5+taper,y:cy+kh*0.5-taper,z:z_top},
        ];
        let inside=V3{x:cx,y:cy,z:(z_base+z_top)*0.5};
        let mut key_faces=Vec::with_capacity(5);
        // Cada lateral se orienta/culla de forma individual, no se descarta la tecla entera.
        for side_idx in 0..4 {
            let next=(side_idx+1)%4;
            let side=orient_outward(vec![bottom[side_idx],bottom[next],top[next],top[side_idx]],inside);
            let directional=[0.58,0.38,0.30,0.48][side_idx];
            let graphite=[62,67,75];
            let base_color=if brightness>0.008 {shade(rgb,directional*(0.30+brightness*0.70))} else {shade(graphite,directional)};
            add_face(&mut key_faces,&side,base_color,Color32::from_rgb(17,19,23),orbit,center,focal);
        }
        let top_face=orient_outward(top.to_vec(),V3{x:cx,y:cy,z:z_top-0.02});
        let top_color=if brightness>0.008 {shade(rgb,0.76+brightness*0.30)} else {Color32::from_rgb(57,62,70)};
        add_face(&mut key_faces,&top_face,top_color,Color32::from_rgb(91,96,105),orbit,center,focal);

        // Centro real de la tapa superior. El tamaño acompaña la escala de perspectiva.
        let label=key_label(&key.label);
        let label_data=if !label.is_empty() {
            let center_top=V3{x:cx,y:cy,z:z_top+0.004};
            let view_center=camera_space(center_top,orbit);
            let rotated_normal=rotate(V3{x:0.0,y:0.0,z:1.0},orbit);
            let normal_view=V3{x:rotated_normal.x,y:rotated_normal.y,z:-rotated_normal.z}.normalized();
            let view_dir=V3{x:-view_center.x,y:-view_center.y,z:-view_center.z}.normalized();
            let facing=normal_view.dot(view_dir);
            project_camera(view_center,center,focal).and_then(|(pos,depth)| {
                if facing<0.32{return None;}
                let size=(scale*0.105*CAMERA_DISTANCE/depth).clamp(5.5,11.5);
                Some((pos,label.to_owned(),size))
            })
        } else {None};
        let key_depth=key_faces.iter().map(|f|f.depth).sum::<f32>()/key_faces.len().max(1) as f32;
        key_models.push((key_depth,key_faces,label_data));

        if brightness>0.035 {
            let halo=[
                V3{x:cx-kw*0.47,y:cy-kh*0.47,z:z_plate+0.012},
                V3{x:cx+kw*0.47,y:cy-kh*0.47,z:z_plate+0.012},
                V3{x:cx+kw*0.47,y:cy+kh*0.47,z:z_plate+0.012},
                V3{x:cx-kw*0.47,y:cy+kh*0.47,z:z_plate+0.012},
            ];
            // Halo como polígono pequeño y semitransparente, no un bloom de pantalla.
            add_face(&mut glows,&halo,Color32::from_rgba_unmultiplied(rgb[0],rgb[1],rgb[2],(brightness*26.0).round() as u8),Color32::TRANSPARENT,orbit,center,focal);
        }
    }
    draw_faces(&painter,&mut glows);
    // No se mezclan carcasa/plate con este orden. Cada tecla mantiene sus caras laterales
    // primero y la tapa al final, para que el volumen sobreviva al cambio de cámara.
    key_models.sort_by(|a,b|b.0.total_cmp(&a.0));
    for (_,mut faces,label) in key_models {
        // Laterales primero y tapa superior al final en cada keycap.
        draw_faces_in_order(&painter,&mut faces);
        if let Some((pos,text,size))=label {
            painter.text(pos,Align2::CENTER_CENTER,text,FontId::proportional(size),Color32::from_rgb(220,222,226));
        }
    }
    painter.text(Pos2::new(rect.left()+12.0,rect.bottom()-10.0),Align2::LEFT_BOTTOM,
        "ARRASTRAR · ROTAR     DOBLE CLIC · RESTABLECER",FontId::proportional(9.0),
        Color32::from_rgba_unmultiplied(180,188,198,145));
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_plane_clips_crossing_polygon_without_invalid_vertices() {
        let polygon = [
            V3{x:-1.0,y:-1.0,z:1.0},
            V3{x:1.0,y:-1.0,z:1.0},
            V3{x:1.0,y:1.0,z:-2.0},
            V3{x:-1.0,y:1.0,z:-2.0},
        ];
        let clipped = clip_near(&polygon);
        assert!(clipped.len() >= 3);
        assert!(clipped.iter().all(|v| v.finite() && v.z >= NEAR_Z));
    }

    #[test]
    fn perspective_projection_rejects_points_behind_near_plane() {
        let center = Pos2::new(100.0, 100.0);
        assert!(project_camera(V3{x:1.0,y:1.0,z:NEAR_Z-0.001}, center, 400.0).is_none());
        let projected = project_camera(V3{x:1.0,y:1.0,z:NEAR_Z}, center, 400.0);
        assert!(projected.is_some_and(|(p,_)| p.x.is_finite() && p.y.is_finite()));
    }

    #[test]
    fn degenerate_projected_polygon_has_no_area() {
        let points = [Pos2::new(0.0,0.0),Pos2::new(1.0,1.0),Pos2::new(2.0,2.0)];
        assert!(polygon_area(&points) < 0.35);
    }
}
