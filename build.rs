use std::{env, fs, path::PathBuf, process::Command};

fn make_icon() -> Vec<u8> {
    const N: usize = 32;
    let mut pixels = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let edge = 3.0;
            let cx = fx.clamp(edge, 32.0 - edge);
            let cy = fy.clamp(edge, 32.0 - edge);
            let dx = fx - cx;
            let dy = fy - cy;
            let inside = dx * dx + dy * dy <= edge * edge;
            if inside {
                let i = ((N - 1 - y) * N + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[22, 24, 25, 255]);
            }
            let dx = fx - 15.5;
            let dy = fy - 15.5;
            let radius = (dx * dx + dy * dy).sqrt();
            let ring = (radius - 10.0).abs() <= 1.25;
            let center = radius <= 2.1;
            if ring || center {
                let i = ((N - 1 - y) * N + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[112, 166, 203, 255]);
            }
        }
    }

    let mut dib = Vec::with_capacity(40 + pixels.len() + 128);
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(N as i32).to_le_bytes());
    dib.extend_from_slice(&((N * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&pixels);
    dib.extend(std::iter::repeat(0u8).take(N * 4));

    let mut ico = Vec::with_capacity(22 + dib.len());
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&[N as u8, N as u8, 0, 0]);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(dib.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&dib);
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