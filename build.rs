use std::{env, fs, path::PathBuf, process::Command};

fn rgb_from_hue(h: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let x = (1.0 - (h.rem_euclid(2.0) - 1.0).abs()) * 255.0;
    let (r, g, b) = match h as u32 {
        0 => (255.0, x, 0.0),
        1 => (x, 255.0, 0.0),
        2 => (0.0, 255.0, x),
        3 => (0.0, x, 255.0),
        4 => (x, 0.0, 255.0),
        _ => (255.0, 0.0, x),
    };
    [r as u8, g as u8, b as u8]
}

fn make_icon() -> Vec<u8> {
    const SIZES: [usize; 7] = [16, 24, 32, 48, 64, 128, 256];

    fn make_image(size: usize) -> Vec<u8> {
        let mut pixels = vec![0u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                // Mismo círculo RGB y centro blanco que el icono visible de la app.
                let dx = x as f32 + 0.5 - (size as f32 - 1.0) / 2.0;
                let dy = y as f32 + 0.5 - (size as f32 - 1.0) / 2.0;
                let scale = size as f32 / 64.0;
                let radius = (dx * dx + dy * dy).sqrt() / scale;
                let angle = dy.atan2(dx) / (2.0 * std::f32::consts::PI);
                let ring_alpha = ((1.0 - (radius - 22.0).abs() / 5.0).clamp(0.0, 1.0) * 255.0) as u8;
                let core_alpha = ((5.0 - radius).clamp(0.0, 1.0) * 255.0) as u8;
                let (color, alpha) = if ring_alpha > 0 {
                    (rgb_from_hue(angle), ring_alpha)
                } else if core_alpha > 0 {
                    ([245, 239, 226], core_alpha)
                } else {
                    ([0, 0, 0], 0)
                };

                // DIB de Windows: BGRA y filas de abajo hacia arriba.
                let index = ((size - 1 - y) * size + x) * 4;
                pixels[index..index + 4].copy_from_slice(&[color[2], color[1], color[0], alpha]);
            }
        }

        let mask_stride = (size + 31) / 32 * 4;
        let mut dib = Vec::with_capacity(40 + pixels.len() + mask_stride * size);
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&(size as i32).to_le_bytes());
        dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
        dib.extend_from_slice(&0i32.to_le_bytes());
        dib.extend_from_slice(&0i32.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&pixels);
        // Máscara AND sin recortes: la transparencia ya está definida por el alfa.
        dib.extend(std::iter::repeat(0u8).take(mask_stride * size));
        dib
    }

    let images: Vec<Vec<u8>> = SIZES.iter().map(|&size| make_image(size)).collect();
    let directory_size = 6 + 16 * images.len();
    let total_size = directory_size + images.iter().map(Vec::len).sum::<usize>();
    let mut ico = Vec::with_capacity(total_size);
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut offset = directory_size as u32;
    for (size, image) in SIZES.iter().zip(&images) {
        let dimension = if *size == 256 { 0 } else { *size as u8 };
        ico.extend_from_slice(&[dimension, dimension, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(image.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += image.len() as u32;
    }
    for image in images {
        ico.extend_from_slice(&image);
    }
    ico
}
fn find_rc() -> PathBuf {
    if let Ok(output) = Command::new("where.exe").arg("rc.exe").output() {
        if output.status.success() {
            if let Some(path) = String::from_utf8_lossy(&output.stdout).lines().next() {
                return PathBuf::from(path.trim());
            }
        }
    }

    let root = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits").join("10").join("bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(root).expect("no se encontró Windows SDK")
        .filter_map(Result::ok).map(|entry| entry.path()).collect();
    versions.sort();
    versions.reverse();
    for version in versions {
        let candidate = version.join("x64").join("rc.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("no se encontró rc.exe en Windows SDK");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon_path = out.join("k673-app.ico");
    fs::write(&icon_path, make_icon()).expect("no se pudo generar el icono .ico");
    let rc_path = out.join("k673-app.rc");
    let res_path = out.join("k673-app.res");
    let icon_for_rc = icon_path.to_string_lossy().replace('\\', "\\\\");
    fs::write(&rc_path, format!("IDI_ICON1 ICON \"{icon_for_rc}\"\n"))
        .expect("no se pudo generar el recurso de Windows");

    let status = Command::new(find_rc())
        .arg("/nologo")
        .arg(format!("/fo{}", res_path.display()))
        .arg(&rc_path)
        .status()
        .expect("no se pudo ejecutar el compilador de recursos de Windows");
    assert!(status.success(), "rc.exe no pudo compilar el icono de la aplicación");
    println!("cargo:rustc-link-arg={}", res_path.display());
}
