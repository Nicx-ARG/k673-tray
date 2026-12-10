//! Protocolo del K673SP por USB: la misma trama que usa la pagina web. Solo lo necesario para el modo en vivo.
use std::{thread::sleep, time::Duration};

pub const REPORT_ID: u8 = 6;
pub const FRAME_LEN: usize = 520;
pub const IDENTITY: [u8; 6] = [3, 0, 0, 0, 0, 0xba];
pub const KEYMAP_LEN: usize = 512;

/// Canal HID: `send` manda un feature report de 520 bytes (con Report ID), `recv` lee el feature report 6.
pub trait Hid {
    fn send(&mut self, frame: &[u8]) -> Result<(), String>;
    fn recv(&mut self) -> Result<Vec<u8>, String>;
    fn diagnostic_info(&self) -> String {
        "interfaz HID no especificada".into()
    }
}

#[derive(Clone, Copy)]
pub struct Query {
    pub cmd: u8,
    pub arg: u8,
    pub len: usize,
}
pub const IDENTITY_Q: Query = Query { cmd: 0x82, arg: 1, len: 6 };
pub const CONFIG_Q: Query = Query { cmd: 0x84, arg: 0, len: 128 };

/// Respuesta de keymap. `raw` conserva exactamente los bytes devueltos por HID
/// para poder diagnosticar firmwares que no usan el marcador esperado.
#[derive(Clone, Debug)]
pub struct KeymapReply {
    pub data: Vec<u8>,
    pub raw: Vec<u8>,
}

/// Consulta de solo lectura para el keymap de la familia CDevG5KB.
/// El soporte para la firma .BA del K673 no se presupone.
pub fn query_keymap_reply(h: &mut dyn Hid, layer: u8) -> Result<KeymapReply, String> {
    if layer > 1 {
        return Err("capa de teclado no válida".into());
    }
    let request = frame(0x83, layer, KEYMAP_LEN, &[]);
    let mut last = String::new();
    for _ in 0..3 {
        let result = h.send(&request).and_then(|_| {
            sleep(Duration::from_millis(50));
            h.recv()
        });
        match result.and_then(|raw| {
            decode_keymap_payload(layer, &raw)
                .map(|data| KeymapReply { data, raw })
        }) {
            Ok(reply) => return Ok(reply),
            Err(error) => {
                last = error;
                sleep(Duration::from_millis(40));
            }
        }
    }
    Err(format!("el firmware no confirmó la lectura de la capa {layer}: {last}"))
}

/// Consulta estricta: además de la cabecera y los 512 bytes, exige el marcador 5A A5.
pub fn query_keymap(h: &mut dyn Hid, layer: u8) -> Result<Vec<u8>, String> {
    let reply = query_keymap_reply(h, layer)?;
    if !keymap_has_marker(&reply.data) {
        return Err("el keymap no contiene el marcador 5A A5".into());
    }
    Ok(reply.data)
}

/// Valida cabecera y tamaño, pero conserva mapas sin marcador para diagnóstico.
/// Esta función no valida compatibilidad y nunca autoriza escrituras.
pub fn decode_keymap_payload(layer: u8, raw: &[u8]) -> Result<Vec<u8>, String> {
    if layer > 1 {
        return Err("capa de teclado no válida".into());
    }
    let expected = header(0x83, layer, KEYMAP_LEN);
    let mut prefixed = Vec::with_capacity(raw.len() + 1);
    prefixed.push(REPORT_ID);
    prefixed.extend_from_slice(raw);

    for candidate in [raw, prefixed.as_slice()] {
        if candidate.len() < 8 + KEYMAP_LEN || candidate[0] != REPORT_ID {
            continue;
        }
        if ![0x83, 0x03].contains(&candidate[1])
            || candidate[2..8] != expected[2..8]
        {
            continue;
        }
        return Ok(candidate[8..8 + KEYMAP_LEN].to_vec());
    }
    Err(format!("respuesta de keymap inválida o incompleta ({} bytes)", raw.len()))
}

/// Valida cabecera, tamaño y marcador final. No interpreta ni escribe el mapa.
pub fn decode_keymap(layer: u8, raw: &[u8]) -> Result<Vec<u8>, String> {
    let data = decode_keymap_payload(layer, raw)?;
    if !keymap_has_marker(&data) {
        return Err("el keymap no contiene el marcador 5A A5".into());
    }
    Ok(data)
}

pub fn keymap_has_marker(data: &[u8]) -> bool {
    data.len() == KEYMAP_LEN && data[KEYMAP_LEN - 2..] == [0x5a, 0xa5]
}

/// Cuenta entradas HID plausibles, sin interpretar el layout.
pub fn keymap_basic_key_count(data: &[u8]) -> usize {
    data.chunks_exact(4)
        .filter(|entry| entry[0] == 0 && entry[2] == 0 && (0x04..=0x73).contains(&entry[3]))
        .count()
}

fn header(cmd: u8, arg: u8, len: usize) -> [u8; 8] {
    [REPORT_ID, cmd, arg, 0, 1, 0, (len & 255) as u8, (len >> 8) as u8]
}
fn frame(cmd: u8, arg: u8, len: usize, data: &[u8]) -> Vec<u8> {
    let mut f = vec![0u8; FRAME_LEN];
    f[..8].copy_from_slice(&header(cmd, arg, len));
    f[8..8 + data.len()].copy_from_slice(data);
    f
}
pub fn has_marker(c: &[u8]) -> bool {
    c.len() == 128 && c[126] == 0x5a && c[127] == 0xa5
}

/// Acepta la respuesta con o sin Report ID y valida que repita la cabecera de la consulta.
pub fn decode(q: &Query, raw: &[u8]) -> Result<Vec<u8>, String> {
    let head = header(q.cmd, q.arg, q.len);
    let with_id: Vec<u8> = std::iter::once(REPORT_ID).chain(raw.iter().copied()).collect();
    for c in [raw, &with_id[..]] {
        if c.len() >= 8 + q.len && c[..8] == head {
            let d = c[8..8 + q.len].to_vec();
            if q.cmd == 0x84 && !has_marker(&d) {
                return Err("falta el marcador 5A A5 en la configuracion".into());
            }
            return Ok(d);
        }
    }
    Err(format!("respuesta incompleta o distinta de la consulta ({} bytes)", raw.len()))
}

/// Una consulta de solo lectura: se manda, se espera 50 ms y se lee. Hasta 4 intentos.
pub fn query(h: &mut dyn Hid, q: &Query) -> Result<Vec<u8>, String> {
    let f = frame(q.cmd, q.arg, q.len, &[]);
    let mut last = String::new();
    for _ in 0..4 {
        let r = h.send(&f).and_then(|_| {
            sleep(Duration::from_millis(50));
            h.recv()
        });
        match r.and_then(|raw| decode(q, &raw)) {
            Ok(d) => return Ok(d),
            Err(e) => {
                last = e;
                sleep(Duration::from_millis(40));
            }
        }
    }
    Err(last)
}

/// Escribe la configuracion (comando 04), relee y compara.
pub fn write_config_verified(h: &mut dyn Hid, data: &[u8]) -> Result<(), String> {
    if !has_marker(data) {
        return Err("bloque de configuracion sin marcador 5A A5".into());
    }
    h.send(&frame(0x04, 0, 128, data))?;
    sleep(Duration::from_millis(60));
    let back = query(h, &CONFIG_Q)?;
    if back != data {
        return Err("el teclado no confirmo la configuracion escrita".into());
    }
    Ok(())
}

/// Cuadro volatil (comando 08): R, G, B en el offset de cada tecla. No se relee ni se guarda.
pub fn send_stream(h: &mut dyn Hid, data: &[u8]) -> Result<(), String> {
    if data.len() != 378 {
        return Err("el cuadro debe tener 378 bytes".into());
    }
    h.send(&frame(0x08, 0, 378, data))
}

const LIVE_PATCH: [(usize, u8); 3] = [(9, 1), (10, 21), (59, 0x47)];
pub fn live_config(base: &[u8]) -> Result<Vec<u8>, String> {
    if !has_marker(base) {
        return Err("configuracion invalida".into());
    }
    let mut c = base.to_vec();
    for (i, v) in LIVE_PATCH {
        c[i] = v;
    }
    Ok(c)
}
pub fn is_live_patched(c: &[u8]) -> bool {
    c.len() == 128 && c[9] == 1 && c[10] == 21 && c[59] == 0x47
}

#[cfg(test)]
mod keymap_tests {
    use super::*;

    fn frame(layer: u8, marker: [u8; 2]) -> Vec<u8> {
        let mut response = vec![0u8; 8 + KEYMAP_LEN];
        response[..8].copy_from_slice(&header(0x83, layer, KEYMAP_LEN));
        response[8 + KEYMAP_LEN - 2..].copy_from_slice(&marker);
        response
    }

    #[test]
    fn accepts_a_valid_base_keymap() {
        let response = frame(0, [0x5a, 0xa5]);
        assert_eq!(decode_keymap(0, &response).unwrap().len(), KEYMAP_LEN);
    }

    #[test]
    fn rejects_a_keymap_without_the_firmware_marker() {
        let response = frame(1, [0, 0]);
        assert!(decode_keymap(1, &response).unwrap_err().contains("5A A5"));
    }

    #[test]
    fn rejects_a_layer_mismatch() {
        let response = frame(0, [0x5a, 0xa5]);
        assert!(decode_keymap(1, &response).is_err());
    }

    #[test]
    fn diagnostic_decoder_keeps_a_header_valid_map_without_the_marker() {
        let response = frame(1, [0, 0]);
        let decoded = decode_keymap_payload(1, &response).unwrap();
        assert_eq!(decoded.len(), KEYMAP_LEN);
        assert!(!keymap_has_marker(&decoded));
        assert!(decode_keymap(1, &response).unwrap_err().contains("5A A5"));
    }

}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::{Arc, Mutex};
    pub struct State {
        pub config: Vec<u8>,
        pub frames: usize,
        pub config_writes: usize,
        pub last_frame: Vec<u8>,
        pending: Option<Vec<u8>>,
    }
    #[derive(Clone)]
    pub struct FakeKb(pub Arc<Mutex<State>>);
    impl FakeKb {
        pub fn new() -> FakeKb {
            let mut config = vec![0x24u8; 128];
            config[126] = 0x5a;
            config[127] = 0xa5;
            config[9] = 0;
            config[10] = 2;
            config[59] = 0x07;
            FakeKb(Arc::new(Mutex::new(State { config, frames: 0, config_writes: 0, last_frame: vec![], pending: None })))
        }
    }
    impl Hid for FakeKb {
        fn send(&mut self, f: &[u8]) -> Result<(), String> {
            assert_eq!(f.len(), FRAME_LEN);
            let mut s = self.0.lock().unwrap();
            match f[1] {
                c if c & 0x80 != 0 => s.pending = Some(f.to_vec()),
                0x04 => {
                    s.config = f[8..136].to_vec();
                    s.config_writes += 1;
                }
                0x08 => {
                    s.frames += 1;
                    s.last_frame = f[8..386].to_vec();
                }
                _ => return Err("comando fuera de la lista blanca".into()),
            }
            Ok(())
        }
        fn recv(&mut self) -> Result<Vec<u8>, String> {
            let s = self.0.lock().unwrap();
            let p = s.pending.clone().ok_or("nada que leer")?;
            let len = p[6] as usize | (p[7] as usize) << 8;
            let mut out = p[..8].to_vec();
            match p[1] {
                0x82 => out.extend_from_slice(&IDENTITY),
                0x84 => out.extend_from_slice(&s.config),
                _ => return Err("consulta desconocida".into()),
            }
            assert_eq!(out.len(), 8 + len);
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeKb;
    use super::*;

    #[test]
    fn identity_and_config_roundtrip() {
        let mut kb = FakeKb::new();
        assert_eq!(query(&mut kb, &IDENTITY_Q).unwrap(), IDENTITY);
        let cfg = query(&mut kb, &CONFIG_Q).unwrap();
        assert!(has_marker(&cfg));
    }
    #[test]
    fn decode_accepts_with_and_without_report_id() {
        let q = IDENTITY_Q;
        let mut r = header(q.cmd, q.arg, q.len).to_vec();
        r.extend_from_slice(&IDENTITY);
        assert_eq!(decode(&q, &r).unwrap(), IDENTITY);
        assert_eq!(decode(&q, &r[1..]).unwrap(), IDENTITY);
        assert!(decode(&q, &r[..10]).is_err());
        assert!(decode(&q, &[0u8; 520]).is_err());
    }
    #[test]
    fn config_needs_marker() {
        let mut r = header(0x84, 0, 128).to_vec();
        r.extend_from_slice(&[0u8; 128]);
        assert!(decode(&CONFIG_Q, &r).is_err());
    }
    #[test]
    fn live_config_changes_only_three_bytes() {
        let mut base = vec![0x24u8; 128];
        base[126] = 0x5a;
        base[127] = 0xa5;
        let c = live_config(&base).unwrap();
        let diff: Vec<usize> = (0..128).filter(|&i| c[i] != base[i]).collect();
        assert_eq!(diff, vec![9, 10, 59]);
        assert!(is_live_patched(&c) && !is_live_patched(&base));
        assert!(live_config(&[0u8; 128]).is_err());
    }
    #[test]
    fn write_config_is_verified_and_stream_checks_length() {
        let mut kb = FakeKb::new();
        let mut c = query(&mut kb, &CONFIG_Q).unwrap();
        c[58] = 3;
        write_config_verified(&mut kb, &c).unwrap();
        assert_eq!(kb.0.lock().unwrap().config[58], 3);
        assert!(write_config_verified(&mut kb, &[0u8; 128]).is_err());
        assert!(send_stream(&mut kb, &[0u8; 377]).is_err());
        send_stream(&mut kb, &[0u8; 378]).unwrap();
        assert_eq!(kb.0.lock().unwrap().frames, 1);
    }
}
