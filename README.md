# K673 en vivo

App de Windows en Rust, con ventana y vista previa, que manda al Redragon K673SP (por cable USB) presets en vivo propios y reactivos al audio. No usa navegador. El editor RGB por tecla y los perfiles de color siguen en la página web. Preferencias incluye un editor experimental de matrices de remapeo, todavía sin escritura al teclado.

## Cómo conseguir el .exe (sin instalar nada en tu PC)
1. Entrá a tu repositorio de GitHub, borrá los archivos de la versión anterior (o creá un repositorio nuevo) y subí todo el contenido de esta carpeta con **Add file > Upload files**, incluida la carpeta `.github`. Si `.github` no se sube, creá `.github/workflows/build.yml` con **Add file > Create new file** y pegá el contenido de ese archivo.
2. Pestaña **Actions**: se ejecuta sola ("build"). Tarda unos 6 a 12 minutos.
3. Cuando termina en verde, bajá **k673-live** de *Artifacts*: es un zip con `k673-live.exe`.
4. Si el build falla, copiá las últimas líneas rojas del log y pasámelas.

## Uso
- Cerrá la página web (las dos no pueden usar el teclado a la vez) y abrí `k673-live.exe`.
- **Elegí un preset** en la biblioteca lateral del Estudio. Los efectos se agrupan en secciones de Audio y RGB, con búsqueda por nombre. La vista del teclado se actualiza al instante, sin tocar el dispositivo.
- **Velocidad del efecto**: cambia el ritmo de las animaciones entre 25% y 200%. Es independiente de los FPS que se envían al teclado.
- **Ajustes por preset**: activá "Guardar ajustes independientes por preset" para que cada efecto recuerde sus FPS, velocidad, brillo, nivel de negro, sensibilidad y color. Los presets sin una configuración guardada heredan los valores actuales la primera vez que los seleccionás.
- **Escala de interfaz**: ajustala con el control de la aplicación o con Ctrl + rueda del mouse. El rango es de 75% a 150% y se guarda entre sesiones.
- El Estudio usa una biblioteca vertical a la izquierda y un escenario a la derecha. El escenario reúne el encabezado del efecto, la vista previa redimensionable y los controles contextuales con scroll propio. Preferencias reemplaza el Estudio como pantalla independiente.
- **Iniciar en el teclado** lo manda al teclado. **Detener y restaurar** (o cerrar la ventana) devuelve la configuración del teclado y la verifica.
- **Color**: "Original del preset" o "Un solo color", con selector cuadrado, rueda circular o triángulo. Incluye 10 colores rápidos y hasta 12 colores personalizados guardados.
- **Nivel de negro**: apaga del todo los colores muy tenues, que son los que dejaban un fondo de color. Subilo si todavía queda un fondo.
- Podés minimizar la ventana o abrir Preferencias: el efecto en vivo sigue funcionando, pero la vista previa se pausa para no gastar CPU.
- El audio es lo que suena por la salida de audio predeterminada (incluye notificaciones y Discord).
- Si la app se cerró a la fuerza en medio del modo en vivo, aparece **Restaurar configuración anterior**. No escribe nada si la configuración actual no tiene los cambios del modo en vivo. Al detener normalmente, si Windows perdió el handle USB, la app vuelve a abrir el K673 y reintenta la restauración. Si el teclado sigue desconectado, conserva la copia anterior para que puedas recuperarla al reconectarlo.
- Windows puede mostrar un aviso de SmartScreen porque el `.exe` no está firmado.


## Inspector experimental de remapeo

En Preferencias > Configuración del teclado podés consultar las cuatro capas del firmware (Base, Fn1, Fn2 y Tap). El layout físico permite seleccionar una tecla y saltar a su índice real de matriz, usando el mapa K1–K82 del `KB.ini` correspondiente al firmware BA. También hay una vista lógica de todos los slots. Cada registro conserva sus cuatro bytes y se puede editar con campos semánticos para las acciones confirmadas o mediante hexadecimal avanzado para las demás. Incluye deshacer/rehacer y borradores JSON locales.

**Esta función todavía no escribe en el teclado.** Los borradores son archivos de trabajo locales, no perfiles aplicables ni archivos de firmware. El mapa físico de 82 teclas ya está contrastado con `KB.ini` y las ramas HID, Consumer, Mouse, Macro y Fn tienen edición reversible. La escritura sigue deshabilitada porque todavía falta confirmar experimentalmente el formato de `SetMatrix`, su fragmentación real y un ciclo fiable de lectura posterior, comparación y rollback.


## Presets

La biblioteca incluye 21 presets, separados automáticamente entre 15 RGB y 6 visualizadores de audio.

### Audio
- **Medidor de nivel**: lectura horizontal del volumen general.
- **Impacto**: los golpes detectados generan ondas expansivas desde el centro.
- **Pulso radial**: las bandas y el nivel de audio deforman un anillo que permanece apagado durante el silencio.
- **Ecualizador**: barras de frecuencia verticales distribuidas por el teclado.
- **Matriz de frecuencias**: seis zonas independientes, cada una con su propia respuesta y patrón pulsante.
- **Resonancia**: una onda de intensidad y fase variables recorre las teclas según el contenido de la mezcla.

### RGB
- **Fuego**, **Océano**, **Chispas**, **Lava** y **Retro Snake**.
- **Bruma**: desplazamiento lento en azul grisáceo.
- **Órbita**: un foco elíptico con halo corto.
- **Marquesina**: una luz cálida recorre las teclas en secuencia.
- **Nebulosa**: capas suaves azul-violeta con variaciones de profundidad.
- **Eclipse**: un foco cálido y un borde de luz recorren el teclado.
- **Onda de tecla**: cada pulsación genera una onda que se propaga desde la tecla.
- **Destello de tecla**: la tecla pulsada se ilumina y se desvanece.
- **Rastro de teclas**: conecta suavemente las últimas teclas pulsadas con una estela espacial.
- **Halo de tecla**: ilumina la tecla pulsada y sus vecinas con un resplandor corto.
- **Eco de tecla**: envía una onda horizontal por la fila de la tecla pulsada.

Los efectos reactivos reciben pulsaciones con Windows Raw Input y filtran el dispositivo por VID/PID del K673, sin abrir una segunda conexión HID. La respuesta se puede adelantar al siguiente cuadro de animación y el retardo es configurable por preset. Los visualizadores de audio pueden usar **Shadow**, con intensidad, duración y retardo ajustables. La escala de intensidad de v0.1.7 duplica el efecto respecto de la anterior: 50% nuevo equivale a 100% anterior y 100% nuevo equivale a 200% anterior. La captura de audio se activa únicamente al seleccionar un visualizador de audio.

En **Teclas ignoradas** podés seleccionar teclas individuales en una representación ordenada por filas del teclado físico. El mapa muestra **Ñ** en la distribución española. Las teclas excluidas reciben RGB negro en la vista previa y en el modo en vivo.


## Apariencia y controles

Hay nueve paletas, con prioridad en variantes oscuras. El fondo de ventana permite elegir Acrylic, desenfoque básico de Windows u opaco. La intensidad controla el tinte y no la fuerza del desenfoque. Los ajustes de audio incluyen sensibilidad general, graves y agudos, con enlaces opcionales entre cada banda y la sensibilidad general. El selector de color ofrece formas cuadrada, circular o triangular, diez muestras rápidas y hasta doce colores guardados.

En Preferencias también se puede limitar la frecuencia de la vista previa y reducir las animaciones de la interfaz.

## Si algo falla
El registro está en `%APPDATA%\\k673-tray\\k673-tray.log` (también guarda ahí tus ajustes). Si vuelve a aparecer un error HID después del reintento automático, pasá ese registro.

## Qué está probado y qué no
La suite de Windows CI comprueba que los 21 presets generan cuadros válidos, que los seis visualizadores de audio reaccionan a señales sintéticas, que los cinco efectos reactivos responden a eventos simulados, que la velocidad cambia la animación y que los ajustes por preset se serializan con valores predeterminados compatibles. La medición interna registra cada cinco segundos el tiempo de captura de audio, motor JavaScript, envío HID, cuadro completo y construcción de la interfaz. El comportamiento físico de los nuevos efectos y la latencia deben validarse con el K673 conectado.

## Cómo está armado
`proto.rs` (protocolo), `hidio.rs` (hidapi), `audio.rs` (captura y espectro), `engine.rs` (presets en JavaScript con QuickJS: los mismos archivos de la página), `session.rs` (vista previa, modo en vivo y restauración), `main.rs` (ventana con egui). Fuente del protocolo: HIDra (GPL-3.0). Código propio.


## Área de notificación y controles de graves

En Windows, la opción de comportamiento de ventana puede dejar la app en el área de notificación al cerrar con la X. El menú permite volver a abrir, detener/restaurar el teclado o salir. Los efectos reactivos leen la colección HID de teclado del Redragon K673 por USB, sin capturar las pulsaciones de otros teclados o aplicaciones.

La captura de audio ahora conserva los canales izquierdo y derecho para evitar cancelaciones por fase antes de la FFT. Usa 4096 muestras y las magnitudes de ambos canales se combinan después del análisis. El nuevo control **Respuesta de graves** ajusta de forma independiente la ganancia del detector.

## Guía técnica para continuar

Las decisiones de arquitectura, restricciones del protocolo, lógica del analizador, migración de ajustes, comportamiento de la bandeja y pruebas pendientes están documentadas en [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).


## Actualizaciones desde la aplicación

La sección **Actualizaciones** consulta GitHub Releases, descarga la versión estable y la aplica al reiniciar. Las comprobaciones y descargas se ejecutan en segundo plano, sin abrir una ventana de PowerShell. Si todavía no hay ninguna release publicada, la app lo informa como tal, no como un error ni como que ya tenés la última versión. Para que el canal funcione tiene que existir una release estable con el asset `k673-live.exe`. La versión estable actual `v0.1.7` está publicada en [GitHub Releases](https://github.com/Nicx-ARG/k673-tray/releases/tag/v0.1.7), con el ejecutable `k673-live.exe`. La rama de desarrollo actual compila `0.1.8` y sus artefactos de Actions son builds de prueba, no releases estables. La versión `v0.1.8` refina la interfaz de ajustes y sustituye el indicador de vinculación por una animación de eslabones que se separan y se unen, conservando la indicación textual de que graves y agudos siguen la sensibilidad general. La siguiente publicación usa el mismo canal de actualizaciones, que compara la versión del binario con la etiqueta numérica de GitHub Releases. La app solo descarga versiones superiores a la instalada. La primera instalación de esta función requiere instalar manualmente ese ejecutable si todavía se usa una versión anterior sin actualizador.


En el inspector de keymap, las ramas de acción confirmadas también se pueden editar con campos semánticos (HID, Consumer, Mouse, Macro y Fn), además del panel hexadecimal avanzado. Las familias no verificadas permanecen como bytes raw. El planificador de tramas `SetMatrix` solo opera en memoria para pruebas, no se conecta al HID. La función sigue siendo un editor de borradores locales, sin escritura al teclado.
