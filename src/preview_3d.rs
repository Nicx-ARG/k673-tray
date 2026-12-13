//! Software 3D renderer for the K673 preview.
//! A per-pixel depth buffer replaces painter-order face sorting. All visible surfaces
//! share one camera and one depth test, including legends, knob, chassis and desk.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, TextureOptions, Vec2};
use crate::engine::KeyInfo;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static P_BUILD: AtomicU64 = AtomicU64::new(0);
static P_RASTER: AtomicU64 = AtomicU64::new(0);
static P_GLOW: AtomicU64 = AtomicU64::new(0);
static P_UPLOAD: AtomicU64 = AtomicU64::new(0);
static P_TEXT: AtomicU64 = AtomicU64::new(0);
static P_FRAMES: AtomicU64 = AtomicU64::new(0);
static P_TRIS: AtomicU64 = AtomicU64::new(0);

fn perf_add(counter: &AtomicU64, started: Instant) {
    counter.fetch_add(started.elapsed().as_micros() as u64, Relaxed);
}

pub fn take_perf() -> Option<String> {
    let n = P_FRAMES.swap(0, Relaxed);
    if n == 0 { return None; }
    let ms = |counter: &AtomicU64| counter.swap(0, Relaxed) as f64 / n as f64 / 1000.0;
    Some(format!(
        "Perf 3D: escena {:.2} ms, raster {:.2} ms, glow {:.2} ms, textura {:.2} ms, leyendas {:.2} ms, {} cuadros, {} triángulos",
        ms(&P_BUILD), ms(&P_RASTER), ms(&P_GLOW), ms(&P_UPLOAD), ms(&P_TEXT), n, P_TRIS.load(Relaxed)
    ))
}

const CAMERA_DISTANCE: f32 = 25.0;
const TILT: f32 = 0.1051;
const NEAR_Z: f32 = 0.25;
const ROUND_SEGMENTS: usize = 12;

const GLOW_MASS: f32 = 3.6;  // intensidad por tecla; subila o bajala a gusto
const GLOW_CAP: f32 = 0.30;  // tope de la luz sumada, como fracción del color

fn blur5(src:&[[f32;3]],dst:&mut [[f32;3]],gw:usize,gh:usize,horizontal:bool) {
    const K:[f32;5]=[1.0/16.0,4.0/16.0,6.0/16.0,4.0/16.0,1.0/16.0];
    for y in 0..gh { for x in 0..gw {
        let mut s=[0.0_f32;3];
        for (i,k) in K.iter().enumerate() {
            let o=i as i32-2;
            let (sx,sy)=if horizontal {(x as i32+o,y as i32)}else{(x as i32,y as i32+o)};
            if sx<0||sy<0||sx>=gw as i32||sy>=gh as i32 {continue;}
            let p=src[sy as usize*gw+sx as usize];
            s[0]+=p[0]*k;s[1]+=p[1]*k;s[2]+=p[2]*k;
        }
        dst[y*gw+x]=s;
    }}
}
fn add_glow(color:&mut [u8],w:usize,h:usize,emitters:&[(V3,[f32;3],f32,f32)],orbit:Orbit,focal:f32) {
    // La celda sigue la escala de la escena: el halo mide siempre lo mismo respecto a la tecla.
    let c=((focal/CAMERA_DISTANCE*0.2).round() as usize).clamp(2,10);
    let gw=w/c+3;let gh=h/c+3;
    let mut a=vec![[0.0_f32;3];gw*gh];
    let mut any=false;
    for (world,rgb,power,_) in emitters {
        let Some((sx,sy,_))=project(camera(*world,orbit),w,h,focal) else {continue;};
        let fx=sx/c as f32+1.0;let fy=sy/c as f32+1.0;
        if !(fx>=0.0&&fy>=0.0&&fx<(gw-1) as f32&&fy<(gh-1) as f32) {continue;}
        let (i,j)=(fx as usize,fy as usize);
        let (tx,ty)=(fx-i as f32,fy-j as f32);
        let m=*power*GLOW_MASS;
        for (di,dj,wt) in [(0,0,(1.0-tx)*(1.0-ty)),(1,0,tx*(1.0-ty)),(0,1,(1.0-tx)*ty),(1,1,tx*ty)] {
            let cell=&mut a[(j+dj)*gw+i+di];
            for ch in 0..3 {cell[ch]+=rgb[ch]*m*wt;}
        }
        any=true;
    }
    if !any {return;}
    let mut b=vec![[0.0_f32;3];gw*gh];
    blur5(&a,&mut b,gw,gh,true);blur5(&b,&mut a,gw,gh,false);
    blur5(&a,&mut b,gw,gh,true);blur5(&b,&mut a,gw,gh,false);
    let inv=1.0/(255.0*GLOW_CAP);
    for p in a.iter_mut() { for ch in 0..3 { p[ch]=p[ch]/(1.0+p[ch]*inv); } }
    let cf=c as f32;
    let cols:Vec<(usize,f32)>=(0..w).map(|px|{let f=px as f32/cf+1.0;let i=f as usize;(i,f-i as f32)}).collect();
    let mut row=vec![[0.0_f32;3];gw];
    for py in 0..h {
        let fy=py as f32/cf+1.0;let j=fy as usize;let ty=fy-j as f32;
        for i in 0..gw {
            let p=a[j*gw+i];let q=a[(j+1)*gw+i];
            row[i]=[p[0]+(q[0]-p[0])*ty,p[1]+(q[1]-p[1])*ty,p[2]+(q[2]-p[2])*ty];
        }
        for (px,(i,tx)) in cols.iter().enumerate() {
            let p=row[*i];let q=row[*i+1];
            let o=(py*w+px)*4;
            for ch in 0..3 {
                let v=p[ch]+(q[ch]-p[ch])*tx;
                if v>0.5 {color[o+ch]=(color[o+ch] as f32+v).min(255.0) as u8;}
            }
        }
    }
}


#[derive(Clone, Copy)]
struct Orbit { yaw: f32, pitch: f32, zoom: f32 }
impl Default for Orbit {
    fn default() -> Self { Self { yaw: -0.22, pitch: 0.82, zoom: 1.0 } }
}
#[derive(Clone, Copy, Debug, Default)]
struct V3 { x:f32, y:f32, z:f32 }
impl V3 {
    fn add(self,b:Self)->Self { Self{x:self.x+b.x,y:self.y+b.y,z:self.z+b.z} }
    fn sub(self,b:Self)->Self { Self{x:self.x-b.x,y:self.y-b.y,z:self.z-b.z} }
    fn mul(self,k:f32)->Self { Self{x:self.x*k,y:self.y*k,z:self.z*k} }
    fn dot(self,b:Self)->f32 { self.x*b.x+self.y*b.y+self.z*b.z }
    fn cross(self,b:Self)->Self { Self{x:self.y*b.z-self.z*b.y,y:self.z*b.x-self.x*b.z,z:self.x*b.y-self.y*b.x} }
    fn normalized(self)->Self { let l=self.dot(self).sqrt().max(1.0e-6); self.mul(1.0/l) }
    fn finite(self)->bool { self.x.is_finite()&&self.y.is_finite()&&self.z.is_finite() }
}
#[derive(Clone, Copy)]
enum Material { Solid, Wood, Rubber, Metal, KeyTop, Glyph }
#[derive(Clone, Copy)]
struct Vertex { p:V3, c:[f32;3] }
#[derive(Clone, Copy)]
struct Triangle { a:Vertex,b:Vertex,c:Vertex,material:Material }

fn tilted(x:f32,y:f32,z:f32)->V3 { V3{x,y,z:z-y*TILT} }
fn rgb(c:[u8;3])->[f32;3] { [c[0] as f32,c[1] as f32,c[2] as f32] }
fn mix(a:[f32;3],b:[f32;3],t:f32)->[f32;3] {
    [0,1,2].map(|i|a[i]*(1.0-t)+b[i]*t)
}
fn shade(c:[f32;3],k:f32)->[f32;3] { [c[0]*k,c[1]*k,c[2]*k] }
fn camera(v:V3,o:Orbit)->V3 {
    let (sy,cy)=o.yaw.sin_cos();
    let (sp,cp)=o.pitch.sin_cos();
    let x=v.x*cy-v.y*sy;
    let y=v.x*sy+v.y*cy;
    let yy=y*cp-v.z*sp;
    let zz=y*sp+v.z*cp;
    V3{x,y:yy,z:CAMERA_DISTANCE-zz}
}
fn project(v:V3,w:usize,h:usize,focal:f32)->Option<(f32,f32,f32)> {
    if !v.finite()||v.z<NEAR_Z { return None; }
    let x=w as f32*0.5+v.x*focal/v.z;
    let y=h as f32*0.5+v.y*focal/v.z;
    (x.is_finite()&&y.is_finite()).then_some((x,y,1.0/v.z))
}
fn push_tri(out:&mut Vec<Triangle>,a:V3,b:V3,c:V3,color:[f32;3],material:Material) {
    if a.finite()&&b.finite()&&c.finite() {
        let n=b.sub(a).cross(c.sub(a));
        if n.dot(n)>1.0e-9 {
            let v=Vertex{p:a,c:color};
            out.push(Triangle{a:v,b:Vertex{p:b,c:color},c:Vertex{p:c,c:color},material});
        }
    }
}
fn quad(out:&mut Vec<Triangle>,p:[V3;4],color:[f32;3],material:Material) {
    push_tri(out,p[0],p[1],p[2],color,material);
    push_tri(out,p[0],p[2],p[3],color,material);
}
fn box_mesh(out:&mut Vec<Triangle>,x0:f32,x1:f32,y0:f32,y1:f32,z0:f32,z1:f32,color:[f32;3],material:Material) {
    let a=tilted(x0,y0,z0);let b=tilted(x1,y0,z0);let c=tilted(x1,y1,z0);let d=tilted(x0,y1,z0);
    let e=tilted(x0,y0,z1);let f=tilted(x1,y0,z1);let g=tilted(x1,y1,z1);let h=tilted(x0,y1,z1);
    quad(out,[e,f,g,h],color,material);
    quad(out,[a,d,c,b],shade(color,0.55),material);
    quad(out,[a,b,f,e],shade(color,0.72),material);
    quad(out,[b,c,g,f],shade(color,0.88),material);
    quad(out,[c,d,h,g],shade(color,0.62),material);
    quad(out,[d,a,e,h],shade(color,0.78),material);
}
fn box_mesh_top_sides(out:&mut Vec<Triangle>,x0:f32,x1:f32,y0:f32,y1:f32,z0:f32,z1:f32,color:[f32;3],material:Material) {
    let a=tilted(x0,y0,z0);let b=tilted(x1,y0,z0);let c=tilted(x1,y1,z0);let d=tilted(x0,y1,z0);
    let e=tilted(x0,y0,z1);let f=tilted(x1,y0,z1);let g=tilted(x1,y1,z1);let h=tilted(x0,y1,z1);
    quad(out,[e,f,g,h],color,material);
    quad(out,[a,b,f,e],shade(color,0.72),material);
    quad(out,[b,c,g,f],shade(color,0.88),material);
    quad(out,[c,d,h,g],shade(color,0.62),material);
    quad(out,[d,a,e,h],shade(color,0.78),material);
}
fn rounded(cx:f32,cy:f32,hw:f32,hh:f32,r:f32,z:f32)->Vec<V3> {
    let corners=[(cx+hw-r,cy-hh+r,-90.0_f32),(cx+hw-r,cy+hh-r,0.0),
        (cx-hw+r,cy+hh-r,90.0),(cx-hw+r,cy-hh+r,180.0)];
    let mut v=Vec::with_capacity(4*(ROUND_SEGMENTS+1));
    for (x,y,start) in corners {
        for i in 0..=ROUND_SEGMENTS {
            let a=(start+i as f32*90.0/ROUND_SEGMENTS as f32).to_radians();
            v.push(tilted(x+r*a.cos(),y+r*a.sin(),z));
        }
    }
    v
}
fn ring_mesh(out:&mut Vec<Triangle>,outer:&[V3],inner:&[V3],color:[f32;3],material:Material) {
    for i in 0..outer.len() {
        let j=(i+1)%outer.len();
        quad(out,[outer[i],outer[j],inner[j],inner[i]],color,material);
    }
}
fn disk_mesh(out:&mut Vec<Triangle>,poly:&[V3],center:V3,color:[f32;3],material:Material) {
    for i in 0..poly.len() { push_tri(out,center,poly[i],poly[(i+1)%poly.len()],color,material); }
}
fn cylinder(out:&mut Vec<Triangle>,cx:f32,cy:f32,z0:f32,z1:f32,r:f32,segments:usize) {
    let mut lo=Vec::new();let mut hi=Vec::new();
    for i in 0..segments {
        let a=i as f32*std::f32::consts::TAU/segments as f32;
        lo.push(tilted(cx+r*a.cos(),cy+r*a.sin(),z0));
        hi.push(tilted(cx+(r-0.025)*a.cos(),cy+(r-0.025)*a.sin(),z1));
    }
    for i in 0..segments {
        let j=(i+1)%segments;
        let k=if i%4==0{1.45}else if i%2==0{0.82}else{0.48};
        quad(out,[lo[i],lo[j],hi[j],hi[i]],shade([74.0,80.0,91.0],k),Material::Metal);
    }
    disk_mesh(out,&hi,tilted(cx,cy,z1),[40.0,44.0,52.0],Material::Metal);
    let mut inner=Vec::new();
    for i in 0..segments {
        let a=i as f32*std::f32::consts::TAU/segments as f32;
        inner.push(tilted(cx+(r*0.48)*a.cos(),cy+(r*0.48)*a.sin(),z1+0.003));
    }
    ring_mesh(out,&hi,&inner,[91.0,98.0,109.0],Material::Metal);
    disk_mesh(out,&inner,tilted(cx,cy,z1+0.004),[29.0,32.0,38.0],Material::Metal);
}
fn label_for(s:&str)->&str {
    match s {"Backspace"=>"BS","CapsLock"=>"CAP","Insert"=>"INS","Delete"=>"DEL",
        "LShift"|"RShift"=>"SH","LCtrl"|"RCtrl"=>"CT","LWin"=>"WIN","LAlt"|"RAlt"=>"AL",
        "Left"=>"<","Right"=>">","Up"=>"^","Down"=>"v","PgUp"=>"PU","PgDn"=>"PD",
        "["=>"^¨","]"=>"+*","'"=>"´¨","\\"=>"< >","Space"=>"Space",_=>s}
}
fn iso_key_bounds(key:&KeyInfo)->(f32,f32,f32,f32) {
    match key.label.as_str() {
        "Enter" => (key.x,35.398,key.w,33.186),
        "\\" => (7.846,68.584,4.174,key.h),
        "LShift" => (key.x,key.y,7.346,key.h),
        _ => (key.x,key.y,key.w,key.h),
    }
}
fn glyph(c:char)->[u8;7] {
    match c.to_ascii_uppercase() {
        'A'=>[14,17,17,31,17,17,17],'B'=>[30,17,17,30,17,17,30],
        'C'=>[14,17,16,16,16,17,14],'D'=>[30,17,17,17,17,17,30],
        'E'=>[31,16,16,30,16,16,31],'F'=>[31,16,16,30,16,16,16],
        'G'=>[14,17,16,23,17,17,15],'H'=>[17,17,17,31,17,17,17],
        'I'=>[14,4,4,4,4,4,14],'J'=>[7,2,2,2,18,18,12],
        'K'=>[17,18,20,24,20,18,17],'L'=>[16,16,16,16,16,16,31],
        'M'=>[17,27,21,21,17,17,17],'N'=>[17,25,25,21,19,19,17],
        'O'=>[14,17,17,17,17,17,14],'P'=>[30,17,17,30,16,16,16],
        'Q'=>[14,17,17,17,21,18,13],'R'=>[30,17,17,30,20,18,17],
        'S'=>[15,16,16,14,1,1,30],'T'=>[31,4,4,4,4,4,4],
        'U'=>[17,17,17,17,17,17,14],'V'=>[17,17,17,17,17,10,4],
        'W'=>[17,17,17,21,21,21,10],'X'=>[17,17,10,4,10,17,17],
        'Y'=>[17,17,10,4,4,4,4],'Z'=>[31,1,2,4,8,16,31],
        'Ñ'=>[10,0,17,25,25,21,19],
        'Ç'=>[14,17,16,16,17,14,4],
        '['=>[14,8,8,8,8,8,14],']'=>[14,2,2,2,2,2,14],
        '/'=>[1,2,4,8,16,0,0],'\\'=>[16,8,4,2,1,0,0],
        ','=>[0,0,0,0,0,4,8],'.'=>[0,0,0,0,0,12,12],
        ';'=>[0,12,12,0,0,4,8],'\''=>[4,4,2,0,0,0,0],
        '+'=>[0,4,4,31,4,4,0],'*'=>[0,21,14,31,14,21,0],
        '´'=>[4,2,0,0,0,0,0],'¨'=>[10,0,0,0,0,0,0],
        '0'=>[14,17,19,21,25,17,14],'1'=>[4,12,4,4,4,4,14],
        '2'=>[14,17,1,2,4,8,31],'3'=>[30,1,1,14,1,1,30],
        '4'=>[2,6,10,18,31,2,2],'5'=>[31,16,16,30,1,1,30],
        '6'=>[14,16,16,30,17,17,14],'7'=>[31,1,2,4,8,8,8],
        '8'=>[14,17,17,14,17,17,14],'9'=>[14,17,17,15,1,1,14],
        '-'=>[0,0,0,31,0,0,0],'='=>[0,31,0,31,0,0,0],
        '<'=>[2,4,8,16,8,4,2],'>'=>[8,4,2,1,2,4,8],
        '^'=>[4,10,17,0,0,0,0],'v'=>[0,0,0,17,10,4,0],
        _=>[0;7]
    }
}
fn add_key_label(out:&mut Vec<Triangle>,cx:f32,cy:f32,kw:f32,kh:f32,z:f32,text:&str,color:[f32;3]) {
    if text.is_empty(){return;}
    let chars:Vec<char>=text.chars().take(5).collect();
    let cell=(kw*0.82/(chars.len() as f32*6.0)).min(kh*0.72/7.0).max(0.008);
    let total=chars.len() as f32*6.0*cell;
    let left=cx-total*0.5;
    let top=cy-3.5*cell;
    for (ci,ch) in chars.iter().enumerate() {
        let rows=glyph(*ch);
        for (ry,bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if bits & (1 << (4-rx))==0 {continue;}
                let x=left+(ci as f32*6.0+rx as f32)*cell;
                let y=top+ry as f32*cell;
                let zz=z+0.006;
                let p=[tilted(x,y,zz),tilted(x+cell*0.88,y,zz),tilted(x+cell*0.88,y+cell*0.88,zz),tilted(x,y+cell*0.88,zz)];
                quad(out,p,color,Material::Glyph);
            }
        }
    }
}
fn build_scene(keys:&[KeyInfo],colors:&[[u8;3]],table:bool)->(Vec<Triangle>,Vec<(V3,[f32;3],f32,f32)>) {
    let mut tris=Vec::with_capacity(1800);
    let mut emitters=Vec::with_capacity(keys.len());
    let bw=15.5_f32;let bh=bw/2.615;
    let x0=-bw*0.5-0.48;let x1=bw*0.5+0.48;
    let y0=-bh*0.5-0.43;let y1=bh*0.5+0.43;
    let bottom=-0.48_f32;let top=0.015_f32;let plate=-0.115_f32;
    if table {
        let tz=bottom-0.005;
        // Tablero completo, con canto visible y veta procedural aplicada en rasterización.
        box_mesh_top_sides(&mut tris,-11.2,11.2,-7.1,7.1,tz-0.18,tz,[111.0,75.0,49.0],Material::Wood);
        // Cuatro patas, unidas al tablero y extendidas hacia el suelo.
        for (x,y) in [(-9.8,-5.8),(9.8,-5.8),(-9.8,5.8),(9.8,5.8)] {
            box_mesh(&mut tris,x-0.34,x+0.34,y-0.34,y+0.34,tz-2.65,tz-0.16,[83.0,55.0,38.0],Material::Wood);
            box_mesh(&mut tris,x-0.40,x+0.40,y-0.40,y+0.40,tz-2.68,tz-2.58,[54.0,42.0,34.0],Material::Rubber);
        }
        // Travesaños que hacen que la mesa se lea como una estructura y no como un plano.
        box_mesh(&mut tris,-9.8,9.8,-5.95,-5.55,tz-1.65,tz-1.35,[75.0,49.0,35.0],Material::Wood);
        box_mesh(&mut tris,-9.8,9.8,5.55,5.95,tz-1.65,tz-1.35,[75.0,49.0,35.0],Material::Wood);
    }
    // Cuerpo redondeado: laterales, base y marco superior comparten el depth buffer.
    let outer_top=rounded(0.0,0.0,(x1-x0)*0.5,(y1-y0)*0.5,0.40,top);
    let outer_bottom=rounded(0.0,0.0,(x1-x0)*0.5,(y1-y0)*0.5,0.40,bottom);
    for i in 0..outer_top.len() {
        let j=(i+1)%outer_top.len();
        let k=0.78+(i%5) as f32*0.025;
        quad(&mut tris,[outer_top[i],outer_top[j],outer_bottom[j],outer_bottom[i]],shade([72.0,78.0,88.0],k),Material::Solid);
    }
    let outer=outer_top.clone();
    let inner=rounded(0.0,0.0,(x1-x0)*0.5-0.20,(y1-y0)*0.5-0.20,0.27,plate);
    ring_mesh(&mut tris,&outer,&inner,[34.0,38.0,46.0],Material::Solid);
    let c=tilted(0.0,0.0,plate);
    disk_mesh(&mut tris,&inner,c,[21.0,24.0,29.0],Material::Solid);
    // Underside lip and rubber feet.
    for (x,y) in [(-6.8,-2.8),(6.8,-2.8),(-6.8,2.8),(6.8,2.8)] {
        cylinder(&mut tris,x,y,bottom-0.16,bottom,0.24,12);
    }
    // Physical encoder knob, not a camera-facing sprite.
    let kx=bw*0.5-0.55;let ky=-bh*0.5+0.34;
    cylinder(&mut tris,kx,ky,top+0.025,top+0.24,0.38,32);
    // Status window and three inset lenses on the upper-right deck.
    let ix=bw*0.5-1.12;let iy=-0.34;
    for i in 0..3 {
        let x=ix;let y=iy+i as f32*0.38;
        let color=match i {0=>[92.0,28.0,25.0],1=>[65.0,205.0,116.0],_=>[75.0,190.0,105.0]};
        cylinder(&mut tris,x,y,top+0.006,top+0.018,0.045,12);
        let lens=rounded(x,y,0.055,0.055,0.035,top+0.021);
        disk_mesh(&mut tris,&lens,tilted(x,y,top+0.021),color,Material::Solid);
        let legend=match i {0=>"A",1=>"M",_=>"B"};
        let _=legend;
    }
    // Keycaps, all faces enter the same z-buffer. The labels are tiny polygons lying on each top.
    for (i,key) in keys.iter().enumerate() {
        let (kx,ky,kwp,khp)=iso_key_bounds(key);
        let cx=(kx+kwp*0.5)/100.0*bw-bw*0.5;
        let cy=(ky+khp*0.5)/100.0*bh-bh*0.5;
        let kw=kwp/100.0*bw;let kh=khp/100.0*bh;
        if !cx.is_finite()||!cy.is_finite()||kw<=0.0||kh<=0.0||kw>5.0||kh>3.0 {continue;}
        let row=(key.y/20.0).floor().clamp(0.0,4.0) as usize;
        let height=[0.34,0.37,0.40,0.43,0.45][row];
        let zb=plate+0.035;let zt=zb+height;
        let inset=(0.075_f32).min(kw*0.13).min(kh*0.13);
        let led=colors.get(i).copied().unwrap_or([0,0,0]);
        let (t,top_center)=if key.label=="Enter" {
            // ISO Enter: tramo superior derecho y tramo inferior de ancho completo.
            let x0=cx-kw*0.5; let x1=cx+kw*0.5;
            let y0=cy-kh*0.5; let y1=cy+kh*0.5;
            let ym=cy;
            let xm=x0+kw*0.38;
            let base_pts=[(xm,y0),(x1,y0),(x1,y1),(x0,y1),(x0,ym),(xm,ym)];
            let top_pts=[(xm+inset,y0+inset),(x1-inset,y0+inset),(x1-inset,y1-inset),
                (x0+inset,y1-inset),(x0+inset,ym-inset),(xm+inset,ym-inset)];
            let base:Vec<V3>=base_pts.iter().map(|(x,y)|tilted(*x,*y,zb)).collect();
            let top:Vec<V3>=top_pts.iter().map(|(x,y)|tilted(*x,*y,zt)).collect();
            for side in 0..6 {
                let next=(side+1)%6;
                quad(&mut tris,[base[side],base[next],top[next],top[side]],
                    shade([43.0,48.0,57.0],[0.56,0.40,0.32,0.49,0.40,0.56][side]),Material::Solid);
            }
            (top,(cx,cy-kh*0.25))
        } else {
            let b=[tilted(cx-kw*0.5,cy-kh*0.5,zb),tilted(cx+kw*0.5,cy-kh*0.5,zb),
                tilted(cx+kw*0.5,cy+kh*0.5,zb),tilted(cx-kw*0.5,cy+kh*0.5,zb)];
            let t=[tilted(cx-kw*0.5+inset,cy-kh*0.5+inset,zt),tilted(cx+kw*0.5-inset,cy-kh*0.5+inset,zt),
                tilted(cx+kw*0.5-inset,cy+kh*0.5-inset,zt),tilted(cx-kw*0.5+inset,cy+kh*0.5-inset,zt)];
            for side in 0..4 {
                let n=(side+1)%4;
                let factor=[0.56,0.40,0.32,0.49][side];
                quad(&mut tris,[b[side],b[n],t[n],t[side]],shade([43.0,48.0,57.0],factor),Material::Solid);
            }
            (t.to_vec(),(cx,cy))
        };
        let power=led[0].max(led[1]).max(led[2]) as f32/255.0;
        let light_key=key.label.chars().count()==1&&key.label.chars().next().unwrap_or(' ').is_ascii_alphanumeric()
            || matches!(key.label.as_str(),"Esc"|"Space"|"Left"|"Right"|"Up"|"Down"|"F1"|"F2"|"F3"|"F4"|"F9"|"F10"|"F11"|"F12");
        let base=if light_key {[158.0,164.0,172.0]}else{[37.0,41.0,48.0]};
        let rgb_led=[led[0] as f32,led[1] as f32,led[2] as f32];
        let emission=if power>0.008 {mix(base,rgb_led,(0.14+power.sqrt()*0.36).min(0.52))}else{base};
        if key.label=="Enter" {
            let mid_right=tilted(cx+kw*0.5-inset,cy,zt);
            quad(&mut tris,[t[0],t[1],mid_right,t[5]],emission,Material::KeyTop);
            quad(&mut tris,[t[4],mid_right,t[2],t[3]],emission,Material::KeyTop);
        } else {
            quad(&mut tris,[t[0],t[1],t[2],t[3]],emission,Material::KeyTop);
        }
        let _=(top_center,light_key);
        if power>0.012 {emitters.push((tilted(cx,cy,zb+0.08),rgb_led,power,kw.max(kh)*0.95));}
    }
    if table {
        // La mesa deja una zona libre a la derecha para incorporar el mouse más adelante.
        for tri in &mut tris {
            tri.a.p.x-=2.8;tri.b.p.x-=2.8;tri.c.p.x-=2.8;
        }
        for emitter in &mut emitters { emitter.0.x-=2.8; }
    }
    (tris,emitters)
}
fn edge(a:(f32,f32,f32),b:(f32,f32,f32),c:(f32,f32))->f32 {
    (c.0-a.0)*(b.1-a.1)-(c.1-a.1)*(b.0-a.0)
}
fn render(tris:&[Triangle],emitters:&[(V3,[f32;3],f32,f32)],orbit:Orbit,w:usize,h:usize,table:bool)->Vec<u8> {
    let mut color=vec![0u8;w*h*4];
    let t_raster = Instant::now();
    let mut depth=vec![f32::INFINITY;w*h];
    for y in 0..h { for x in 0..w {
        let i=(y*w+x)*4;color[i]=11;color[i+1]=15;color[i+2]=17;color[i+3]=255;
    }}
    let scale=if table {(w as f32*0.82/24.0).min(h as f32*0.74/9.5)}else{(w as f32*0.80/17.0).min(h as f32*0.72/7.5)};
    let focal=scale*CAMERA_DISTANCE*orbit.zoom;
    let light=V3{x:-0.42,y:0.62,z:0.66}.normalized();
    for tri in tris {
        let ca=camera(tri.a.p,orbit);let cb=camera(tri.b.p,orbit);let cc=camera(tri.c.p,orbit);
        let (Some(a),Some(b),Some(c))=(project(ca,w,h,focal),project(cb,w,h,focal),project(cc,w,h,focal)) else {continue;};
        let area=edge(a,b,(c.0,c.1));
        if !area.is_finite()||area.abs()<0.01 {continue;}
        let minx=a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
        let maxx=a.0.max(b.0).max(c.0).ceil().min((w-1) as f32) as usize;
        let miny=a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
        let maxy=a.1.max(b.1).max(c.1).ceil().min((h-1) as f32) as usize;
        if minx>maxx||miny>maxy {continue;}
        let normal=tri.b.p.sub(tri.a.p).cross(tri.c.p.sub(tri.a.p)).normalized();
        let diffuse=0.43+0.57*normal.dot(light).max(0.0);
        let view_normal=normal.dot(V3{x:0.0,y:0.0,z:1.0}).abs();
        let mut base=tri.a.c;
        let mut spec=0.0;
        match tri.material {
            Material::Wood=>{spec=0.025;}
            Material::Metal=>{spec=0.25;}
            Material::KeyTop=>{spec=0.11;}
            Material::Rubber=>{base=shade(base,0.72);}
            Material::Solid|Material::Glyph=>{}
        }
        for py in miny..=maxy { for px in minx..=maxx {
            let (wa,wb,wc,coverage)=if matches!(tri.material,Material::Glyph) {
                // Cuatro submuestras solo en los triángulos de las leyendas.
                // Su coste es pequeño frente a supersamplear todo el fotograma.
                let offsets=[(0.25,0.25),(0.75,0.25),(0.25,0.75),(0.75,0.75)];
                let mut sum=[0.0_f32;3];
                let mut count=0.0_f32;
                for (sx,sy) in offsets {
                    let sample=(px as f32+sx,py as f32+sy);
                    let x=edge(b,c,sample)/area;
                    let y=edge(c,a,sample)/area;
                    let z=1.0-x-y;
                    if x>=-0.0001&&y>=-0.0001&&z>=-0.0001 {
                        sum[0]+=x;sum[1]+=y;sum[2]+=z;count+=1.0;
                    }
                }
                if count==0.0 {continue;}
                (sum[0]/count,sum[1]/count,sum[2]/count,count*0.25)
            } else {
                let p=(px as f32+0.5,py as f32+0.5);
                let x=edge(b,c,p)/area;let y=edge(c,a,p)/area;let z=1.0-x-y;
                if x< -0.0001||y< -0.0001||z< -0.0001 {continue;}
                (x,y,z,1.0)
            };
            let invz=wa*a.2+wb*b.2+wc*c.2;
            if invz<=0.0 {continue;}
            let z=1.0/invz;
            let idx=py*w+px;
            if z>=depth[idx] {continue;}
            depth[idx]=z;
            let denom=invz.max(1.0e-8);
            // Interpolate in world space so procedural materials stay anchored
            // to the geometry while the camera orbits around the scene.
            let wx=(wa*tri.a.p.x*a.2+wb*tri.b.p.x*b.2+wc*tri.c.p.x*c.2)/denom;
            let wy=(wa*tri.a.p.y*a.2+wb*tri.b.p.y*b.2+wc*tri.c.p.y*c.2)/denom;
            let mut k=diffuse;
            let mut cval=base;
            if matches!(tri.material,Material::Wood) {
                // La veta corre a lo largo del tablero (eje X): las bandas varían
                // principalmente sobre Y, con una deformación suave para evitar
                // el aspecto de franjas rectas y repetidas.
                let warp=(wx*0.31).sin()*0.48+(wx*0.83).sin()*0.12;
                let broad=(wy*3.2+warp).sin()*0.052;
                let fine=(wy*8.5+warp*1.8).sin()*0.012;
                cval=shade(base,1.0+broad+fine);
                k=0.72+0.28*normal.dot(light).max(0.0);
            }
            let highlight=if spec>0.0 {spec*(0.35+0.65*view_normal)}else{0.0};
            let out=[(cval[0]*k+255.0*highlight).clamp(0.0,255.0) as u8,
                (cval[1]*k+255.0*highlight).clamp(0.0,255.0) as u8,
                (cval[2]*k+255.0*highlight).clamp(0.0,255.0) as u8];
            let o=idx*4;
            if coverage<0.999 {
                for ch in 0..3 {
                    color[o+ch]=(color[o+ch] as f32*(1.0-coverage)+out[ch] as f32*coverage).round() as u8;
                }
            } else {
                color[o]=out[0];color[o+1]=out[1];color[o+2]=out[2];
            }
        }}
    }
    perf_add(&P_RASTER, t_raster);
    let t_glow = Instant::now();
    add_glow(&mut color,w,h,emitters,orbit,focal);
    perf_add(&P_GLOW, t_glow);
    color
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
    if response.hovered() {
        ui.ctx().set_cursor_icon(if response.dragged(){egui::CursorIcon::Grabbing}else{egui::CursorIcon::Grab});
        let scroll=ui.input(|i|i.smooth_scroll_delta.y);
        if scroll.abs()>0.01 {orbit.zoom=(orbit.zoom*(scroll*0.0015).exp()).clamp(0.84,1.22);}
    }
    ui.ctx().data_mut(|d|d.insert_temp(id,orbit));
    let w=(rect.width().round() as usize).clamp(240,900);
    let h=(rect.height().round() as usize).clamp(180,600);
    let t = Instant::now();
    let (tris,emitters)=build_scene(keys,colors,table);
    perf_add(&P_BUILD, t);
    P_TRIS.store(tris.len() as u64, Relaxed);
    let pixels=render(&tris,&emitters,orbit,w,h,table);
    let t = Instant::now();
    let image=egui::ColorImage::from_rgba_unmultiplied([w,h],&pixels);
    let texture=ui.ctx().load_texture("k673-software-3d-frame",image,TextureOptions::LINEAR);
    ui.painter().image(texture.id(),rect,Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0)),Color32::WHITE);
    perf_add(&P_UPLOAD, t);
    let t = Instant::now();
    // Las leyendas se dibujan con la fuente vectorial de egui para evitar el bitmap 5x7.
    let scene_scale=if table {(w as f32*0.82/24.0).min(h as f32*0.74/9.5)}else{(w as f32*0.80/17.0).min(h as f32*0.72/7.5)};
    let focal=scene_scale*CAMERA_DISTANCE*orbit.zoom;
    let bw=15.5_f32;let bh=bw/2.615;
    for key in keys {
        let (kx,ky,kwp,khp)=iso_key_bounds(key);
        let cx=(kx+kwp*0.5)/100.0*bw-bw*0.5;
        let mut cy=(ky+khp*0.5)/100.0*bh-bh*0.5;
        if key.label=="Enter" { cy+=khp/100.0*bh*0.25; }
        if let Some((sx,sy,_))=project(camera(tilted(cx,cy,0.42),orbit),w,h,focal) {
            let px=rect.left()+sx/w as f32*rect.width();
            let py=rect.top()+sy/h as f32*rect.height();
            let label=label_for(&key.label);
            if !label.is_empty() {
                let projected_w=(kwp/100.0*bw*focal/CAMERA_DISTANCE).abs()*rect.width()/w as f32;
                let font=(projected_w/(label.chars().count().max(1) as f32*0.68)).clamp(6.0,12.0);
                ui.painter().text(Pos2::new(px,py),egui::Align2::CENTER_CENTER,label,
                    egui::FontId::proportional(font),Color32::from_rgb(208,212,218));
            }
        }
    }
    for (i,label) in ["A","M","B"].iter().enumerate() {
        let x=bw*0.5-1.12;let y=-0.34+i as f32*0.38;
        if let Some((sx,sy,_))=project(camera(tilted(x,y,0.05),orbit),w,h,focal) {
            let px=rect.left()+sx/w as f32*rect.width();
            let py=rect.top()+sy/h as f32*rect.height()-4.0;
            ui.painter().text(Pos2::new(px,py),egui::Align2::CENTER_BOTTOM,*label,
                egui::FontId::proportional(7.0),Color32::from_rgb(178,184,191));
        }
    }
    ui.painter().text(Pos2::new(rect.left()+12.0,rect.bottom()-10.0),egui::Align2::LEFT_BOTTOM,
        "ARRASTRAR · ORBITAR     RUEDA · ZOOM     DOBLE CLIC · RESTABLECER",
        egui::FontId::proportional(9.0),Color32::from_rgba_unmultiplied(205,211,216,165));
    perf_add(&P_TEXT, t);
    P_FRAMES.fetch_add(1, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_projection_is_finite_and_rejects_near_plane() {
        assert!(project(V3{x:0.0,y:0.0,z:0.1},300,200,250.0).is_none());
        assert!(project(V3{x:1.0,y:-1.0,z:25.0},300,200,250.0).is_some());
        let top=project(V3{x:0.0,y:-1.0,z:25.0},300,200,250.0).unwrap();
        let bottom=project(V3{x:0.0,y:1.0,z:25.0},300,200,250.0).unwrap();
        assert!(top.1<100.0 && bottom.1>100.0, "la fila superior debe quedar arriba de la inferior");
    }
    #[test]
    fn spanish_iso_enter_and_extra_key_have_distinct_positions() {
        let enter=KeyInfo{label:"Enter".into(),off:0,x:79.299,y:52.212,w:11.853,h:16.372};
        let extra=KeyInfo{label:"\\".into(),off:0,x:83.806,y:35.398,w:7.346,h:16.372};
        let eb=iso_key_bounds(&enter);
        let xb=iso_key_bounds(&extra);
        assert_eq!(eb,(79.299,35.398,11.853,33.186));
        assert_eq!(xb,(7.846,68.584,4.174,16.372));
    }
    #[test]
    fn rounded_chassis_has_smooth_perimeter() {
        let p=rounded(0.0,0.0,8.0,3.0,0.4,0.0);
        assert_eq!(p.len(),4*(ROUND_SEGMENTS+1));
        assert!(p.iter().all(|v|v.finite()));
    }
    #[test]
    fn software_depth_buffer_keeps_nearest_surface() {
        let near=V3{x:0.0,y:0.0,z:1.0};
        let far=V3{x:0.0,y:0.0,z:-1.0};
        assert!(camera(near,Orbit::default()).z<camera(far,Orbit::default()).z);
    }
    #[test]
    fn glyphs_are_defined_for_key_legends() {
        assert!(glyph('A').iter().any(|row|*row!=0));
        assert!(glyph('7').iter().any(|row|*row!=0));
        assert!(glyph('?').iter().all(|row|*row==0));
    }
}
