# Guía de desarrollo, K673 en vivo

Este documento concentra las decisiones técnicas, restricciones y pruebas necesarias para que Claude u otra persona pueda continuar el proyecto sin reconstruir todo el historial.

## Alcance

- Aplicación nativa para Windows y Redragon K673SP / K673SP-RGB-PRO.
- Compatibilidad comprobada: conexión USB cableada. No presentar Bluetooth ni receptor 2.4 GHz como soportados.
- La app ofrece presets en vivo, vista previa e inspector experimental de matrices de remapeo por capa. El editor RGB por tecla y la gestión de perfiles de color siguen en el software web de Redragon.
- Priorizar la calidad visual, la fluidez percibida y una identidad clara entre efectos. No optimizar rendimiento preventivamente si no hay una regresión observada ni retirar detalles visuales que ya funcionan.

## Arquitectura

| Archivo | Responsabilidad |
|---|---|
| src/main.rs | Ventana egui, tema visual, vista previa, controles y área de notificación de Windows |
| src/session.rs | Hilo de trabajo, ajustes, persistencia, modo en vivo y restauración |
| src/audio.rs | Captura WASAPI loopback, buffers estéreo y FFT |
| src/engine.rs | Host QuickJS, puente Rust/JavaScript, lista de presets y tests |
| js/k673-live.js | Presets, render RGB y analizador de audio |
| js/k673-protocol.js | Mapa de teclas y protocolo de comunicación |
| src/proto.rs | Lectura/escritura HID, verificación y restauración |
| src/hidio.rs | Apertura del dispositivo HID |

Los presets siguen en JavaScript para compartir motor con otras interfaces. Engine los carga mediante include_str!.

## Restricciones del teclado y protocolo

- VID/PID conocido para USB cableado: 258A:010C.
- Un cuadro RGB ocupa 378 bytes, 126 slots. El mapa actual representa 81 teclas físicas.
- Antes de activar el modo en vivo se guarda una copia de la configuración original.
- Al detener o salir se restaura y verifica esa configuración.
- Abrir la app o cambiar la vista previa no debe escribir al teclado.
- No modificar tamaños de reportes, offsets ni transacciones HID sin revisar la documentación del protocolo y los tests existentes.
- `plan_keymap_write` solo construye tramas SetMatrix (0x03) en memoria para inspección y tests. Reutiliza provisionalmente la fragmentación observada en GetMatrix (0x83), pero no demuestra que el firmware acepte esos paquetes. No conectar este planificador a `Hid::send`, ni habilitar una acción de escritura, hasta verificar el formato con el driver oficial o una captura controlada y definir lectura posterior, comparación exacta y rollback.

### Inspector y borradores de keymap

- La interfaz lee cuatro capas: Base, Fn1, Fn2 y Tap. La consulta exige la identidad exacta de firmware `03 00 00 00 00 BA`; no alcanza con coincidir VID/PID.
- Matriz máxima modelada: 144 registros de 4 bytes (576 bytes), leídos como fragmentos de 512 + 64. Si el firmware rechaza ese tamaño, se conserva el fallback observado de 504 bytes (126 registros).
- El mapa físico de 82 teclas procede de `KB.ini`. Los índices de matriz no son offsets RGB ni posiciones de pantalla; Mute ocupa el índice 90.
- Los formatos que el análisis de `EncodeKey` permite confirmar son HID, Consumer, Mouse, Macro y Fn. Los registros desconocidos o malformados permanecen como cuatro bytes raw. La rama especial `0x09` no se debe convertir desde los triples de `KB.ini` porque no está demostrada la equivalencia de formatos.
- Los borradores JSON guardan capa, registros, hexadecimal y huella exacta de la matriz de origen. Se rechazan si cambia la capa, la versión, la longitud, los bytes serializados o la lectura de origen. Guardar un borrador no modifica el firmware.
- `plan_keymap_write` construye tramas candidatas `0x03` en memoria y tiene pruebas para 504 y 576 bytes, pero reutiliza provisionalmente el encabezado observado en lectura `0x83`. No existe todavía una operación HID de escritura de keymap.
- Antes de habilitar escritura se requiere confirmar el paquete de escritura real, definir si la operación es por capa o por matriz completa y probar en un dispositivo controlado: snapshot original, escritura fragmentada, lectura posterior byte a byte, rollback automático ante error y verificación del rollback. El firmware no ofrece un ACK de escritura confirmado, por lo que un `SetFeature` exitoso no es prueba suficiente.
- Las pruebas de identidad cubren rechazo antes de iniciar el modo en vivo y rechazo de restauración sin borrar el backup. Las pruebas del planificador no envían tramas al dispositivo.

## Audio y detección de graves

### Captura y FFT

- CPAL abre el dispositivo de salida predeterminado para loopback WASAPI.
- Se guardan muestras izquierda/derecha por separado. No promediar ambos canales antes de la FFT, porque una señal en contrafase puede cancelarse.
- Cada canal tiene su FFT propia. Las magnitudes se combinan mediante el máximo por bin.
- Tamaño FFT: 4096 muestras. A 48 kHz representa unos 11,7 Hz por bin. La implementación previa usaba 2048 muestras, unos 23,4 Hz por bin.
- Ventana Hann. El suavizado actual prioriza un ataque rápido: 65% muestra actual y 35% valor anterior.
- Cada análisis entrega 2048 bytes, N/2. Si cambia N, actualizar audio.rs, el puente de engine.rs, los buffers de silencio y los tests.

### Bandas y golpes

- Graves: 30-180 Hz.
- Medios: 180-2200 Hz.
- Agudos: 2200-10000 Hz.
- Medios y agudos se resumen con RMS. Graves combinan RMS y pico para evitar diluir notas estrechas entre los bins de la banda, y usan una referencia adaptativa independiente.
- La detección de golpes usa una envolvente de ataque rápido, baseline lento, subida entre cuadros e intervalo mínimo entre eventos. Los umbrales deben validarse con audio real, ya que los tests sintéticos no predicen la mezcla ni el volumen de cada canción.
- bass_sens va del 50% al 300%, con 140% por defecto. Se aplica solo a graves, no a la sensibilidad general.
- Los seis visualizadores actuales son Medidor de nivel, Impacto, Pulso radial, Ecualizador, Matriz de frecuencias y Resonancia. Medidor de nivel usa `a.level`; Impacto combina golpes y graves; Pulso radial usa nivel, bandas y golpes; Ecualizador distribuye las 18 barras; Matriz agrupa las barras en seis zonas; Resonancia combina nivel, graves y fase. Las pruebas sintéticas cubren respuesta espectral y sensibilidad, pero la calibración perceptual todavía requiere música real.
- Pulso radial es el preset favorito actual. RADIAL_INTENSITY = 0.5 es ganancia de respuesta del audio, no un límite de brillo. No cambiarla sin comparar visualmente.
- Pulso radial debe producir un cuadro completamente negro durante el silencio sostenido. Su estado no debe conservar un radio mínimo que ilumine las teclas centrales.

### Tests y límites

Los tests cubren tonos sintéticos de 55 Hz y 440 Hz, silencio, resolución de FFT y canales en contrafase. Los tests del motor también cubren la reactividad de los presets. Retro Snake se prueba en la suite general de renderizado. Esto prueba propiedades matemáticas, no la calidad perceptual con música real.
La validación manual debe incluir un tema con bombo/subgrave, otro con bajo sostenido y uno con predominio de medios/agudos. Registrar el resultado real antes de reajustar umbrales.

## Área de notificación de Windows

- Dependencia: tray-icon, solo para Windows.
- El icono se crea durante el primer update de egui, una vez que el bucle de eventos ya está ejecutándose en el hilo principal.
- minimize_to_tray está activado por defecto y se puede desactivar desde la interfaz.
- Con la opción activa, la X cancela el cierre y oculta la ventana. La app y el hilo del teclado permanecen activos.
- Clic izquierdo o doble clic vuelve a mostrar la ventana.
- El menú contextual alterna entre mostrar/ocultar la ventana y entre iniciar/detener el modo en vivo, según el estado actual. La opción de salir permanece fija.
- Salir ejecuta Cmd::Quit, espera al worker y restaura el teclado si estaba en modo en vivo.
- Si falla la creación del icono, el error se escribe en k673-tray.log y la ventana conserva el cierre normal.
- Los callbacks de tray-icon envían acciones por un canal y llaman a egui::Context::request_repaint para despertar el hilo de interfaz incluso cuando la ventana está oculta.

## Interfaz y rendimiento

- Tema monocromático de carbón y grafito, con texto en grises y color reservado para estados funcionales (iniciar/detener, conexión y advertencias). Evitar paletas decorativas, gradientes y tarjetas indiscriminadas. En Windows, la ventana conserva el efecto Acrylic de DWM mediante `SetWindowCompositionAttribute`; la opción Fondo de vidrio ajusta la opacidad del tinte, no el radio de desenfoque. Esta API no está documentada por Microsoft y puede variar entre versiones o estados de ventana. Si no está disponible, la interfaz conserva el tema translúcido sin garantizar el blur.
- La escala global usa `egui::Context::set_zoom_factor` y se persiste en `Settings.ui_scale`. Rango permitido: 75% a 150%.
- El slider de escala no debe aplicar el nuevo zoom mientras está siendo arrastrado, porque el cambio de escala mueve el propio control bajo el cursor. Aplicar el zoom al soltar el slider; Ctrl + rueda puede seguir aplicándolo directamente.
- La pantalla Estudio actual usa una biblioteca vertical fija a la izquierda (búsqueda y presets agrupados por Audio/RGB) y un escenario a la derecha. El escenario contiene encabezado del efecto, vista previa redimensionable y controles contextuales con scroll propio. No describir esta versión como galerías horizontales ni como un workspace vertical de ancho completo.
- Preferencias es una pantalla completa independiente seleccionada desde la navegación superior. No debe abrirse como `Area` superpuesta ni permitir que se vea texto del Estudio a través del fondo. Su superficie debe ser opaca y legible.
- Mantener la documentación alineada con la estructura real de `main.rs`: biblioteca lateral izquierda y escenario a la derecha. Si cambia la jerarquía, actualizar también el README y las pruebas manuales.
- La biblioteca actual no tiene un panel plegable ni una animación de apertura/cierre. No reintroducir dependencias de animación de sidebar sin un cambio explícito de diseño.
- La vista previa es el foco del escenario central. Usar una base grafito neutra y bordes discretos, sin una tarjeta exterior decorativa. El encabezado identifica el efecto y su tipo; el pie informa FPS, teclas excluidas y estado local/en vivo sin competir visualmente con el teclado.
- Ctrl + rueda del mouse se lee mediante `InputState::zoom_delta`. El zoom debe actualizarse en pasos globales, no reconstruyendo tamaños de fuente o widgets individualmente.
- `Settings.per_preset` activa la configuración independiente. `preset_options` almacena un `PresetOptions` por ID de preset. Los ajustes compartidos siguen siendo el modo predeterminado para mantener compatibilidad con archivos anteriores.
- Al cambiar de preset con la opción activa, guardar primero el snapshot actual, luego cargar el existente. Un preset sin snapshot hereda los valores actuales en su primera selección.
- `minimize_to_tray` y `ui_scale` son preferencias de aplicación, no parámetros de efecto y no deben copiarse a los snapshots.
- No agregar otro framework visual. Egui ya está integrado.
- La vista previa representa 81 teclas y no debe enviar escrituras HID.
- El usuario reportó unos 38 MB de RAM en una versión anterior. No usar ese dato como objetivo de optimización si no hay un problema real de rendimiento.
- No afirmar mejoras de FPS sin una medición repetible.

## Persistencia y seguridad

- Ajustes: %APPDATA%/k673-tray/settings.json.
- Log: %APPDATA%/k673-tray/k673-tray.log.
- Copia de seguridad temporal del teclado: livebase.json.
- Settings usa serde(default) para admitir JSON anteriores.
- atomic_write escribe en temporal y reemplaza el destino.
- Nunca borrar la copia de recuperación hasta verificar la restauración del teclado.
- Cada campo persistente nuevo debe tener un valor predeterminado y un test de migración.

## Pruebas antes de publicar

1. cargo test --release
2. cargo build --release --locked (después de que cargo test haya resuelto la dependencia nueva y actualizado Cargo.lock en el entorno CI).
3. Revisar resultado de Windows Actions y el artefacto.
4. Probar en Windows con el teclado conectado por USB:
   - abrir y cambiar presets sin iniciar modo en vivo;
   - iniciar/detener y confirmar restauración;
   - probar Pulso radial con la velocidad preferida;
   - probar Medidor de nivel, Impacto, Pulso radial, Ecualizador, Matriz de frecuencias y Resonancia con silencio, graves, medios y agudos;
   - cerrar con X y confirmar icono junto al reloj;
   - reabrir desde el icono;
   - usar Detener y restaurar teclado;
   - usar Salir y confirmar restauración;
   - comprobar que la opción de bandeja y la sensibilidad de graves se guardan.
5. Probar Ctrl + rueda y el control de escala, comprobar los límites 75%-150%, restablecer al 100% y confirmar que el valor persiste al reiniciar.
6. Activar los ajustes independientes, configurar dos presets con velocidades o colores distintos, alternar entre ellos y confirmar que cada uno recupera sus valores. Desactivar la opción y verificar que vuelven a compartir los ajustes.
7. Comparar RAM y CPU en reposo, con vista previa y en modo en vivo. La referencia anterior del usuario era aproximadamente 38 MB.
8. Probar el Estudio en ventanas anchas y estrechas: la biblioteca lateral debe conservar un ancho legible y el escenario debe adaptarse al espacio restante sin recortar la vista previa ni los controles. Probar la búsqueda con nombres parciales. Arrastrar la escala de interfaz y comprobar que el control no salta ni vuelve a 75%.
9. Probar la navegación entre Estudio y Preferencias: el cambio debe reemplazar la pantalla, no superponer un panel translúcido. Confirmar que el fondo de Preferencias es opaco, que todos sus controles son legibles y que volver al Estudio conserva el preset seleccionado y sus ajustes.
10. Probar los 21 presets actuales, confirmar que Retro Snake recorre correctamente las teclas, que los efectos RGB no requieren captura de audio y que los seis visualizadores de audio reaccionan de forma diferenciada a nivel, transitorios y contenido espectral. Marcar y desmarcar teclas en Teclas ignoradas y confirmar que permanecen negras en preview y modo en vivo. Confirmar que Pulso radial queda completamente apagado durante el silencio sostenido.
11. Probar el actualizador en dos escenarios distintos: sin releases (debe mostrar el estado informativo de que todavía no hay versión publicada, sin PowerShell visible) y con una release nueva que incluya `k673-live.exe` (comprobar descarga, aplicación, reemplazo y reinicio). La CI solo verifica compilación y tests, no el flujo real de actualización en una PC Windows.

## Reglas para cambios futuros

- Trabajar siempre en rama y PR. No editar main directamente.
- Leer este documento, README, archivo objetivo y sus tests antes de modificar.
- Todo cambio del analizador debe incluir señales sintéticas de graves, medios y agudos.
- Los cambios visuales no deben alterar el protocolo ni el ciclo de restauración.
- No declarar un cambio terminado hasta revisar logs de Actions y probar el artefacto correspondiente.
- Documentar decisiones, rangos de calibración y limitaciones nuevas aquí.


## Actualizaciones automáticas y publicación

- La app consulta únicamente la API de GitHub Releases del repositorio oficial `Nicx-ARG/k673-tray`.
- Las releases publicadas con tags `vX.Y.Z` adjuntan `k673-live.exe` al terminar los tests y la compilación de Windows.
- El actualizador descarga el asset de esa release por HTTPS y valida el host/ruta esperados antes de guardarlo en un directorio temporal.
- La consulta, descarga y aplicación usan PowerShell como proceso auxiliar en Windows. Todos los procesos se lanzan con `CREATE_NO_WINDOW` (y el instalador también con `-WindowStyle Hidden`) para que no aparezca una consola al usuario.
- `releases/latest` devuelve HTTP 404 cuando todavía no existe ninguna release publicada. Ese caso se traduce al estado `CheckResult::NoRelease` y se muestra como información normal, no como error. Un 404 no equivale a que el usuario ya tenga la última versión.
- Una release existente sin `k673-live.exe` se informa como error de empaquetado separado. Los errores HTTP distintos de 404 siguen mostrándose como errores de actualización.
- La versión de esta iteración es 0.1.8. Para publicar una actualización posterior hay que incrementar `package.version` en Cargo.toml, actualizar Cargo.lock y crear/push un tag coincidente `vX.Y.Z`. El workflow publica la release cuando recibe el tag `v*`; los pushes a ramas generan artefactos de prueba. El workflow no borra ni mueve tags existentes.
- La UI mantiene las operaciones de red fuera del hilo de egui. El usuario confirma la instalación antes de cerrar y reiniciar.
- La release estable más reciente documentada al actualizar este archivo es `v0.1.7`, publicada en https://github.com/Nicx-ARG/k673-tray/releases/tag/v0.1.7, con el asset `k673-live.exe`. La rama experimental `feat/fn-keymap-diagnostics` no publica releases automáticamente, sus builds de CI quedan como artefactos de prueba.
- Los artefactos de Actions siguen siendo builds de prueba y no forman parte del canal de actualizaciones.
- La primera instalación de un binario con el actualizador integrado sigue siendo manual, las versiones anteriores no pueden autoactualizarse porque no contienen este código.
- La app solo ofrece una actualización cuando la versión de GitHub Releases es numéricamente superior a `CARGO_PKG_VERSION`. Por lo tanto, una instalación `0.1.1` que consulte la release `v0.1.1` debe informar que ya está actualizada. Una instalación `0.1.1` debe detectar `v0.1.2` desde Preferencias > Buscar actualizaciones porque la comparación de versiones es numérica.
- La biblioteca de efectos se presenta como una lista vertical lateral dentro de la pantalla Estudio.
- Los eventos de la bandeja deben procesarse desde `eframe::App::logic`, no desde `ui`: eframe no ejecuta la interfaz cuando la ventana está oculta. La aplicación usa eframe 0.34, cuyo hook `logic` sigue activo en ese estado y recibe las solicitudes de repintado de los callbacks de `tray-icon`. El borde es redimensionable y la zona interactiva se amplía con `style.interaction.resize_grab_radius_side`.

- `Settings.sidebar_open` y `Settings.sidebar_width` se conservan únicamente para compatibilidad con archivos de configuración antiguos. La interfaz actual no los lee ni los modifica.
- `style.animation_time = 0.30` alarga un poco las transiciones. Egui solicita repintados mientras la animación está activa, por lo que una duración mayor aporta más cuadros intermedios en equipos donde el repintado no alcanza una frecuencia alta.
- El estilo de desplazamiento aumenta `bar_inner_margin` para que el thumb no quede pegado a los nombres de los presets. Si se modifica el tema, conservar una separación visible entre ambos.


## Ajustes de la iteración posterior a 0.1.1

- El menú de la bandeja refleja el estado actual: mostrar/ocultar ventana e iniciar/detener modo en vivo. La acción de salir es permanente.
- En el panel derecho, cuando el ancho disponible es inferior a 390 puntos, los controles se apilan verticalmente y ocupan el ancho disponible para evitar que sliders y opciones queden recortados al redimensionar.
- El analizador de graves combina RMS y pico en la banda 30-180 Hz, usa normalización adaptativa independiente y umbrales de ataque menos restrictivos. La referencia de graves libera más rápido (0,95/s) para recuperarse después de transitorios fuertes. Esto es una hipótesis de calibración que necesita validación con música real, no una garantía de que detecte igual todos los temas.
- El antiguo preset estático Luz perla pasa a llamarse Nácar y utiliza una variación lenta de tonos pastel perlados, en lugar de una única luz beige fija.
- Retro Snake recorre el teclado en un circuito continuo a 9 teclas por segundo antes del multiplicador de velocidad, prolonga el paso por la barra espaciadora y vuelve desde LCtrl por LShift, PgDn y PgUp. Usa una cola interpolada de 7,5 pasos para evitar parpadeos entre slots.
- Raindrop se retiró por falta de legibilidad en el teclado físico.
- El panel Teclas ignoradas presenta las teclas por filas físicas, con controles tipo tecla. En la distribución española, el slot 189 se identifica como Ñ.
- La interfaz actual conserva una biblioteca lateral a la izquierda y un escenario a la derecha. Preferencias reemplaza la pantalla Estudio y se muestra como página completa. La compilación y los tests no validan por sí solos la jerarquía visual ni la legibilidad en Windows, esos puntos requieren revisión manual del artefacto.

- La vista previa del teclado puede ocupar hasta 1240 puntos para aprovechar mejor el espacio central en pantallas grandes. La paleta de controles se ajustó hacia grafito cálido y tonos tierra para reducir el contraste azulado genérico.


## Catálogo de presets v0.1.2

- Se retiraron Arcoíris diagonal, Lluvia neón, Pulso central, Escáner, Cometas, Relámpagos, Latido, Respiración, Atardecer, Luciérnagas, Nácar, Hielo, Brasa, Espectro y Espectro espejo.
- Se conservaron Chispas, Retro Snake, Medidor de nivel, Impacto y Pulso radial, además de Aurora, Fuego, Océano y Lava.
- Se incorporaron cuatro RGB de paleta contenida: Bruma, Órbita, Marquesina y Ceniza.
- Se incorporaron cuatro visualizadores de audio: Pulso de graves, Voces, Agudos y Cascada espectral.
- Los nuevos visualizadores tienen pruebas sintéticas de respuesta a sus bandas objetivo.
- El mínimo de Fondo de vidrio se reduce de 45% a 20%. El control ajusta la intensidad del tinte Acrylic, no el radio de blur del sistema.
- Los ajustes de instalaciones anteriores que apunten a presets retirados pasan automáticamente al preset predeterminado Bruma, evitando que un ID inexistente llegue al motor JavaScript.


La publicación de `v0.1.2` se ejecutó desde la rama de versión `v0.1.2`. El workflow publica la release únicamente desde ramas `v*`, usa el nombre de la rama como tag y evita una segunda publicación cuando GitHub emite el evento del tag creado.


## Editor experimental de matrices de teclas

La rama `feat/fn-keymap-diagnostics` incorpora un inspector de cuatro capas (Base, Fn1, Fn2 y Tap) y un borrador local por capa. La consulta HID es exclusivamente de lectura. La vista física usa las posiciones del layout K673 y traduce cada tecla visible al `matrix_index` definido en `KB.ini`; Mute (K82) aparece como control separado. La vista lógica de 12 columnas sigue disponible para inspeccionar también slots no asociados a teclas visibles. Cada entrada se conserva como cuatro bytes y el usuario puede cambiar esos bytes en el borrador, comparar contra el original, descartar modificaciones y exportar JSON local.

### Decodificación confirmada parcialmente

El análisis estático externo de `OemDrv.exe` identifica `CDevG5KB` para la ruta cableada y reporta estas ramas de `EncodeKey`:

- `00 mod vk2 vk1`: registro estándar, se muestran los dos campos VK sin asignarles todavía un nombre de tecla.
- `01 button mode parameter`: acción de mouse, campos conservados.
- `02 00 usage_hi usage_lo`: uso Consumer de 16 bits.
- `03 loop repeat index`: referencia de macro.
- `08 00 00 00`: tecla Fn.
- `09`: familia especial con transformación de parámetro dependiente del subtipo. Se mantiene raw hasta reconstruir todos los casos.

No se etiquetan otros códigos por analogía. La tabla física K1–K82 de `KB.ini` ya está incorporada en `src/keymap.rs` y se usa para seleccionar teclas sobre el layout real de la aplicación. El índice de matriz procede del último campo de cada entrada `Kx`; no se debe equiparar con el slot RGB (`off / 3`), que es un espacio de índices distinto.

### Formato de borrador

Los archivos `keymap-layer-N-draft.json` se guardan en el directorio de datos de la aplicación. Contienen `format=k673-keymap-draft`, versión 2, capa, tamaño de entrada, bytes por registro, volcado hexadecimal y huella hexadecimal de la matriz original. Al volver a abrir una capa, el borrador se restaura solo si coincide con la lectura de origen actual, evitando aplicar por accidente un borrador viejo a una matriz distinta. Son borradores de trabajo, no archivos aplicables al firmware.

### Bloqueos de seguridad

No agregar comandos de escritura `SetMatrix (0x03)` a la interfaz. Para habilitarlos se necesita reconstruir el encoder completo, mapear los índices físicos, confirmar tamaño de matriz por capa en hardware y diseñar escritura con verificación de lectura posterior y restauración. El botón actual nunca escribe al teclado.


### Editor semántico de acciones confirmadas

El inspector ofrece controles semánticos para HID estándar, Consumer, Mouse, Macro y Fn. Cada variante se vuelve a codificar únicamente con la disposición de bytes reportada para su rama de `EncodeKey`; los registros desconocidos, incluida la familia `0x09`, siguen en modo raw. La edición hexadecimal avanzada permanece disponible para diagnóstico. `KeyAction::encode_known` tiene pruebas de ida y vuelta byte por byte y casos Consumer de 16 bits. Esto no habilita escritura al dispositivo: el encoder cubre formatos de registro conocidos, no la secuencia completa de transporte ni la confirmación del firmware.


### Persistencia segura del borrador y validación de identidad

Los JSON de keymap se guardan mediante la misma primitiva de reemplazo atómico que usa la configuración de la aplicación: archivo temporal exclusivo, escritura completa, `sync_all` y renombrado al destino. Así, un cierre inesperado durante el guardado no debería dejar un JSON parcialmente escrito.

Antes de leer las capas, el diagnóstico valida la firma completa del firmware `03 00 00 00 00 BA`. No alcanza con coincidir en VID/PID. Una identidad distinta o truncada detiene la consulta antes de enviar comandos `GetMatrix`.

Las pruebas nuevas verifican:
- Ida y vuelta exacta de cada variante semántica conocida sobre combinaciones de campos.
- Conservación raw de registros malformados o de opcode todavía no confirmado.
- Aceptación exclusiva de la firma BA esperada para el perfil K673SP.


La misma firma de firmware se comprueba también antes de entrar al modo en vivo, antes de consultar la configuración para la recuperación manual y en cada intento de restauración, incluidas las reconexiones. Esto evita que un dispositivo distinto que comparta `258A:010C` reciba el parche de modo en vivo o una restauración automática.

Antes de iniciar una nueva sesión, `ensure_no_pending_base` bloquea el inicio si queda un backup de una sesión anterior. También bloquea y conserva archivos `livebase.json` corruptos o ilegibles para impedir que se sobrescriba silenciosamente la única copia disponible. El botón Recuperar distingue ese caso y no borra el archivo.


### Vista previa 3D nativa

La vista previa principal usa `src/preview_3d.rs` y se dibuja dentro del rectángulo original de `draw_keyboard_canvas()` con `egui::Painter`. El backend de `eframe` sigue siendo `glow`, pero esta implementación evita introducir callbacks GL propios y recursos GPU externos: el teclado tiene 81 teclas y la proyección por caras ordenadas mantiene el coste acotado, sin tocar el motor QuickJS ni la salida HID. Las posiciones y dimensiones se toman de `Engine::keys()`, que se alimenta directamente de `K673.KEYS`; los RGB llegan desde `Shared::colors` por el flujo de vista previa existente.

La carcasa incluye placa, laterales extruidos, tapas con bisel, perfil escalonado por fila y sombreado RGB. Arrastrar dentro del teclado rota la cámara con límites de inclinación; el doble clic restablece la orientación. El editor de mapa físico conserva su vista 2D interactiva.
