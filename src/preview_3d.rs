//! Vista 3D nativa del Redragon K673 Ucal Pro mediante egui::Painter.
//! Culling por winding en pantalla, perspectiva validada y geometría del chasis 75%.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use crate::engine::KeyInfo;

const NEAR_Z: f32 = 0.25;
const CAMERA_DISTANCE: f32 = 25.0;
const TILT: f32 = 0.1051; // ~6 grados, parte trasera elevada respecto del frente.
const ROUND_SEGMENTS: usize = 16;

#[derive(Clone, Copy)]
struct Orbit { yaw: f32, pitch: f32, zoom: f32 }
impl Default for Orbit {
    fn default() -> Self { Self { yaw: -0.22, pitch: 0.82, zoom: 1.0 } }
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
struct Face { depth:f32, points:Vec<Pos2>, fill:Color32, stroke:Color32, stroke_width:f32 }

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
fn project_camera(v:V3,center:Pos2,focal:f32,margin:Rect)->Option<(Pos2,f32)> {
    if !v.finite() || v.z<NEAR_Z || !focal.is_finite() || focal<=0.0 { return None; }
    let x=center.x+v.x*focal/v.z;
    let y=center.y+v.y*focal/v.z;
    if !x.is_finite()||!y.is_finite(){return None;}
    let p=Pos2::new(x,y);
    margin.contains(p).then_some((p,v.z))
}
fn point_in_polygon(point:Pos2,polygon:&[Pos2])->bool {
    if polygon.len()<3{return false;}
    let mut inside=false;
    let mut j=polygon.len()-1;
    for i in 0..polygon.len(){
        let a=polygon[i];let b=polygon[j];
        if (a.y>point.y)!=(b.y>point.y)
            && point.x<(b.x-a.x)*(point.y-a.y)/(b.y-a.y)+a.x {
            inside=!inside;
        }
        j=i;
    }
    inside
}
fn signed_area(points:&[Pos2])->f32 {
    if points.len()<3{return 0.0;}
    let mut twice=0.0;
    for i in 0..points.len(){
        let a=points[i];let b=points[(i+1)%points.len()];
        twice+=a.x*b.y-b.x*a.y;
    }
    twice*0.5
}
fn add_face(out:&mut Vec<Face>,vertices:&[V3],fill:Color32,edge:Color32,orbit:Orbit,center:Pos2,focal:f32,margin:Rect) {
    // No se dibujan caras parcialmente detrás del near plane: se evita dividir por z pequeño
    // y se conserva una política única para polígonos y leyendas.
    if vertices.len()<3 || vertices.iter().any(|v|!v.finite()){return;}
    let camera_poly:Vec<V3>=vertices.iter().map(|v|camera_space(*v,orbit)).collect();
    if camera_poly.iter().any(|v|v.z<NEAR_Z){return;}
    let projected:Option<Vec<(Pos2,f32)>>=camera_poly.iter().map(|v|project_camera(*v,center,focal,margin)).collect();
    let Some(projected)=projected else{return;};
    let points:Vec<Pos2>=projected.iter().map(|p|p.0).collect();
    let signed=signed_area(&points);
    let area=signed.abs();
    let perimeter=(0..points.len()).map(|i|points[i].distance(points[(i+1)%points.len()])).sum::<f32>();
    if !signed.is_finite()||signed<=0.0||!area.is_finite()||area<1.5||!perimeter.is_finite()||perimeter/area.max(0.001)>18.0{return;}
    let stroke_width=if area/perimeter.max(0.001)<1.15 {0.0}else{0.55};
    let depth=projected.iter().map(|p|p.1).sum::<f32>()/projected.len() as f32;
    if !depth.is_finite(){return;}
    out.push(Face{depth,points,fill,stroke:edge,stroke_width});
}
fn draw_faces(painter:&egui::Painter,faces:&mut Vec<Face>){
    faces.sort_by(|a,b|b.depth.total_cmp(&a.depth));
    draw_faces_in_order(painter,faces);
}
fn draw_faces_in_order(painter:&egui::Painter,faces:&mut Vec<Face>){
    for face in faces.drain(..){
        let stroke=if face.stroke_width>0.0 {Stroke::new(face.stroke_width,face.stroke)} else {Stroke::NONE};
        painter.add(Shape::convex_polygon(face.points,face.fill,stroke));
    }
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
fn mix(a:[u8;3],b:[u8;3],t:f32)->[u8;3]{
    [0,1,2].map(|i|(a[i] as f32*(1.0-t)+b[i] as f32*t).clamp(0.0,255.0) as u8)
}
fn tilted(x:f32,y:f32,z:f32)->V3 { V3{x,y,z:z-y*TILT} }
fn is_light_key(label:&str)->bool {
    matches!(label,"Esc"|"Space"|"Left"|"Right"|"Up"|"Down")
        || matches!(label,"F1"|"F2"|"F3"|"F4"|"F9"|"F10"|"F11"|"F12")
        || label.chars().count()==1 && label.chars().next().unwrap_or(' ').is_ascii_alphanumeric()
}
fn key_label(label:&str)->&str {
    match label {
        "Backspace"=>"Back","CapsLock"=>"Caps","Insert"=>"Ins","Delete"=>"Del",
        "LShift"|"RShift"=>"Shift","LCtrl"|"RCtrl"=>"Ctrl","LWin"=>"Win",
        "LAlt"|"RAlt"=>"Alt","Left"=>"←","Right"=>"→","Up"=>"↑","Down"=>"↓",
        "PgUp"=>"PU","PgDn"=>"PD","Space"=>"",other=>other,
    }
}
fn rounded_rect(cx:f32,cy:f32,hw:f32,hh:f32,r:f32,z:f32)->Vec<V3>{
    let corners=[(cx+hw-r,cy-hh+r,-90.0_f32),(cx+hw-r,cy+hh-r,0.0),
        (cx-hw+r,cy+hh-r,90.0),(cx-hw+r,cy-hh+r,180.0)];
    let mut out=Vec::with_capacity(4*(ROUND_SEGMENTS+1));
    for (x,y,start) in corners {
        for s in 0..=ROUND_SEGMENTS {
            let a=(start+s as f32*90.0/ROUND_SEGMENTS as f32).to_radians();
            out.push(tilted(x+r*a.cos(),y+r*a.sin(),z));
        }
    }
    out
}
fn center_of(v:&[V3])->V3{
    v.iter().fold(V3{x:0.0,y:0.0,z:0.0},|a,p|a.add(*p)).mul(1.0/v.len().max(1) as f32)
}

pub fn draw(ui:&mut egui::Ui,rect:Rect,keys:&[KeyInfo],colors:&[[u8;3]],table:bool) {
    let id=ui.id().with("k673-preview-3d-orbit");
    let response=ui.interact(rect,id,Sense::click_and_drag());
    let mut orbit=ui.ctx().data(|d|d.get_temp::<Orbit>(id)).unwrap_or_default();
    if response.double_clicked(){orbit=Orbit::default();}
    else if response.dragged_by(egui::PointerButton::Primary) {
        let delta=response.drag_delta();
        orbit.yaw=(orbit.yaw+delta.x*0.0055).rem_euclid(std::f32::consts::TAU);
        orbit.pitch=(orbit.pitch+delta.y*0.0045).clamp(0.22,1.48);
    }
    ui.ctx().data_mut(|d|d.insert_temp(id,orbit));
    if response.hovered(){
        ui.ctx().set_cursor_icon(if response.dragged(){egui::CursorIcon::Grabbing}else{egui::CursorIcon::Grab});
        let scroll=ui.input(|input|input.smooth_scroll_delta.y);
        if scroll.abs()>0.01 {
            orbit.zoom=(orbit.zoom*(scroll*0.0015).exp()).clamp(0.84,1.22);
            ui.ctx().data_mut(|d|d.insert_temp(id,orbit));
        }
    }

    let painter=ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect,8.0,Color32::from_rgb(9,13,14));
    let glow_center=Pos2::new(rect.center().x,rect.center().y+rect.height()*0.025);
    let max_radius=rect.width().max(rect.height())*0.72;
    for i in (0..24).rev(){
        let t=i as f32/23.0;
        painter.circle_filled(glow_center,max_radius*(0.20+t*0.80),Color32::from_rgba_unmultiplied(34,57,49,(2.0+(1.0-t)*5.0) as u8));
    }
    let board_w=15.5_f32;
    // La matriz OEM llega hasta 97.345% de alto y mantiene proporción cercana a 2.615.
    let board_h=board_w/2.615;
    let scale=(rect.width()*0.78/(board_w+1.15)).min(rect.height()*0.72/(board_h+1.55));
    let focal=scale*CAMERA_DISTANCE*orbit.zoom;
    let center=Pos2::new(rect.center().x,rect.center().y+scale*0.10);
    let margin=rect.expand(rect.width().max(rect.height()));
    let x0=-board_w*0.5-0.48;let x1=board_w*0.5+0.48;
    let y0=-board_h*0.5-0.43;let y1=board_h*0.5+0.43;
    let z_bottom=-0.48;let z_top=0.015;let z_plate=-0.115;
    if table {
        let table_z=z_bottom-0.105;
        let table_w=board_w*0.78;
        let table_h=board_h*1.75;
        let table_inside=V3{x:0.0,y:0.0,z:table_z-0.02};
        let mut table_faces=Vec::with_capacity(5);
        let top=orient_outward(vec![
            tilted(-table_w,-table_h,table_z),tilted(table_w,-table_h,table_z),
            tilted(table_w,table_h,table_z),tilted(-table_w,table_h,table_z)
        ],table_inside);
        add_face(&mut table_faces,&top,Color32::from_rgb(53,43,35),Color32::from_rgb(83,69,56),orbit,center,focal,margin);
        let front=orient_outward(vec![
            tilted(-table_w,table_h,table_z),tilted(table_w,table_h,table_z),
            tilted(table_w,table_h,table_z-0.16),tilted(-table_w,table_h,table_z-0.16)
        ],table_inside);
        add_face(&mut table_faces,&front,Color32::from_rgb(34,29,25),Color32::from_rgb(61,50,41),orbit,center,focal,margin);
        draw_faces(&painter,&mut table_faces);
    }
    let shadow_world=tilted(0.0,0.20,z_bottom-0.08);
    if let Some((shadow,_))=project_camera(camera_space(shadow_world,orbit),center,focal,margin){
        for (radius,alpha) in [(scale*5.9,12),(scale*5.0,16),(scale*4.0,18)] {
            painter.circle_filled(shadow+Vec2::new(scale*0.12,scale*0.30),radius,Color32::from_rgba_unmultiplied(0,0,0,alpha));
        }
    }
    let mut body:Vec<Face>=Vec::with_capacity(100);

    // Chasis high-profile con perímetro redondeado, base gruesa y laterales envolventes.
    let outer_top=rounded_rect(0.0,0.0,(x1-x0)*0.5,(y1-y0)*0.5,0.40,z_top);
    let outer_bottom=rounded_rect(0.0,0.0,(x1-x0)*0.5,(y1-y0)*0.5,0.40,z_bottom);
    let inside=V3{x:0.0,y:0.0,z:(z_bottom+z_top)*0.5};
    let bottom_face=orient_outward(outer_bottom.iter().rev().copied().collect(),V3{x:0.0,y:0.0,z:z_bottom+0.02});
    add_face(&mut body,&bottom_face,Color32::from_rgb(19,21,25),Color32::from_rgb(39,42,48),orbit,center,focal,margin);
    for i in 0..outer_top.len(){
        let j=(i+1)%outer_top.len();
        let wall=orient_outward(vec![outer_top[i],outer_bottom[i],outer_bottom[j],outer_top[j]],inside);
        let side_factor=if i<ROUND_SEGMENTS+1{0.42}else if i<2*(ROUND_SEGMENTS+1){0.34}else if i<3*(ROUND_SEGMENTS+1){0.48}else{0.58};
        add_face(&mut body,&wall,shade([72,77,86],side_factor),Color32::from_rgb(15,17,20),orbit,center,focal,margin);
    }

    // Marco superior redondeado y plate hundido. Se ordenan solo entre sí.
    let inner=rounded_rect(0.0,0.0,(x1-x0)*0.5-0.20,(y1-y0)*0.5-0.20,0.27,z_plate);
    for i in 0..outer_top.len(){
        let j=(i+1)%outer_top.len();
        let rim=orient_outward(vec![outer_top[i],outer_top[j],inner[j],inner[i]],V3{x:0.0,y:0.0,z:z_plate-0.03});
        add_face(&mut body,&rim,Color32::from_rgb(31,34,40),Color32::from_rgb(66,70,78),orbit,center,focal,margin);
    }
    let plate=orient_outward(inner.clone(),V3{x:0.0,y:0.0,z:z_plate-0.03});
    add_face(&mut body,&plate,Color32::from_rgb(18,21,25),Color32::from_rgb(42,46,53),orbit,center,focal,margin);

    // Perilla física: cilindro corto metálico negro, ubicado a la derecha de F12 y encima de Ins.
    let knob_x=board_w*0.5-0.55;
    let knob_y=-board_h*0.5+0.34;
    let knob_r=0.34;
    let knob_base=z_top+0.035;
    let knob_top=knob_base+0.19;
    let mut ring_bottom=Vec::new();let mut ring_top=Vec::new();
    for i in 0..16 {
        let a=i as f32*std::f32::consts::TAU/16.0;
        ring_bottom.push(tilted(knob_x+knob_r*a.cos(),knob_y+knob_r*a.sin(),knob_base));
        ring_top.push(tilted(knob_x+(knob_r-0.035)*a.cos(),knob_y+(knob_r-0.035)*a.sin(),knob_top));
    }
    for i in 0..16 {
        let j=(i+1)%16;
        let face=orient_outward(vec![ring_bottom[i],ring_bottom[j],ring_top[j],ring_top[i]],tilted(knob_x,knob_y,(knob_base+knob_top)*0.5));
        let metal=if i%6==0{[116,123,132]}else if i%3==0{[76,82,91]}else{[35,39,46]};
        add_face(&mut body,&face,Color32::from_rgb(metal[0],metal[1],metal[2]),Color32::from_rgb(16,18,22),orbit,center,focal,margin);
    }
    let cap=orient_outward(ring_top.clone(),tilted(knob_x,knob_y,knob_top-0.02));
    add_face(&mut body,&cap,Color32::from_rgb(31,35,42),Color32::from_rgb(132,139,148),orbit,center,focal,margin);
    draw_faces(&painter,&mut body);

    // Indicadores físicos A, M y batería: Caps normalmente apagado, los otros verdes.
    let indicators=[
        ("A",Color32::from_rgb(76,24,22)),
        ("M",Color32::from_rgb(66,190,112)),
        ("▯",Color32::from_rgb(66,190,112)),
    ];
    for (i,(legend,color)) in indicators.iter().enumerate(){
        let p=tilted(board_w*0.5-1.10,-0.15+i as f32*0.30,z_top+0.025);
        if let Some((screen,_))=project_camera(camera_space(p,orbit),center,focal,margin){
            painter.circle_filled(screen,2.0,*color);
            painter.circle_stroke(screen,2.45,Stroke::new(0.55,Color32::from_rgb(92,97,105)));
            painter.text(screen+Vec2::new(0.0,-6.2),Align2::CENTER_CENTER,*legend,FontId::proportional(5.7),Color32::from_rgb(190,194,199));
        }
    }

    // Under-glow RGB se pinta encima del plate, antes de cualquier keycap.
    let mut glows:Vec<Face>=Vec::with_capacity(keys.len()*2);
    let mut key_faces:Vec<Face>=Vec::with_capacity(keys.len()*5);
    let mut key_labels:Vec<(f32,Pos2,String,f32,Color32)>=Vec::with_capacity(keys.len());
    let mut key_occluders:Vec<(f32,Vec<Pos2>)>=Vec::with_capacity(keys.len());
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
            tilted(cx-kw*0.5,cy-kh*0.5,z_base),tilted(cx+kw*0.5,cy-kh*0.5,z_base),
            tilted(cx+kw*0.5,cy+kh*0.5,z_base),tilted(cx-kw*0.5,cy+kh*0.5,z_base),
        ];
        let taper=0.075_f32.min(kw*0.13).min(kh*0.13);
        let top=[
            tilted(cx-kw*0.5+taper,cy-kh*0.5+taper,z_top),tilted(cx+kw*0.5-taper,cy-kh*0.5+taper,z_top),
            tilted(cx+kw*0.5-taper,cy+kh*0.5-taper,z_top),tilted(cx-kw*0.5+taper,cy+kh*0.5-taper,z_top),
        ];
        let inside=tilted(cx,cy,(z_base+z_top)*0.5);
        let mut sides=Vec::with_capacity(4);
        for side_idx in 0..4 {
            let next=(side_idx+1)%4;
            let side=orient_outward(vec![bottom[side_idx],bottom[next],top[next],top[side_idx]],inside);
            let directional=[0.58,0.38,0.30,0.48][side_idx];
            let base_color=shade([48,53,61],directional);
            add_face(&mut sides,&side,base_color,Color32::from_rgb(20,22,26),orbit,center,focal,margin);
        }
        let top_face=orient_outward(top.to_vec(),tilted(cx,cy,z_top-0.02));
        let projected_top:Option<Vec<Pos2>>=top.iter().map(|v|project_camera(camera_space(*v,orbit),center,focal,margin).map(|p|p.0)).collect();
        let key_depth=camera_space(center_of(&bottom),orbit).z;
        if let Some(poly)=projected_top { key_occluders.push((key_depth,poly)); }
        let light_key=is_light_key(&key.label);
        let material=if light_key {[158,164,173]}else{[36,40,47]};
        let top_rgb=if brightness>0.008 {mix(material,rgb,0.28+brightness*0.50)}else{material};
        let top_color=Color32::from_rgb(top_rgb[0],top_rgb[1],top_rgb[2]);
        let mut faces=sides;
        add_face(&mut faces,&top_face,top_color,Color32::from_rgb(112,117,126),orbit,center,focal,margin);

        let label=key_label(&key.label);
        let label_data=if !label.is_empty() {
            let center_top=tilted(cx,cy,z_top+0.004);
            let view_center=camera_space(center_top,orbit);
            let normal_world=V3{x:0.0,y:TILT,z:1.0}.normalized();
            let normal_rot=rotate(normal_world,orbit);
            let normal_view=V3{x:normal_rot.x,y:normal_rot.y,z:-normal_rot.z}.normalized();
            let view_dir=V3{x:-view_center.x,y:-view_center.y,z:-view_center.z}.normalized();
            let facing=normal_view.dot(view_dir);
            project_camera(view_center,center,focal,margin).and_then(|(pos,depth)|{
                if facing<0.20{return None;}
                let size=(scale*0.105*CAMERA_DISTANCE/depth).clamp(5.5,11.5);
                let legend_base=if light_key{[48,52,59]}else{[190,195,203]};
                let text_rgb=if brightness>0.008{mix(legend_base,rgb,0.10)}else{legend_base};
                Some((pos,label.to_owned(),size,Color32::from_rgb(text_rgb[0],text_rgb[1],text_rgb[2])))
            })
        }else{None};
        // El centro de la base en espacio de cámara define el depth sort de la tecla completa.
        let base_center=camera_space(center_of(&bottom),orbit);
        key_faces.append(&mut faces);
        if let Some((pos,text,size,color))=label_data { key_labels.push((base_center.z,pos,text,size,color)); }

        if brightness>0.012 {
            for (spread,base_alpha) in [(0.56_f32,48.0_f32),(0.92_f32,15.0_f32)] {
                let halo:Vec<V3>=(0..20).map(|segment|{
                    let angle=segment as f32*std::f32::consts::TAU/20.0;
                    tilted(cx+kw*spread*angle.cos(),cy+kh*spread*angle.sin(),z_plate+0.012)
                }).collect();
                let alpha=(base_alpha*0.48+brightness*base_alpha*0.22).round().clamp(0.0,34.0) as u8;
                add_face(&mut glows,&halo,Color32::from_rgba_unmultiplied(rgb[0],rgb[1],rgb[2],alpha),Color32::TRANSPARENT,orbit,center,focal,margin);
            }
        }
    }
    draw_faces(&painter,&mut glows);
    draw_faces(&painter,&mut key_faces);
    key_labels.sort_by(|a,b|b.0.total_cmp(&a.0));
    for (depth,pos,text,size,color) in key_labels {
        // Una leyenda no puede flotar por encima de una tecla más cercana.
        let occluded=key_occluders.iter().any(|(other_depth,poly)|{
            *other_depth+0.015<depth && point_in_polygon(pos,poly)
        });
        if !occluded {
            painter.text(pos+Vec2::new(0.0,0.45),Align2::CENTER_CENTER,&text,FontId::proportional(size),Color32::from_black_alpha(105));
            painter.text(pos,Align2::CENTER_CENTER,text,FontId::proportional(size),color);
        }
    }
    painter.text(Pos2::new(rect.left()+12.0,rect.bottom()-10.0),Align2::LEFT_BOTTOM,
        "ARRASTRAR · ORBITAR     RUEDA · ZOOM     DOBLE CLIC · RESTABLECER",FontId::proportional(9.0),
        Color32::from_rgba_unmultiplied(180,188,198,145));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_winding_keeps_front_faces_and_rejects_backfaces(){
        let front=[Pos2::new(0.0,0.0),Pos2::new(10.0,0.0),Pos2::new(10.0,10.0),Pos2::new(0.0,10.0)];
        let back=[Pos2::new(0.0,0.0),Pos2::new(0.0,10.0),Pos2::new(10.0,10.0),Pos2::new(10.0,0.0)];
        assert!(signed_area(&front)>0.0);
        assert!(signed_area(&back)<0.0);
    }
    #[test]
    fn projection_rejects_near_plane_and_out_of_bounds_vertices(){
        let center=Pos2::new(100.0,100.0);
        let bounds=Rect::from_min_max(Pos2::ZERO,Pos2::new(200.0,200.0));
        assert!(project_camera(V3{x:1.0,y:1.0,z:NEAR_Z-0.001},center,400.0,bounds).is_none());
        assert!(project_camera(V3{x:1000.0,y:1.0,z:1.0},center,400.0,bounds).is_none());
        assert!(project_camera(V3{x:0.01,y:0.01,z:NEAR_Z},center,400.0,bounds).is_some());
    }
    #[test]
    fn point_in_polygon_detects_keycap_occlusion(){
        let polygon=[Pos2::new(0.0,0.0),Pos2::new(10.0,0.0),Pos2::new(10.0,10.0),Pos2::new(0.0,10.0)];
        assert!(point_in_polygon(Pos2::new(5.0,5.0),&polygon));
        assert!(!point_in_polygon(Pos2::new(15.0,5.0),&polygon));
    }
    #[test]
    fn rounded_case_perimeter_is_closed_and_finite(){
        let p=rounded_rect(0.0,0.0,8.0,3.0,0.4,0.0);
        assert_eq!(p.len(),68);
        assert!(p.iter().all(|v|v.finite()));
    }
}