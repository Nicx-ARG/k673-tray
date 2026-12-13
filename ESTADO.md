Rama leída: `main` | commit: `1be7bc864101b167cd78abb240fb4a56908713de`

# ESTADO.md

## 1. Resumen
App de escritorio para seleccionar presets RGB y visualizadores de audio, previsualizarlos y enviarlos al teclado (README.md).
Teclado: Redragon K673SP / K673SP-RGB-PRO por USB cableado (README.md, docs/DEVELOPMENT.md).
Sistema operativo de destino: Windows (README.md, build.yml).

## 2. Stack
Paquete `k673-live 0.1.5` (Cargo.toml).
Dependencias: `hidapi 2`, `cpal 0.16`, `rustfft 6`, `eframe 0.34`, `rquickjs 0.9`, `serde 1`, `serde_json 1`, `tray-icon 0.28.0` (Cargo.toml).
Workflow: `.github/workflows/build.yml`. Ejecutable: `target/release/k673-live.exe` (build.yml).

## 3. Mapa de archivos
- `main.rs`: ventana egui, UI, vista previa, bandeja. Funciones: `theme_palette`, `hsv_rgb`, `rgb_hsv`, `color_picker_shape`, `build_tray`, `configure_system_font`, `configure_theme`, `process_tray`, `logic`, `ui`, `on_exit`, `main`. Usa `audio`, `engine`, `hidio`, `session`, `update`.
- `audio.rs`: captura y FFT. Públicos: `N`, `Spectrum`, `Audio`; métodos `new`, `bytes`, `start`, `should_restart`. Usa CPAL, rustfft y `session::Shared`.
- `engine.rs`: puente JavaScript. Públicos: `PresetInfo`, `KeyInfo`, `Opts`, `Engine`; métodos `new`, `list`, `keys`, `set_preset`, `frame`, `frame_with_keys`, `opts`. Carga `js/k673-protocol.js` y `js/k673-live.js`.
- `hidio.rs`: apertura HID y pulsaciones. Públicos: `Dev`, `find`, `opener`, `key_events`. Usa `proto`, `hidapi` y `session::Opener`.
- `proto.rs`: tramas, consultas y restauración. Públicos: `REPORT_ID`, `FRAME_LEN`, `IDENTITY`, `Hid`, `Query`, `IDENTITY_Q`, `CONFIG_Q`, `has_marker`, `decode`, `query`, `write_config_verified`, `send_stream`, `live_config`, `is_live_patched`.
- `session.rs`: worker, ajustes y persistencia. Públicos: `PresetOptions`, `Settings`, `select_preset`, `set_per_preset`, `sync_active_preset`, `Cmd`, `Shared`, `Opener`, `Wake`, `app_dir`, `load_settings`, `log`, `has_pending_base`, `run`. Usa `audio`, `engine`, `proto`, `hidio`.
- `update.rs`: actualizador. Públicos: `UpdateInfo`, `CheckResult`, `check_latest`, `download`, `launch_installer`. Usa GitHub Releases y PowerShell.

## 4. Flujo de datos
`App::new` crea un hilo que ejecuta `session::run`. La UI envía `Cmd` por `mpsc` (main.rs, session.rs). El worker usa `Worker::handle`, `Worker::try_start` y `Worker::tick`. `Engine::frame_with_keys` genera 378 bytes; `proto::send_stream` los envía al teclado (session.rs, engine.rs, proto.rs).
`hidio::opener` abre el K673. El worker publica colores y estado en `Arc<Mutex<Shared>>`; `Wake` llama a `request_repaint` (hidio.rs, session.rs, main.rs).
Hilos identificados: eframe/UI, worker de sesión, lector HID de teclas, tareas de actualización. CPAL usa callbacks de captura. Canales `mpsc`, estado compartido `Arc<Mutex<Shared>>` y `AtomicBool` para el lector (main.rs, session.rs, hidio.rs, audio.rs).
SUPUESTO: los callbacks de CPAL se ejecutan fuera del worker; el archivo no identifica su hilo (audio.rs).

## 5. Protocolo del teclado
VID `0x258a`, PID `0x010c` (hidio.rs). Report ID de control `6`, feature report de `520` bytes (proto.rs).
Cabecera: `[REPORT_ID, cmd, arg, 0, 1, 0, len_lo, len_hi]`; datos desde offset 8; resto en cero (proto.rs).
Identidad: comando `0x82`, argumento 1, longitud 6, respuesta `[3, 0, 0, 0, 0, 0xba]`. Configuración: comando `0x84`, longitud 128, marcador `0x5a 0xa5` en bytes 126-127 (proto.rs).
Escritura de configuración: comando `0x04`, longitud 128; parche offsets 9, 10, 59 con valores 1, 21, `0x47`. RGB: comando `0x08`, longitud 378 (proto.rs).
Report ID de entrada de pulsaciones: NO LEÍDO. El lector usa buffer de 64 bytes y colección `usage_page 0x01`, `usage 0x06` (hidio.rs).

## 6. Configuración
Directorio `%APPDATA%/k673-tray`, salvo `K673_TRAY_DIR`; alternativa `$HOME/.k673-tray`. Ajustes `settings.json` en JSON. Copia `livebase.json`; log `k673-tray.log` (session.rs).
Inicio automático de Windows: NO LEÍDO. `minimize_to_tray` hace que cerrar con X oculte la ventana; default `true` (session.rs, main.rs).
`build_tray` crea el menú; callbacks envían `TrayAction`; `process_tray` procesa mostrar/ocultar, iniciar/detener y salir. Clic izquierdo abre la ventana. `with_menu_on_left_click(false)` (main.rs).

## 7. Estado actual
En `main`, si `TcpListener::bind("127.0.0.1:47673")` falla, `main` termina con `Ok(())`; no solicita restaurar la instancia existente (main.rs).
El usuario reportó que la ventana no aparece y la bandeja no funciona. El intento más reciente tampoco corrigió ambos problemas (conversación).
PR #9 pasó tests y compilación, no prueba runtime (Actions run #501). Error literal: NO LEÍDO. Commit del intento: `c7719b5a3afd8bb9af5cbec4109d7e16f67ff255`.

## 8. Punto de quiebre
Última ejecución exitosa consultada: run #501, commit `c7719b5a3afd8bb9af5cbec4109d7e16f67ff255`, 2026-12-13T00:10:30Z, `success` (GitHub Actions).
Fallo posterior: NO EXISTE en las ejecuciones consultadas. Run #493 fue `failure` en `7a764f6ff7b1798b84e2af80d2a62b993b08c527`, anterior al #501. Archivos entre éxito y fallo posterior: NO APLICA.

## 9. Historial reciente
Últimos 30 commits de `main`, SHA corto, archivo principal y motivo:
- `1be7bc8` `hidio.rs/session.rs/main.rs`: reconexión HID y pausa de preview.
- `ce57a96` `engine.rs/hidio.rs/session.rs/main.rs`: presets reactivos, audio y temas.
- `ff0fe91` `main.rs/session.rs`: temas y Acrylic.
- `d16397d` `docs/DEVELOPMENT.md`: registra release y CI.
- `8a1d479` `README.md`: release v0.1.2.
- `ce4ca6b` varios: integra UI, presets y actualizador.
- `0061950` varios: integra rediseño y presets.
- `72f4720` `build.yml`: evita publicación duplicada.
- `9b48ce3` `build.yml`: publicación desde rama de versión.
- `b631ecd` `session.rs`: corrige tests de ajustes.
- `70773f7` `docs/DEVELOPMENT.md`: documenta visualizadores.
- `8c74a49` `main.rs`: mínimo Acrylic al 20%.
- `1edc720` `engine.rs`: test de animación larga.
- `e5a4889` `k673-live.js`: ciclo continuo de Marquesina.
- `b5afae9` `session.rs`: test de color único.
- `3373eed` `engine.rs`: renombra test.
- `6f15bf3` `docs/DEVELOPMENT.md`: actualiza checklist.
- `d6294fa` `README.md`: actualiza catálogo y updater.
- `ef5c90f` `session.rs`: migra presets retirados a Bruma.
- `500f57f` `docs/DEVELOPMENT.md`: documenta migración.
- `8fe3827` `README.md`: documenta 17 presets.
- `c195312` `Cargo.lock`: versión bloqueada 0.1.2.
- `592867f` `Cargo.toml`: versión 0.1.2.
- `c663157` `main.rs`: baja mínimo Acrylic.
- `b6da644` `session.rs`: preset de migración.
- `8b3995c` `engine.rs`: limpia tests obsoletos.
- `9be5777` `engine.rs`: actualiza cobertura de presets.
- `9bd1c36` `k673-live.js`: reorganiza efectos y añade ocho presets.
- `088318a` `main.rs`: corrige resize, scrollbar y etiquetas.
- `7598fbc` `main.rs`: corrige fallback de fuente.
Motivos tomados de los mensajes de commit; no se atribuyen regresiones sin evidencia.

## 10. Pull requests
Tres PR abiertos:
- #6 `Fix key-reactive presets with Windows Raw Input`, draft. Archivos: `Cargo.lock`, `Cargo.toml`, `README.md`, `js/k673-live.js`, `src/engine.rs`, `src/hidio.rs`, `src/main.rs`, `src/raw_input.rs`, `src/session.rs`. Sustituye lectura de pulsaciones HID por Raw Input filtrado por VID/PID. Falta prueba física (PR #6).
- #8 `Fix hidden window recovery and startup transparency`, draft. Archivo `src/main.rs`. Añade IPC local para solicitar restauración y foco de la ventana existente (PR #8).
- #9 `Fix Windows tray menu and hidden-window recovery`, draft. Archivos `.github/workflows/build.yml`, `src/main.rs`. Segundo intento tras fallo real del primero. Añade restauración Win32 y cambia la activación del menú. CI aprobó, pero el usuario reportó que ambos fallos siguen. No está mergeado (PR #9, conversación).

## 11. No tocar
PR #5 corrigió reconexión HID y preservación de backup. `restore_with_retries`, `recover_backup_with_retries` y `restore` implementan reintentos y verificación (session.rs).
El protocolo valida marcador, tamaños y escritura; RGB exige 378 bytes (proto.rs).
PR #7 reemplazó el render 3D en `src/preview_3d.rs` con búfer de profundidad y fue mergeado (PR #7).

## 12. Inconsistencias
`docs/DEVELOPMENT.md` conserva referencias a sidebar y 17 presets; README describe Estudio vertical y 19 presets (README.md, docs/DEVELOPMENT.md).
`Settings.sidebar_open` y `sidebar_width` siguen persistidos y `main.rs` limita el ancho, aunque la documentación actual dice que no hay sidebar (session.rs, main.rs, docs/DEVELOPMENT.md).
El IPC descrito en PR #8 no está en `main`; allí el puerto ocupado causa salida silenciosa (main.rs, PR #8).

## 13. Pendientes
Restauración de ventana; menú y eventos de bandeja; causa del fallo persistente tras PR #8 y #9; prueba física de presets reactivos y Shadow (conversación, PR #6). Inicio automático: NO LEÍDO.

## 14. Cierre
NO LEÍDO: error literal de ejecución/compilación; Report ID de entrada; implementación de inicio automático; prueba runtime automatizada de ventana y bandeja; fallo posterior al run #501.
SUPUESTO: hilo interno de callbacks CPAL no identificado en el código (audio.rs).
