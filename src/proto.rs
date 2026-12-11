//! Protocolo del K673SP por USB: la misma trama que usa la pagina web. Solo lo necesario para el modo en vivo.
use std::{thread::sleep, time::Duration};

pub const REPORT_ID: u8 = 6;
pub const FRAME_LEN: usize = 520;
pub const IDENTITY: [u8; 6] = [3, 0, 0, 0, 0, 0xba];
pub const KEYMAP_SLOTS: usize = 144;
pub const KEYMAP_ENTRY_LEN: usize = 4;
pub const KEYMAP_LAYER_COUNT: u8 = 4;
pub const KEYMAP_LEN: usize = KEYMAP_SLOTS * KEYMAP_ENTRY_LEN;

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

/// Rechaza otros dispositivos que compartan VID/PID pero no la firma del K673SP.
pub fn validate_identity(bytes: &[u8]) -> Result<(), String> {
    if bytes != IDENTITY {
        let actual = bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ");
        let expected = IDENTITY.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ");
        return Err(format!("identidad de firmware no compatible: [{actual}], se esperaba [{expected}]"));
    }
    Ok(())
}

/// Respuesta de keymap. `raw` conserva exactamente los bytes devueltos por HID
/// para poder diagnosticar firmwares que no usan el marcador esperado.
#[derive(Clone, Debug)]
pub struct KeymapReply {
    pub data: Vec<u8>,
    pub raw: Vec<u8>,
}

/// Lectura USB cableada CDevG5KB. El driver oficial fragmenta matrices en bloques
/// de hasta 512 bytes y procesa cuatro capas. Se intenta primero el máximo de
/// 576 bytes; si el firmware solo entrega el bloque histórico de 504 bytes,
/// se conserva ese volcado como fallback de diagnóstico. Nunca escribe datos.
pub fn query_keymap_reply(h: &mut dyn Hid, layer: u8) -> Result<KeymapReply, String> {
    if layer >= KEYMAP_LAYER_COUNT {
        return Err("capa de teclado no válida".into());
    }
    match read_keymap_len(h, layer, KEYMAP_LEN) {
        Ok(reply) => Ok(reply),
        Err(full_error) if KEYMAP_LEN != 504 => {
            read_keymap_len(h, layer, 504).map_err(|fallback_error| {
                format!("lectura de 576 bytes: {full_error}; fallback 504: {fallback_error}")
            })
        }
        Err(error) => Err(error),
    }
}

fn read_keymap_len(h: &mut dyn Hid, layer: u8, len: usize) -> Result<KeymapReply, String> {
    let mut data = Vec::with_capacity(len);
    let mut raw_all = Vec::new();
    let packets = len.div_ceil(512);
    for index in 0..packets {
        let offset = index * 512;
        let chunk = (len - offset).min(512);
        let request = keymap_frame(layer, len, packets, index, chunk);
        let mut last = String::new();
        let mut packet_data = None;
        for _ in 0..3 {
            let result = h.send(&request).and_then(|_| {
                sleep(Duration::from_millis(20));
                h.recv()
            });
            match result.and_then(|raw| {
                decode_keymap_packet(layer, len, packets, index, chunk, &raw)
                    .map(|payload| (raw, payload))
            }) {
                Ok((raw, payload)) => {
                    raw_all.extend_from_slice(&raw);
                    packet_data = Some(payload);
                    break;
                }
                Err(error) => {
                    last = error;
                    sleep(Duration::from_millis(70));
                }
            }
        }
        let payload = packet_data.ok_or_else(|| {
            format!("paquete {}/{} de capa {layer}: {last}", index + 1, packets)
        })?;
        data.extend_from_slice(&payload);
    }
    Ok(KeymapReply { data, raw: raw_all })
}

/// Construye tramas candidatas para SetMatrix (0x03), sin enviarlas al HID.
/// La fragmentación replica el formato observado en GetMatrix (0x83), pero
/// la aceptación del firmware y la semántica de escritura siguen sin verificarse.
/// Esta función es deliberadamente un planificador offline, no una ruta de escritura.
pub fn plan_keymap_write(layer: u8, data: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    if layer >= KEYMAP_LAYER_COUNT {
        return Err("capa de teclado no válida".into());
    }
    if data.is_empty() || data.len() > KEYMAP_LEN || data.len() % KEYMAP_ENTRY_LEN != 0 {
        return Err(format!("matriz de escritura inválida: {} bytes (se esperan 4..576, múltiplo de 4)", data.len()));
    }
    let packets = data.len().div_ceil(512);
    let mut frames = Vec::with_capacity(packets);
    for (index, chunk_data) in data.chunks(512).enumerate() {
        let mut frame = vec![0u8; FRAME_LEN];
        frame[..8].copy_from_slice(&[
            REPORT_ID, 0x03, layer, 0, packets as u8, index as u8,
            (chunk_data.len() & 0xff) as u8,
            ((chunk_data.len() >> 8) & 0xff) as u8,
        ]);
        frame[8..8 + chunk_data.len()].copy_from_slice(chunk_data);
        frames.push(frame);
    }
    Ok(frames)
}

fn keymap_frame(layer: u8, total_len: usize, packets: usize, index: usize, chunk: usize) -> Vec<u8> {
    let mut f = vec![0u8; FRAME_LEN];
    f[..8].copy_from_slice(&[
        REPORT_ID, 0x83, layer, 0, packets as u8, index as u8,
        (chunk & 0xff) as u8, ((chunk >> 8) & 0xff) as u8,
    ]);
    let _ = total_len;
    f
}

fn decode_keymap_packet(
    layer: u8, _total_len: usize, packets: usize, index: usize, chunk: usize, raw: &[u8],
) -> Result<Vec<u8>, String> {
    let mut prefixed = Vec::with_capacity(raw.len() + 1);
    prefixed.push(REPORT_ID);
    prefixed.extend_from_slice(raw);
    for candidate in [raw, prefixed.as_slice()] {
        if candidate.len() < 8 + chunk || candidate[0] != REPORT_ID { continue; }
        if candidate[1] != 0x83 || candidate[2] != layer || candidate[3] != 0
            || candidate[4] != packets as u8 || candidate[5] != index as u8
            || candidate[6] as usize | ((candidate[7] as usize) << 8) != chunk
        { continue; }
        return Ok(candidate[8..8 + chunk].to_vec());
    }
    Err(format!("respuesta incompleta o cabecera distinta ({} bytes)", raw.len()))
}

/// Decodificador de compatibilidad para volcados de una sola trama.
/// No interpreta los cuatro bytes de cada entrada.
pub fn decode_keymap_payload(layer: u8, raw: &[u8]) -> Result<Vec<u8>, String> {
    if layer >= KEYMAP_LAYER_COUNT { return Err("capa de teclado no válida".into()); }
    decode_keymap_packet(layer, 504, 1, 0, 504, raw)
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

    fn response(layer: u8, len: usize) -> Vec<u8> {
        let mut r = vec![0u8; 8 + len];
        r[..8].copy_from_slice(&[REPORT_ID, 0x83, layer, 0, 1, 0, (len & 255) as u8, (len >> 8) as u8]);
        r
    }

    #[test]
    fn official_matrix_capacity_is_144_four_byte_slots() {
        assert_eq!(KEYMAP_LEN, 576);
        assert_eq!(KEYMAP_SLOTS * KEYMAP_ENTRY_LEN, KEYMAP_LEN);
        assert_eq!(KEYMAP_LAYER_COUNT, 4);
    }

    #[test]
    fn accepts_504_byte_observed_fallback() {
        let r = response(0, 504);
        assert_eq!(decode_keymap_payload(0, &r).unwrap().len(), 504);
    }

    #[test]
    fn decodes_both_fragments_of_a_576_byte_matrix() {
        let first = {
            let mut r = vec![0u8; 8 + 512];
            r[..8].copy_from_slice(&[REPORT_ID, 0x83, 2, 0, 2, 0, 0, 2]);
            r
        };
        let second = {
            let mut r = vec![0u8; 8 + 64];
            r[..8].copy_from_slice(&[REPORT_ID, 0x83, 2, 0, 2, 1, 64, 0]);
            r
        };
        assert_eq!(decode_keymap_packet(2, 576, 2, 0, 512, &first).unwrap().len(), 512);
        assert_eq!(decode_keymap_packet(2, 576, 2, 1, 64, &second).unwrap().len(), 64);
    }

    #[test]
    fn write_planner_builds_offline_504_byte_single_frame() {
        let payload: Vec<u8> = (0..504).map(|n| (n % 251) as u8).collect();
        let frames = plan_keymap_write(1, &payload).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].len(), FRAME_LEN);
        assert_eq!(&frames[0][..8], &[REPORT_ID, 0x03, 1, 0, 1, 0, 0xf8, 0x01]);
        assert_eq!(&frames[0][8..512], &payload);
        assert!(frames[0][512..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn write_planner_fragments_576_bytes_without_changing_payload() {
        let payload: Vec<u8> = (0..576).map(|n| (n % 251) as u8).collect();
        let frames = plan_keymap_write(3, &payload).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(&frames[0][..8], &[REPORT_ID, 0x03, 3, 0, 2, 0, 0, 2]);
        assert_eq!(&frames[1][..8], &[REPORT_ID, 0x03, 3, 0, 2, 1, 64, 0]);
        let reconstructed: Vec<u8> = frames.iter().flat_map(|frame| {
            let len = frame[6] as usize | ((frame[7] as usize) << 8);
            frame[8..8 + len].iter().copied()
        }).collect();
        assert_eq!(reconstructed, payload);
        assert!(frames.iter().all(|frame| frame.len() == FRAME_LEN));
    }

    #[test]
    fn write_planner_rejects_invalid_layer_and_payload_lengths() {
        assert!(plan_keymap_write(4, &[0; 4]).is_err());
        assert!(plan_keymap_write(0, &[]).is_err());
        assert!(plan_keymap_write(0, &[0; 3]).is_err());
        assert!(plan_keymap_write(0, &[0; 580]).is_err());
    }

    #[test]
    fn rejects_layer_and_packet_mismatches() {
        let r = response(0, 504);
        assert!(decode_keymap_payload(1, &r).is_err());
        assert!(decode_keymap_packet(0, 576, 2, 1, 64, &r).is_err());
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
mod keymap_transport_tests {
    use super::*;

    struct FakeKeymap {
        data: Vec<u8>,
        reject_chunks_over: Option<usize>,
        pending: Option<Vec<u8>>,
        sent: Vec<Vec<u8>>,
    }

    impl FakeKeymap {
        fn new(data: Vec<u8>, reject_chunks_over: Option<usize>) -> Self {
            Self { data, reject_chunks_over, pending: None, sent: Vec::new() }
        }
    }

    impl Hid for FakeKeymap {
        fn send(&mut self, frame: &[u8]) -> Result<(), String> {
            if frame.len() != FRAME_LEN || frame[1] != 0x83 {
                return Err("consulta de keymap inesperada".into());
            }
            self.sent.push(frame.to_vec());
            self.pending = Some(frame.to_vec());
            Ok(())
        }

        fn recv(&mut self) -> Result<Vec<u8>, String> {
            let request = self.pending.take().ok_or("sin consulta pendiente")?;
            let chunk = request[6] as usize | ((request[7] as usize) << 8);
            if self.reject_chunks_over.is_some_and(|limit| chunk > limit) {
                return Err("el firmware simulado rechaza el tamaño solicitado".into());
            }
            let index = request[5] as usize;
            let offset = index * 512;
            let end = offset + chunk;
            if end > self.data.len() {
                return Err("la matriz simulada no contiene el fragmento".into());
            }
            let mut response = request[..8].to_vec();
            response.extend_from_slice(&self.data[offset..end]);
            Ok(response)
        }
    }

    #[test]
    fn reads_576_byte_matrix_as_512_and_64_byte_packets() {
        let expected: Vec<u8> = (0..576).map(|index| (index % 251) as u8).collect();
        let mut device = FakeKeymap::new(expected.clone(), None);
        let reply = query_keymap_reply(&mut device, 3).unwrap();
        assert_eq!(reply.data, expected);
        assert_eq!(device.sent.len(), 2);
        assert_eq!(&device.sent[0][..8], &[REPORT_ID, 0x83, 3, 0, 2, 0, 0, 2]);
        assert_eq!(&device.sent[1][..8], &[REPORT_ID, 0x83, 3, 0, 2, 1, 64, 0]);
    }

    #[test]
    fn falls_back_to_observed_504_byte_matrix_when_576_is_rejected() {
        let expected: Vec<u8> = (0..504).map(|index| (index % 251) as u8).collect();
        let mut device = FakeKeymap::new(expected.clone(), Some(504));
        let reply = query_keymap_reply(&mut device, 0).unwrap();
        assert_eq!(reply.data, expected);
        assert_eq!(device.sent.last().unwrap()[4], 1);
        assert_eq!(device.sent.last().unwrap()[6] as usize
            | ((device.sent.last().unwrap()[7] as usize) << 8), 504);
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeKb;
    use super::*;

    #[test]
    fn identity_validation_requires_the_exact_k673_ba_signature() {
        assert!(validate_identity(&IDENTITY).is_ok());
        assert!(validate_identity(&[3, 0, 0, 0, 0, 0xbb]).is_err());
        assert!(validate_identity(&[3, 0, 0, 0, 0]).is_err());
    }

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
