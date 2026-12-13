Rama leída: `main` | commit: `1be7bc864101b167cd78abb240fb4a56908713de`

# ESTADO.md

## 1. Resumen
App de escritorio para seleccionar presets RGB y visualizadores de audio, previsualizarlos y enviarlos al teclado (README.md).
Controla el Redragon K673SP / K673SP-RGB-PRO por USB cableado (README.md, docs/DEVELOPMENT.md).
Sistema operativo de destino: Windows (README.md, build.yml).

## 2. Stack
Paquete: `k673-live`, versión `0.1.5` (Cargo.toml).
Dependencias: `hidapi 2`, `cpal 0.16`, `rustfft 6`, `eframe 0.34`, `rquickjs 0.9`, `serde 1`, `serde_json 1`, `tray-icon 0.28.0` (Cargo.toml).
Workflow: `.github/workflows/build.yml`.
Ejecutable: `target/release/k673-live.exe` (build.yml).

## 3. Mapa de archivos
- `src/main.rs`: ventana, interfaz, vista previa, preferencias y bandeja. Funciones: `theme_palette`, `hsv_rgb`, `rgb_hsv`, `color_picker_shape`, `build_tray`, `configure_system_font`, `configure_theme`, `process_tray`, `logic`, `ui`, `on_exit`, `main`. No expone structs ni funciones públicas. Depende de `audio`, `engine`, `hidio`, `session`, `update` (main.rs).
- `src/audio.rs`: captura de salida de audio, buffers estéreo y FFT. Públicos: `N`, `Spectrum`, `Audio`; métodos `new`, `bytes`, `start`, `should_restart`. Depende de `cpal`, `rustfft` y `session::Shared` (audio.rs).
- `src/engine.rs`: puente Rust/JavaScript y generación de cuadros. Públicos: `PresetInfo`, `KeyInfo`, `Opts`, `Engine`; métodos `new`, `list`, `keys`, `set_preset`, `frame`, `frame_with_keys`, `opts`. Carga `js/k673-protocol.js` y `js/k673-live.js` (engine.rs).
- `src/hidio.rs`: apertura y comunicación HID, además de lectura de pulsaciones. Públicos: `Dev`, `find`, `opener`, `key_events`. Depende de `proto`, `hidapi` y `session::Opener` (hidio.rs).
- `src/proto.rs`: tramas HID, consultas, escritura, verificación y restauración. Públicos: `REPORT_ID`, `FRAME_LEN`, `IDENTITY`, `Hid`, `Query`, `IDENTITY_Q`, `CONFIG_Q`, `has_marker`, `decode`, `query`, `write_config_verified`, `send_stream`, `live_config`, `is_live_patched`. No depende de otros módulos propios (proto.rs).
- `src/session.rs`: ajustes, persistencia, worker, modo en vivo y recuperación. Públicos: `PresetOptions`, `Settings`, `select_preset`, `set_per_preset`, `sync_active_preset`, `Cmd`, `Shared`, `Opener`, `Wake`, `app_dir`, `load_settings`, `log`, `has_pending_base`, `run`. Depende de `audio`, `engine`, `proto` y `hidio` (session.rs).
- `src/update.rs`: consulta releases, descarga y reemplazo del ejecutable. Públicos: `UpdateInfo`, `CheckResult`, `check_latest`, `download`, `launch_installer`. Usa PowerShell y GitHub Releases (update.rs).

## 4. Flujo de datos
La interfaz egui envía `Cmd` por `mpsc` al hilo creado en `App::new` (main.rs). Ese hilo ejecuta `session::run` (main.rs, session.rs).
El worker procesa comandos en `Worker::handle`, configura el preset con `Engine::set_preset` y genera cuadros mediante `Engine::frame_with_keys` dentro de `Worker::tick` (session.rs, engine.rs).
En modo en vivo, `Worker::try_start` abre el teclado mediante `hidio::opener`, consulta y guarda la configuración, aplica el modo y luego `Worker::tick` envía cuadros mediante `proto::send_stream` (session.rs, hidio.rs, proto.rs).
El worker publica colores y estado en `Arc<Mutex<Shared>>`; `Wake` llama a `egui::Context::request_repaint` (session.rs, main.rs).
Hilos identificados: interfaz/eframe; worker de sesión; lector de pulsaciones creado por `hidio::key_events`; tareas separadas de actualización creadas con `thread::spawn`; callbacks de captura de audio de CPAL (main.rs, session.rs, hidio.rs, audio.rs). La comunicación del worker usa `mpsc`, `Arc<Mutex<Shared>>` y un `AtomicBool` para habilitar el lector (session.rs, hidio.rs).
SUPUESTO: CPAL ejecuta sus callbacks fuera del hilo del worker; el código usa callbacks de stream pero no documenta el nombre del hilo (audio.rs).

## 5. Protocolo del teclado
VID: `0x258a`. PID: `0x010c` (hidio.rs).
Report ID HID de control: `6`. Feature report: `520` bytes (proto.rs).
Cabecera exacta: `[REPORT_ID, cmd, arg, 0, 1, 0, len_lo, len_hi]`. Los datos comienzan en el byte 8. La trama se completa con ceros hasta 520 bytes (proto.rs).
Consulta de identidad: comando `0x82`, argumento `1`, longitud `6`; identidad esperada `[3, 0, 0, 0, 0, 0xba]` (proto.rs).
Consulta de configuración: comando `0x84`, argumento `0`, longitud `128`. Marcador: bytes 126 y 127, valores `0x5a` y `0xa5` (proto.rs).
Escritura de configuración: comando `0x04`, longitud `128`. Parche en offsets 9, 10 y 59: valores 1, 21 y `0x47` (proto.rs).
Cuadro RGB: comando `0x08`, longitud exacta `378` bytes (proto.rs).
Report ID de entrada de pulsaciones: NO LEÍDO. El lector HID usa un buffer de 64 bytes y filtra la colección `usage_page 0x01`, `usage 0x06` (hidio.rs).

## 6. Configuración
Directorio: `%APPDATA%/k673-tray`, salvo `K673_TRAY_DIR`; alternativa `$HOME/.k673-tray` (session.rs).
Ajustes: `settings.json`, JSON serializado con Serde y valores por defecto compatibles (`#[serde(default)]`) (session.rs).
Copia de configuración del teclado: `livebase.json`. Log: `k673-tray.log` (session.rs).
Inicio automático de Windows: NO LEÍDO. El ajuste `minimize_to_tray` controla si cerrar con X oculta la ventana; por defecto es `true` (session.rs, main.rs).
Bandeja: `build_tray` crea el menú. Los callbacks envían `TrayAction` por canal. `process_tray` procesa mostrar/ocultar, iniciar/detener y salir. El clic izquierdo abre la ventana; el menú nativo se configura con `with_menu_on_left_click(false)` (main.rs).

## 7. Estado actual
En `main`, la bandeja y la ventana tienen implementación en `src/main.rs`. La segunda instancia intenta enlazar `127.0.0.1:47673`; si el puerto está ocupado, `main` termina con `Ok(())` sin enviar una orden a la instancia existente (main.rs).
El usuario reportó en esta conversación que la ventana no aparece y que la bandeja no funciona. También reportó que el intento de recuperación más reciente no corrigió ambos problemas. Estado runtime: sigue fallando según el reporte del usuario.
CI de PR #9 aprobó `cargo test --release` y `cargo build --release --locked`. Eso no valida el comportamiento runtime (Actions run 501, PR #9).
Error literal de ejecución/compilación: NO LEÍDO. No hay un log literal de error aportado en esta conversación. Commit del código del último intento: `c7719b5a3afd8bb9af5cbec4109d7e16f67ff255` (PR #9).

## 8. Punto de quiebre
Última ejecución exitosa consultada: run #501, commit `c7719b5a3afd8bb9af5cbec4109d7e16f67ff255`, 2026-12-13T00:10:30Z, conclusión `success` (GitHub Actions).
Primer commit con fallo posterior a esa ejecución: NO EXISTE en las ejecuciones consultadas. La ejecución #501 es la más reciente.
La ejecución #493 terminó en `failure` para `7a764f6ff7b1798b84e2af80d2a62b993b08c527`; ocurrió antes de la #501. No es un fallo posterior al último éxito (GitHub Actions).
Archivos entre el último éxito y un fallo posterior: NO APLICA.

## 9. Historial reciente
Últimos 30 commits de `main`. Archivo principal según el diff de cada commit:
- `1be7bc8`: `src/hidio.rs`, `src/session.rs`, `src/main.rs`; reconexión HID y menor actividad de vista previa.
- `ce57a96`: `src/engine.rs`, `src/hidio.rs`, `src/session.rs`, `src/main.rs`; presets reactivos, controles de audio y temas.
- `ff0fe91`: `src/main.rs`, `src/session.rs`; temas y Acrylic.
- `d16397d`: `docs/DEVELOPMENT.md`; registra validación y release.
- `8a1d479`: `README.md`; documenta release v0.1.2.
- `ce4ca6b`: integración de interfaz, presets y actualizador; múltiples archivos.
- `0061950`: integración de rediseño y biblioteca de presets; múltiples archivos.
- `72f4720`: `.github/workflows/build.yml`; evita publicación duplicada.
- `9b48ce3`: `.github/workflows/build.yml`; publica desde rama de versión.
- `b631ecd`: `src/session.rs`; corrige tests de ajustes por preset.
- `70773f7`: `docs/DEVELOPMENT.md`; documenta visualizadores y pruebas.
- `8c74a49`: `src/main.rs`; ajusta mínimo de tinte Acrylic.
- `1edc720`: `src/engine.rs`; test de animación prolongada.
- `e5a4889`: `js/k673-live.js`; mantiene el ciclo de Marquesina.
- `b5afae9`: `src/session.rs`; corrige test de color único.
- `3373eed`: `src/engine.rs`; renombra test de cascada espectral.
- `6f15bf3`: `docs/DEVELOPMENT.md`; actualiza checklist.
- `d6294fa`: `README.md`; actualiza catálogo y actualizador.
- `ef5c90f`: `src/session.rs`; migra IDs retirados a Bruma.
- `500f57f`: `docs/DEVELOPMENT.md`; documenta catálogo y migración.
- `8fe3827`: `README.md`; documenta biblioteca de 17 presets.
- `c195312`: `Cargo.lock`; actualiza versión bloqueada a 0.1.2.
- `592867f`: `Cargo.toml`; cambia versión a 0.1.2.
- `c663157`: `src/main.rs`; baja mínimo de tinte a 20%.
- `b6da644`: `src/session.rs`; elige preset retenido para migración.
- `8b3995c`: `src/engine.rs`; elimina referencias obsoletas de tests.
- `9be5777`: `src/engine.rs`; actualiza cobertura de presets.
- `9bd1c36`: `js/k673-live.js`; reorganiza efectos y agrega ocho presets.
- `088318a`: `src/main.rs`; corrige redimensionamiento, scrollbar y etiquetas.
- `7598fbc`: `src/main.rs`; corrige ruta de fallback de fuente Windows.
Los motivos se basan en los mensajes de commit. No se atribuye una regresión a un commit sin confirmación en el mensaje o diff.

## 10. Pull requests
Tres PR abiertos:
- #6, `Fix key-reactive presets with Windows Raw Input`, abierto, draft. Archivos: `Cargo.lock`, `Cargo.toml`, `README.md`, `js/k673-live.js`, `src/engine.rs`, `src/hidio.rs`, `src/main.rs`, `src/raw_input.rs`, `src/session.rs`. Cambia la captura de pulsaciones a Windows Raw Input, filtrando el K673 por VID/PID. Falta validación física (PR #6).
- #8, `Fix hidden window recovery and startup transparency`, abierto, draft. Archivo: `src/main.rs`. Añade IPC local para pedir a una instancia existente que restaure y enfoque su ventana, además de cambios de visibilidad y transparencia (PR #8).
- #9, `Fix Windows tray menu and hidden-window recovery`, abierto, draft. Archivos: `.github/workflows/build.yml`, `src/main.rs`. Añade restauración nativa Win32 y modifica clics del menú de bandeja. Es el segundo intento después de que el primero fallara en uso real. CI pasó, pero el usuario reportó que ventana y bandeja siguen fallando. No está mergeado (PR #9, conversación).

## 11. No tocar
- La restauración HID guarda `livebase.json`, verifica la escritura y conserva la copia si no puede reconectar. PR #5 corrigió desconexiones y reintentos; `restore_with_retries`, `recover_backup_with_retries` y `restore` implementan esa protección (session.rs).
- La trama de configuración exige el marcador `5A A5` y verifica lo escrito. Los cuadros RGB deben medir 378 bytes. Esas restricciones están implementadas y testeadas (proto.rs).
- PR #7 reemplazó el render 3D por un búfer de profundidad por píxel en `src/preview_3d.rs`; PR #7 fue mergeado. No forma parte de los archivos de `main` leídos en este relevamiento.

## 12. Inconsistencias
- `docs/DEVELOPMENT.md` conserva referencias a sidebar y pruebas de 17 presets; README describe 19 presets y una pantalla Estudio vertical. Documentación desactualizada (README.md, docs/DEVELOPMENT.md).
- `Settings.sidebar_open` y `Settings.sidebar_width` siguen serializados; `main.rs` todavía limita `sidebar_width`. La interfaz actual documentada ya no usa sidebar (session.rs, main.rs, docs/DEVELOPMENT.md).
- `main` no contiene el IPC descrito en PR #8. El puerto ocupado solo provoca salida silenciosa (main.rs, PR #8).
- El README describe el menú de bandeja, pero el funcionamiento reportado por el usuario no coincide con ese comportamiento (README.md, conversación).

## 13. Pendientes
- Corregir la restauración y aparición de la ventana.
- Corregir el menú y los eventos del icono de bandeja.
- Determinar por qué los intentos de PR #8 y #9 no resuelven el fallo runtime.
- Validar físicamente los presets reactivos y Shadow con el K673 (PR #6).
- Verificar inicio automático de Windows: NO LEÍDO.

## 14. Cierre
NO LEÍDO:
- Registro literal del último error runtime o de compilación.
- Report ID específico de entrada de pulsaciones.
- Implementación de inicio automático de Windows.
- Ejecución fallida posterior al run #501, no existe en las ejecuciones consultadas.
- Prueba runtime automatizada de ventana y bandeja.

SUPUESTO:
- CPAL ejecuta los callbacks de captura fuera del hilo worker (audio.rs).
