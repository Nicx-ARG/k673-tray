//! Decodificación conservadora de entradas de matriz del K673 cableado.
//!
//! El formato de 4 bytes procede del análisis estático de CDevG5KB::EncodeKey.
//! Se conserva siempre el registro original. Las variantes no reconocidas se
//! presentan como datos crudos, nunca se convierten en una asignación inventada.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawEntry(pub [u8; 4]);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyAction {
    HidKey { modifier: u8, usage: u8, second_usage: u8 },
    Consumer { usage: u16 },
    Mouse { button: u8, mode: u8, value: u8 },
    Macro { loop_mode: u8, repeat_count: u8, index: u8 },
    Special { kind: u8, subtype: u8, param: u8 },
    System { kind: u8, subtype: u8, code: u8 },
    Raw { kind: u8, bytes: [u8; 4] },
    Empty,
}

impl RawEntry {
    pub fn decode(self) -> KeyAction {
        let [kind, a, b, c] = self.0;
        match kind {
            0x00 if a == 0 && b == 0 && c == 0 => KeyAction::Empty,
            0x00 => KeyAction::HidKey { modifier: a, second_usage: b, usage: c },
            0x01 => KeyAction::Mouse { button: a, mode: b, value: c },
            0x02 => KeyAction::Consumer { usage: u16::from_be_bytes([b, c]) },
            0x03 => KeyAction::Macro { loop_mode: a, repeat_count: b, index: c },
            0x05 | 0x08 | 0x0e => KeyAction::Special { kind, subtype: a, param: b },
            0x06 | 0x07 | 0x10 => KeyAction::System { kind, subtype: a, code: b },
            _ => KeyAction::Raw { kind, bytes: self.0 },
        }
    }
}

/// Documento de edición en memoria. No contiene un handle HID ni métodos de escritura.
/// Mantiene los bytes desconocidos para permitir una futura edición sin destruir datos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeymapDocument {
    pub layers: Vec<Vec<RawEntry>>,
}

impl KeymapDocument {
    pub fn from_layers(raw_layers: &[Vec<u8>]) -> Result<Self, String> {
        if raw_layers.is_empty() || raw_layers.len() > 4 {
            return Err("el documento debe contener entre 1 y 4 capas".into());
        }
        let layers = raw_layers.iter()
            .map(|bytes| decode_matrix(bytes))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { layers })
    }

    pub fn set_raw_entry(&mut self, layer: usize, matrix_index: usize, entry: RawEntry) -> Result<(), String> {
        let target = self.layers.get_mut(layer).ok_or("capa fuera de rango")?;
        let slot = target.get_mut(matrix_index).ok_or("matrix_index fuera de rango")?;
        *slot = entry;
        Ok(())
    }

    pub fn serialize_layer(&self, layer: usize) -> Result<Vec<u8>, String> {
        let entries = self.layers.get(layer).ok_or("capa fuera de rango")?;
        let mut bytes = Vec::with_capacity(entries.len() * 4);
        for entry in entries { bytes.extend_from_slice(&entry.0); }
        Ok(bytes)
    }
}

/// Cuenta tipos de registro para el diagnóstico. No infiere nombres de teclas.
pub fn summarize(entries: &[RawEntry]) -> String {
    let mut hid = 0usize;
    let mut consumer = 0usize;
    let mut mouse = 0usize;
    let mut macros = 0usize;
    let mut special = 0usize;
    let mut system = 0usize;
    let mut empty = 0usize;
    let mut raw = 0usize;
    for entry in entries {
        match entry.decode() {
            KeyAction::HidKey { .. } => hid += 1,
            KeyAction::Consumer { .. } => consumer += 1,
            KeyAction::Mouse { .. } => mouse += 1,
            KeyAction::Macro { .. } => macros += 1,
            KeyAction::Special { .. } => special += 1,
            KeyAction::System { .. } => system += 1,
            KeyAction::Empty => empty += 1,
            KeyAction::Raw { .. } => raw += 1,
        }
    }
    format!("registros={} HID={} consumer={} mouse={} macros={} especiales={} sistema={} vacíos={} desconocidos={}",
        entries.len(), hid, consumer, mouse, macros, special, system, empty, raw)
}

/// Lee una matriz de entradas DWORD little-endian. El índice del elemento
/// coincide con el matrix_index, no con la posición visual de una tecla.
pub fn decode_matrix(bytes: &[u8]) -> Result<Vec<RawEntry>, String> {
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return Err(format!("longitud de matriz inválida: {} bytes", bytes.len()));
    }
    Ok(bytes.chunks_exact(4)
        .map(|chunk| RawEntry([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_roundtrips_all_layers_and_preserves_unknown_records() {
        let mut base = vec![0u8; 504];
        base[..4].copy_from_slice(&[0x77, 1, 2, 3]);
        let fn_layer = vec![0u8; 504];
        let doc = KeymapDocument::from_layers(&[base.clone(), fn_layer]).unwrap();
        assert_eq!(doc.serialize_layer(0).unwrap(), base);
        assert_eq!(doc.layers[0][0].decode(), KeyAction::Raw { kind: 0x77, bytes: [0x77, 1, 2, 3] });
    }

    #[test]
    fn document_edits_only_the_selected_matrix_slot() {
        let mut doc = KeymapDocument::from_layers(&[vec![0; 504], vec![0; 504]]).unwrap();
        doc.set_raw_entry(1, 4, RawEntry([0, 1, 0, 6])).unwrap();
        assert_eq!(doc.layers[0][4], RawEntry([0; 4]));
        assert_eq!(doc.layers[1][4], RawEntry([0, 1, 0, 6]));
        assert!(doc.set_raw_entry(2, 0, RawEntry([0; 4])).is_err());
    }

    #[test]
    fn decodes_standard_keys_and_modifiers() {
        assert_eq!(RawEntry([0, 0, 0, 0x29]).decode(),
            KeyAction::HidKey { modifier: 0, second_usage: 0, usage: 0x29 });
        assert_eq!(RawEntry([0, 1, 0, 0x06]).decode(),
            KeyAction::HidKey { modifier: 1, second_usage: 0, usage: 0x06 });
    }

    #[test]
    fn decodes_consumer_and_mouse_entries() {
        assert_eq!(RawEntry([2, 0, 0, 0xe9]).decode(), KeyAction::Consumer { usage: 0x00e9 });
        assert_eq!(RawEntry([1, 1, 1, 0]).decode(),
            KeyAction::Mouse { button: 1, mode: 1, value: 0 });
    }

    #[test]
    fn preserves_unknown_records_and_empty_slots() {
        assert_eq!(RawEntry([0; 4]).decode(), KeyAction::Empty);
        assert_eq!(RawEntry([0x77, 1, 2, 3]).decode(),
            KeyAction::Raw { kind: 0x77, bytes: [0x77, 1, 2, 3] });
    }

    #[test]
    fn matrix_requires_complete_four_byte_entries() {
        assert_eq!(decode_matrix(&[0; 504]).unwrap().len(), 126);
        assert_eq!(decode_matrix(&[0; 576]).unwrap().len(), 144);
        assert!(decode_matrix(&[0; 503]).is_err());
    }
}
