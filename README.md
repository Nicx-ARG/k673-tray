# K673 en vivo

App de Windows en Rust, con ventana y vista previa, que manda al Redragon K673SP (por cable USB) presets en vivo propios y reactivos al audio. No usa navegador. El editor por tecla y los perfiles siguen en la página web.

## Cómo conseguir el .exe (sin instalar nada en tu PC)
1. Entrá a tu repositorio de GitHub, borrá los archivos de la versión anterior (o creá un repositorio nuevo) y subí todo el contenido de esta carpeta con **Add file > Upload files**, incluida la carpeta `.github`. Si `.github` no se sube, creá `.github/workflows/build.yml` con **Add file > Create new file** y pegá el contenido de ese archivo.
2. Pestaña **Actions**: se ejecuta sola ("build"). Tarda unos 6 a 12 minutos.
3. Cuando termina en verde, bajá **k673-live** de *Artifacts*: es un zip con `k673-live.exe`.
4. Si el build falla, copiá las últimas líneas rojas del log y pasámelas.

## Uso
- Cerrá la página web (las dos no pueden usar el teclado a la vez) y abrí `k673-live.exe`.
- **Elegí un preset** en la biblioteca horizontal del Estudio. Los efectos se agrupan en galerías independientes de Audio y RGB, con búsqueda por nombre. La vista del teclado se actualiza al instante, sin tocar el dispositivo.
- **Velocidad del efecto**: cambia el ritmo de las animaciones entre 25% y 200%. Es independiente de los FPS que se envían al teclado.
- **Ajustes por preset**: activá "Guardar ajustes independientes por preset" para que cada efecto recuerde sus FPS, velocidad, brillo, nivel de negro, sensibilidad y color. Los presets sin una configuración guardada heredan los valores actuales la primera vez que los seleccionás.
- **Escala de interfaz**: ajustala con el control de la aplicación o con Ctrl + rueda del mouse. El rango es de 75% a 150% y se guarda entre sesiones.
- El Estudio usa una composición vertical de trabajo: encabezado del efecto, galerías horizontales de Audio y RGB, escenario del teclado a ancho completo y controles contextuales desplegables debajo. Preferencias es una pantalla independiente, opaca y sin superponerse al Estudio.
- **Iniciar en el teclado** lo manda al teclado. **Detener y restaurar** (o cerrar la ventana) devuelve la configuración del teclado y la verifica.
- **Color**: "Original del preset" o "Un solo color", con selector cuadrado, rueda circular o triángulo. Incluye 10 colores rápidos y hasta 12 colores personalizados guardados.
- **Nivel de negro**: apaga del todo los colores muy tenues, que son los que dejaban un fondo de color. Subilo si todavía queda un fondo.
- Podés minimizar la ventana o abrir Preferencias: el efecto en vivo sigue funcionando, pero la vista previa se pausa para no gastar CPU.
- El audio es lo que suena por la salida de audio predeterminada (incluye notificaciones y Discord).
- Si la app se cerró a la fuerza en medio del modo en vivo, aparece **Restaurar configuración anterior**. No escribe nada si la configuración actual no tiene los cambios del modo en vivo. Al detener normalmente, si Windows perdió el handle USB, la app vuelve a abrir el K673 y reintenta la restauración. Si el teclado sigue desconectado, conserva la copia anterior para que puedas recuperarla al reconectarlo.
- Windows puede mostrar un aviso de SmartScreen porque el `.exe` no está firmado.

## Presets

La biblioteca incluye 19 presets, separados automáticamente entre 13 RGB y 6 visualizadores de audio.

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
- **Rastro de teclas**: conserva una estela breve de las últimas teclas pulsadas.

Los efectos reactivos reciben pulsaciones desde la interfaz HID del K673 conectado por USB, no desde un hook global de Windows. Los visualizadores de audio pueden usar **Shadow** para apagar brevemente una tecla iluminada cuando se pulsa y devolverle el brillo con una transición corta. La captura de audio se activa únicamente al seleccionar un visualizador de audio.

En **Teclas ignoradas** podés seleccionar teclas individuales en una representación ordenada por filas del teclado físico. El mapa muestra **Ñ** en la distribución española. Las teclas excluidas reciben RGB negro en la vista previa y en el modo en vivo.


## Apariencia y controles

Hay nueve paletas, con prioridad en variantes oscuras. El fondo de ventana permite elegir Acrylic, desenfoque básico de Windows u opaco. La intensidad controla el tinte y no la fuerza del desenfoque. Los ajustes de audio incluyen sensibilidad general, graves y agudos, con enlaces opcionales entre cada banda y la sensibilidad general. El selector de color ofrece formas cuadrada, circular o triangular, diez muestras rápidas y hasta doce colores guardados.

En Preferencias también se puede limitar la frecuencia de la vista previa y reducir las animaciones de la interfaz.

## Si algo falla
El registro está en `%APPDATA%\\k673-tray\\k673-tray.log` (también guarda ahí tus ajustes). Si vuelve a aparecer un error HID después del reintento automático, pasá ese registro.

## Qué está probado y qué no
La suite de Windows CI comprueba que los 19 presets generan cuadros válidos, que los seis visualizadores de audio reaccionan a señales sintéticas, que los tres efectos reactivos responden a eventos simulados, que la velocidad cambia la animación, que los ajustes por preset se aíslan correctamente y que las preferencias se serializan con valores predeterminados compatibles. En Linux se probaron el protocolo con un teclado simulado, la vista previa sin escrituras, el modo en vivo con restauración y la recuperación. La detección de pulsaciones desde la colección HID del K673, el nuevo selector circular/triangular y los tres efectos de fondo todavía requieren comprobación en Windows con el teclado conectado. Tampoco se midió el rendimiento sostenido a 45 o 60 FPS.

## Cómo está armado
`proto.rs` (protocolo), `hidio.rs` (hidapi), `audio.rs` (captura y espectro), `engine.rs` (presets en JavaScript con QuickJS: los mismos archivos de la página), `session.rs` (vista previa, modo en vivo y restauración), `main.rs` (ventana con egui). Fuente del protocolo: HIDra (GPL-3.0). Código propio.


## Área de notificación y controles de graves

En Windows, la opción de comportamiento de ventana puede dejar la app en el área de notificación al cerrar con la X. El menú permite volver a abrir, detener/restaurar el teclado o salir. Los efectos reactivos leen la colección HID de teclado del Redragon K673 por USB, sin capturar las pulsaciones de otros teclados o aplicaciones.

La captura de audio ahora conserva los canales izquierdo y derecho para evitar cancelaciones por fase antes de la FFT. Usa 4096 muestras y las magnitudes de ambos canales se combinan después del análisis. El nuevo control **Respuesta de graves** ajusta de forma independiente la ganancia del detector.

## Guía técnica para continuar

Las decisiones de arquitectura, restricciones del protocolo, lógica del analizador, migración de ajustes, comportamiento de la bandeja y pruebas pendientes están documentadas en [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).


## Actualizaciones desde la aplicación

La sección **Actualizaciones** consulta GitHub Releases, descarga la versión estable y la aplica al reiniciar. Las comprobaciones y descargas se ejecutan en segundo plano, sin abrir una ventana de PowerShell. Si todavía no hay ninguna release publicada, la app lo informa como tal, no como un error ni como que ya tenés la última versión. Para que el canal funcione tiene que existir una release estable con el asset `k673-live.exe`. La versión estable anterior `v0.1.4` está publicada en [GitHub Releases](https://github.com/Nicx-ARG/k673-tray/releases/tag/v0.1.4), con el ejecutable `k673-live.exe`. La corrección de reconexión y rendimiento se publicará como `v0.1.5`. La siguiente publicación usa el mismo canal de actualizaciones, que compara la versión del binario con la etiqueta numérica de GitHub Releases. La app solo descarga versiones superiores a la instalada. La primera instalación de esta función requiere instalar manualmente ese ejecutable si todavía se usa una versión anterior sin actualizador.
