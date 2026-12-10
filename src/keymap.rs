//! Modelo lossless de matrices de keymap del K673 cableado.
//!
//! El framing de transporte y el tamaño de las entradas (4 bytes) están
//! documentados por el análisis de CDevG5KB. La semántica completa de cada
//! byte todavía no está verificada, por lo que este módulo no inventa acciones.

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RawEntry(pub [u8; 4]);

impl RawEntry {
    pub fn is_empty(self) -> bool {
        self.0 == [0; 4]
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
    let non_empty = entries.len() - empty;
    format!("registros={} vacíos={} no vacíos={} (semántica pendiente de validar)",
        entries.len(), empty, non_empty)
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
    fn only_all_zero_records_are_marked_empty() {
        assert!(RawEntry([0; 4]).is_empty());
        assert!(!RawEntry([0, 0, 0, 1]).is_empty());
        assert!(!RawEntry([0x77, 1, 2, 3]).is_empty());
    }
}
