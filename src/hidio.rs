//! Acceso real al teclado con hidapi. Se prueban las interfaces con el VID:PID hasta que una responda con la identidad.
use crate::proto::{self, Hid, FRAME_LEN, IDENTITY, IDENTITY_Q, REPORT_ID};
use hidapi::{HidApi, HidDevice};

pub struct Dev(HidDevice);
impl Hid for Dev {
    fn send(&mut self, frame: &[u8]) -> Result<(), String> {
        self.0.send_feature_report(frame).map_err(|e| e.to_string())
    }
    fn recv(&mut self) -> Result<Vec<u8>, String> {
        let mut b = vec![0u8; FRAME_LEN];
        b[0] = REPORT_ID;
        let n = self.0.get_feature_report(&mut b).map_err(|e| e.to_string())?;
        b.truncate(n);
        Ok(b)
    }
}

pub fn find(api: &HidApi) -> Result<Dev, String> {
    let mut cands: Vec<_> = api.device_list().filter(|d| d.vendor_id() == 0x258a && d.product_id() == 0x010c).collect();
    if cands.is_empty() {
        return Err("no se encontro el teclado (258A:010C). Conectalo por cable USB".into());
    }
    cands.sort_by_key(|d| d.usage_page() != 0xff00);  // primero las colecciones del fabricante
    let mut last = String::from("ninguna interfaz se pudo abrir");
    for d in cands {
        match api.open_path(d.path()) {
            Ok(dev) => {
                let mut dev = Dev(dev);
                match proto::query(&mut dev, &IDENTITY_Q) {
                    Ok(id) if id == IDENTITY => return Ok(dev),
                    Ok(id) => last = format!("identidad inesperada {id:02X?}"),
                    Err(e) => last = e,
                }
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("ninguna interfaz respondio como el K673SP ({last})"))
}

/// Mantiene viva la instancia de HidApi y vuelve a escanear en cada conexion.
pub fn opener() -> crate::session::Opener {
    let mut api: Option<HidApi> = None;
    Box::new(move || {
        match api.as_mut() {
            Some(a) => a.refresh_devices().map_err(|e| e.to_string())?,
            None => api = Some(HidApi::new().map_err(|e| e.to_string())?),
        }
        find(api.as_ref().unwrap()).map(|d| Box::new(d) as Box<dyn Hid>)
    })
}
