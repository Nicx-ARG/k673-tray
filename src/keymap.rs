//! Modelo lossless de matrices de keymap del K673 cableado.
//!
//! El framing de transporte y el tamaño de las entradas (4 bytes) están
//! documentados por el análisis de CDevG5KB. La semántica completa de cada
//! byte todavía no está verificada, por lo que este módulo no inventa acciones.

/// Correspondencia física extraída de [KEY] en el KB.ini del perfil
/// 258A:010C / Fw=24 / firma BA. El índice es el último campo de cada Kx,
/// no el slot RGB (off / 3) usado por los efectos.
pub const PHYSICAL_KEY_MAP: [(&str, usize); 82] = [
    ("Esc", 0), ("F1", 12), ("F2", 18), ("F3", 24), ("F4", 30), ("F5", 36),
    ("F6", 42), ("F7", 48), ("F8", 54), ("F9", 60), ("F10", 66), ("F11", 72), ("F12", 78),
    ("`", 1), ("1", 7), ("2", 13), ("3", 19), ("4", 25), ("5", 31), ("6", 37),
    ("7", 43), ("8", 49), ("9", 55), ("0", 61), ("-", 67), ("=", 73), ("Backspace", 79), ("Insert", 91),
    ("Tab", 2), ("Q", 8), ("W", 14), ("E", 20), ("R", 26), ("T", 32), ("Y", 38),
    ("U", 44), ("I", 50), ("O", 56), ("P", 62), ("[", 68), ("]", 74), ("\\", 80), ("Delete", 92),
    ("CapsLock", 3), ("A", 9), ("S", 15), ("D", 21), ("F", 27), ("G", 33), ("H", 39),
    ("J", 45), ("K", 51), ("L", 57), ("Ñ", 63), ("'", 69), ("Enter", 81), ("PgUp", 93),
    ("LShift", 4), ("Z", 10), ("X", 16), ("C", 22), ("V", 28), ("B", 34), ("N", 40),
    ("M", 46), (",", 52), (".", 58), ("/", 64), ("RShift", 82), ("Up", 88), ("PgDn", 94),
    ("LCtrl", 5), ("LWin", 11), ("LAlt", 17), ("Space", 35), ("RAlt", 53), ("FN", 59),
    ("Left", 83), ("Down", 89), ("Right", 95), ("RCtrl", 65), ("Mute", 90),
];

pub fn physical_key_index(label: &str) -> Option<usize> {
    PHYSICAL_KEY_MAP.iter().find(|(key, _)| *key == label).map(|(_, index)| *index)
}

pub fn physical_key_label(matrix_index: usize) -> Option<&'static str> {
    PHYSICAL_KEY_MAP.iter().find(|(_, index)| *index == matrix_index).map(|(label, _)| *label)
}

pub fn physical_key_short_label(matrix_index: usize) -> Option<&'static str> {
    match physical_key_label(matrix_index)? {
        "Backspace" => Some("Back"),
        "CapsLock" => Some("Caps"),
        "LShift" => Some("LShft"),
        "RShift" => Some("RShft"),
        "LCtrl" => Some("LCtrl"),
        "RCtrl" => Some("RCtrl"),
        "Insert" => Some("Ins"),
        "Delete" => Some("Del"),
        "Mute" => Some("Mute"),
        label => Some(label),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RawEntry(pub [u8; 4]);

impl RawEntry {
    pub fn is_empty(self) -> bool {
        self.0 == [0; 4]
    }

    /// Decodifica únicamente las ramas confirmadas en el análisis estático
    /// de CDevG5KB::EncodeKey. Los campos se conservan sin reinterpretarlos
    /// como nombres de tecla hasta validar la tabla completa.
    pub fn decode_known(self) -> KeyAction {
        if self.is_empty() { return KeyAction::Empty; }
        let [kind, a, b, c] = self.0;
        match kind {
            0x00 => KeyAction::HidKey { modifier: a, vk2: b, vk1: c },
            0x01 => KeyAction::Mouse { button: a, mode: b, parameter: c },
            0x02 if a == 0 => KeyAction::Consumer { usage: u16::from_be_bytes([b, c]) },
            0x03 => KeyAction::Macro { loop_mode: a, repeat: b, index: c },
            0x08 if a == 0 && b == 0 && c == 0 => KeyAction::Fn,
            _ => KeyAction::Raw(self.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Empty,
    HidKey { modifier: u8, vk2: u8, vk1: u8 },
    Consumer { usage: u16 },
    Mouse { button: u8, mode: u8, parameter: u8 },
    Macro { loop_mode: u8, repeat: u8, index: u8 },
    Fn,
    Raw([u8; 4]),
}

impl KeyAction {
    /// Codifica únicamente variantes cuya disposición de cuatro bytes está
    /// confirmada por la rama correspondiente de EncodeKey. Raw no se puede
    /// codificar desde una acción semántica porque no tiene interpretación.
    pub fn encode_known(self) -> Option<RawEntry> {
        let bytes = match self {
            Self::Empty => [0x00, 0x00, 0x00, 0x00],
            Self::HidKey { modifier, vk2, vk1 } => [0x00, modifier, vk2, vk1],
            Self::Consumer { usage } => {
                let [hi, lo] = usage.to_be_bytes();
                [0x02, 0x00, hi, lo]
            }
            Self::Mouse { button, mode, parameter } => [0x01, button, mode, parameter],
            Self::Macro { loop_mode, repeat, index } => [0x03, loop_mode, repeat, index],
            Self::Fn => [0x08, 0x00, 0x00, 0x00],
            Self::Raw(_) => return None,
        };
        Some(RawEntry(bytes))
    }

    pub fn description(self) -> String {
        match self {
            Self::Empty => "Vacío".into(),
            Self::HidKey { modifier, vk2, vk1 } =>
                format!("HID · mod {modifier:02X} · vk2 {vk2:02X} · vk1 {vk1:02X}"),
            Self::Consumer { usage } => format!("Consumer · usage {usage:04X}"),
            Self::Mouse { button, mode, parameter } =>
                format!("Mouse · botón {button:02X} · modo {mode:02X} · parámetro {parameter:02X}"),
            Self::Macro { loop_mode, repeat, index } =>
                format!("Macro · loop {loop_mode:02X} · repeticiones {repeat:02X} · índice {index:02X}"),
            Self::Fn => "Fn".into(),
            Self::Raw(bytes) => format!("Sin decodificar · {:02X} {:02X} {:02X} {:02X}", bytes[0], bytes[1], bytes[2], bytes[3]),
        }
    }
}

/// Formato de borrador local. No es un formato de firmware.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KeymapDraftFile {
    pub format: String,
    pub version: u32,
    pub layer: usize,
    pub entry_size: usize,
    pub entries: Vec<[u8; 4]>,
    pub raw_hex: String,
    pub source_hex: String,
}

impl KeymapDraftFile {
    pub fn new(layer: usize, entries: &[RawEntry], source: &[RawEntry]) -> Self {
        let raw_hex = entries.iter().flat_map(|entry| entry.0)
            .map(|byte| format!("{byte:02X}")).collect::<String>();
        let source_hex = source.iter().flat_map(|entry| entry.0)
            .map(|byte| format!("{byte:02X}")).collect::<String>();
        Self {
            format: "k673-keymap-draft".into(),
            version: 2,
            layer,
            entry_size: 4,
            entries: entries.iter().map(|entry| entry.0).collect(),
            raw_hex,
            source_hex,
        }
    }

    pub fn validate(self, expected_layer: usize, source: &[RawEntry]) -> Result<Vec<RawEntry>, String> {
        if self.format != "k673-keymap-draft" || self.version != 2 || self.entry_size != 4 {
            return Err("formato o versión de borrador no compatible".into());
        }
        if self.layer != expected_layer {
            return Err("el borrador pertenece a otra capa".into());
        }
        if self.entries.is_empty() || self.entries.len() > 144 || self.entries.len() != source.len() {
            return Err("la cantidad de registros no coincide con la matriz leída".into());
        }
        let expected_source_hex = source.iter().flat_map(|entry| entry.0)
            .map(|byte| format!("{byte:02X}")).collect::<String>();
        if self.source_hex != expected_source_hex {
            return Err("el borrador se creó desde otra lectura del teclado".into());
        }
        let entries: Vec<RawEntry> = self.entries.into_iter().map(RawEntry).collect();
        let expected_hex = entries.iter().flat_map(|entry| entry.0)
            .map(|byte| format!("{byte:02X}")).collect::<String>();
        if self.raw_hex != expected_hex {
            return Err("el volcado hexadecimal no coincide con los registros".into());
        }
        Ok(entries)
    }
}

/// Documento editable en memoria. No contiene un handle HID ni capacidad
/// para escribir en el teclado. Los registros se conservan byte por byte.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// Resumen estructural, sin atribuir significado a bytes no confirmados.
pub fn summarize(entries: &[RawEntry]) -> String {
    let empty = entries.iter().filter(|entry| entry.is_empty()).count();
    let known = entries.iter().filter(|entry| !entry.is_empty() && !matches!(entry.decode_known(), KeyAction::Raw(_))).count();
    let unknown = entries.len() - empty - known;
    format!("registros={} vacíos={} ramas conocidas={} sin decodificar={}",
        entries.len(), empty, known, unknown)
}

/// Divide la respuesta en registros consecutivos de cuatro bytes.
/// El índice resultante es matrix_index, no una posición visual de tecla.
pub fn decode_matrix(bytes: &[u8]) -> Result<Vec<RawEntry>, String> {
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return Err(format!("longitud de matriz inválida: {} bytes", bytes.len()));
    }
    if bytes.len() > 576 {
        return Err(format!("matriz demasiado grande: {} bytes (máximo 576)", bytes.len()));
    }
    Ok(bytes.chunks_exact(4)
        .map(|chunk| RawEntry([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_roundtrips_layers_and_preserves_every_byte() {
        let mut base = vec![0u8; 504];
        base[..4].copy_from_slice(&[0x77, 1, 2, 3]);
        let fn_layer = vec![0u8; 504];
        let doc = KeymapDocument::from_layers(&[base.clone(), fn_layer]).unwrap();
        assert_eq!(doc.serialize_layer(0).unwrap(), base);
        assert_eq!(doc.layers[0][0], RawEntry([0x77, 1, 2, 3]));
    }

    #[test]
    fn edits_only_the_selected_matrix_slot() {
        let mut doc = KeymapDocument::from_layers(&[vec![0; 504], vec![0; 504]]).unwrap();
        doc.set_raw_entry(1, 4, RawEntry([0, 1, 0, 6])).unwrap();
        assert_eq!(doc.layers[0][4], RawEntry([0; 4]));
        assert_eq!(doc.layers[1][4], RawEntry([0, 1, 0, 6]));
        assert!(doc.set_raw_entry(2, 0, RawEntry([0; 4])).is_err());
        assert!(doc.set_raw_entry(1, 126, RawEntry([0; 4])).is_err());
    }

    #[test]
    fn supports_observed_and_protocol_maximum_matrix_sizes() {
        assert_eq!(decode_matrix(&[0; 504]).unwrap().len(), 126);
        assert_eq!(decode_matrix(&[0; 576]).unwrap().len(), 144);
        assert!(decode_matrix(&[0; 503]).is_err());
        assert!(decode_matrix(&[0; 580]).is_err());
    }

    #[test]
    fn physical_key_map_matches_all_82_kb_ini_entries_without_collisions() {
        assert_eq!(PHYSICAL_KEY_MAP.len(), 82);
        let mut indices: Vec<usize> = PHYSICAL_KEY_MAP.iter().map(|(_, index)| *index).collect();
        indices.sort_unstable();
        indices.dedup();
        assert_eq!(indices.len(), 82);
        assert_eq!(physical_key_index("Esc"), Some(0));
        assert_eq!(physical_key_index("F12"), Some(78));
        assert_eq!(physical_key_index("Ñ"), Some(63));
        assert_eq!(physical_key_index("Mute"), Some(90));
        assert_eq!(physical_key_index("Knob"), None);
        assert_eq!(physical_key_label(90), Some("Mute"));
        assert_eq!(physical_key_short_label(79), Some("Back"));
        assert_eq!(physical_key_label(96), None);
        assert!(indices.iter().all(|index| *index < 96));
        for (label, index) in PHYSICAL_KEY_MAP {
            assert_eq!(physical_key_index(label), Some(index), "índice de {label}");
            assert_eq!(physical_key_label(index), Some(label), "etiqueta de índice {index}");
        }
    }

    #[test]
    fn decodes_only_confirmed_encode_key_branches() {
        assert_eq!(RawEntry([0; 4]).decode_known(), KeyAction::Empty);
        assert_eq!(RawEntry([0, 2, 0x1d, 0x04]).decode_known(),
            KeyAction::HidKey { modifier: 2, vk2: 0x1d, vk1: 0x04 });
        assert_eq!(RawEntry([2, 0, 0x00, 0xe9]).decode_known(),
            KeyAction::Consumer { usage: 0x00e9 });
        assert_eq!(RawEntry([1, 1, 2, 3]).decode_known(),
            KeyAction::Mouse { button: 1, mode: 2, parameter: 3 });
        assert_eq!(RawEntry([3, 1, 2, 7]).decode_known(),
            KeyAction::Macro { loop_mode: 1, repeat: 2, index: 7 });
        assert_eq!(RawEntry([8, 0, 0, 0]).decode_known(), KeyAction::Fn);
        assert_eq!(RawEntry([9, 0, 0, 1]).decode_known(), KeyAction::Raw([9, 0, 0, 1]));
        assert_eq!(RawEntry([5, 0, 0, 0]).decode_known(), KeyAction::Raw([5, 0, 0, 0]));
    }

    #[test]
    fn confirmed_actions_encode_back_to_their_exact_four_bytes() {
        let cases = [
            (RawEntry([0x00, 0x02, 0x1d, 0x04]), KeyAction::HidKey { modifier: 2, vk2: 0x1d, vk1: 0x04 }),
            (RawEntry([0x02, 0x00, 0x00, 0xe9]), KeyAction::Consumer { usage: 0x00e9 }),
            (RawEntry([0x01, 0x01, 0x02, 0x03]), KeyAction::Mouse { button: 1, mode: 2, parameter: 3 }),
            (RawEntry([0x03, 0x01, 0x02, 0x07]), KeyAction::Macro { loop_mode: 1, repeat: 2, index: 7 }),
            (RawEntry([0x08, 0x00, 0x00, 0x00]), KeyAction::Fn),
        ];
        for (raw, action) in cases {
            assert_eq!(raw.decode_known(), action);
            assert_eq!(action.encode_known(), Some(raw));
        }
        assert_eq!(KeyAction::Empty.encode_known(), Some(RawEntry([0; 4])));
        assert_eq!(KeyAction::Raw([0x09, 0, 0, 1]).encode_known(), None);
    }

    #[test]
    fn consumer_usage_encoding_preserves_full_big_endian_usage() {
        for usage in [0x0001, 0x00e9, 0x1234, 0xffff] {
            let raw = KeyAction::Consumer { usage }.encode_known().unwrap();
            assert_eq!(raw.0, [0x02, 0x00, (usage >> 8) as u8, usage as u8]);
            assert_eq!(raw.decode_known(), KeyAction::Consumer { usage });
        }
    }

    #[test]
    fn decoder_encoder_pair_is_lossless_for_every_confirmed_pattern() {
        let samples = [0x00, 0x01, 0x02, 0x03, 0x08, 0x09, 0x7f, 0xff];
        for kind in 0u8..=u8::MAX {
            for a in samples {
                for b in samples {
                    for c in samples {
                        let raw = RawEntry([kind, a, b, c]);
                        match raw.decode_known() {
                            KeyAction::Raw(bytes) => assert_eq!(bytes, raw.0),
                            action => assert_eq!(action.encode_known(), Some(raw),
                                "el registro confirmado debe reconstruirse: {:02X?}", raw.0),
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn malformed_known_opcodes_remain_raw_instead_of_being_guessed() {
        for raw in [
            RawEntry([0x02, 0x01, 0x00, 0xe9]),
            RawEntry([0x08, 0x01, 0x00, 0x00]),
            RawEntry([0x08, 0x00, 0x01, 0x00]),
            RawEntry([0x09, 0x01, 0x07, 0x04]),
        ] {
            assert_eq!(raw.decode_known(), KeyAction::Raw(raw.0));
            assert_eq!(raw.decode_known().encode_known(), None);
        }
    }

    #[test]
    fn draft_file_validates_version_layer_length_and_hex_integrity() {
        let entries = vec![RawEntry([0, 0, 0, 4]), RawEntry([0x77, 1, 2, 3])];
        let draft = KeymapDraftFile::new(2, &entries, &entries);
        let json = serde_json::to_vec(&draft).unwrap();
        let parsed: KeymapDraftFile = serde_json::from_slice(&json).unwrap();
        assert_eq!(parsed.validate(2, &entries).unwrap(), entries);

        let wrong_layer = KeymapDraftFile::new(1, &entries, &entries);
        assert!(wrong_layer.validate(2, &entries).is_err());
        let mut tampered = KeymapDraftFile::new(2, &entries, &entries);
        tampered.raw_hex.push_str("00");
        assert!(tampered.validate(2, &entries).is_err());
        let mut wrong_version = KeymapDraftFile::new(2, &entries, &entries);
        wrong_version.version = 9;
        assert!(wrong_version.validate(2, &entries).is_err());

        let changed_source = vec![RawEntry([0; 4]), RawEntry([1, 0, 0, 0])];
        let stale = KeymapDraftFile::new(2, &entries, &entries);
        assert!(stale.validate(2, &changed_source).is_err());
    }

    #[test]
    fn draft_json_roundtrip_preserves_unknown_and_known_records() {
        let doc = KeymapDocument::from_layers(&[
            vec![0, 0, 0, 0x04, 0x77, 1, 2, 3],
            vec![8, 0, 0, 0],
        ]).unwrap();
        let json = serde_json::to_vec(&doc).unwrap();
        let restored: KeymapDocument = serde_json::from_slice(&json).unwrap();
        assert_eq!(restored, doc);
        assert_eq!(restored.serialize_layer(0).unwrap(), vec![0, 0, 0, 0x04, 0x77, 1, 2, 3]);
    }

    #[test]
    fn only_all_zero_records_are_marked_empty() {
        assert!(RawEntry([0; 4]).is_empty());
        assert!(!RawEntry([0, 0, 0, 1]).is_empty());
        assert!(!RawEntry([0x77, 1, 2, 3]).is_empty());
    }
}
