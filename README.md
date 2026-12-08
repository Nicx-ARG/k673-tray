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
- **Color**: "Original del preset" o "Un solo color" (selector, paleta o los 10 colores rápidos, con blanco incluido). Con un solo color se conserva el movimiento del efecto pero en ese color.
- **Nivel de negro**: apaga del todo los colores muy tenues, que son los que dejaban un fondo de color. Subilo si todavía queda un fondo.
- Podés minimizar la ventana: el efecto sigue y la vista previa se detiene para no gastar CPU.
- El audio es lo que suena por la salida de audio predeterminada (incluye notificaciones y Discord).
- Si la app se cerró a la fuerza en medio del modo en vivo, aparece **Restaurar configuración anterior**. No escribe nada si la configuración actual no tiene los cambios del modo en vivo.
- Windows puede mostrar un aviso de SmartScreen porque el `.exe` no está firmado.

## Visualizadores de audio

La lista de efectos de audio está deliberadamente enfocada en visualizadores, no en animaciones RGB:
- **Medidor de nivel**: muestra la intensidad general del audio.
- **Espectro**: representa las 18 bandas de frecuencia.
- **Espectro espejo**: distribuye las bandas de forma simétrica desde el centro.
- **Pulso radial**: expande una forma circular desde el centro del teclado según la energía del audio, con variación moderada por frecuencia. La ganancia de respuesta está al 50%.
- **Impacto**: expande un pulso de color cálido con cada golpe detectado.

También están **Nácar**, **Hielo**, **Brasa** y **Retro Snake**, que recorre el teclado en un circuito continuo con una cola de brillo degradado.

En **Teclas ignoradas** podés seleccionar teclas individuales en una representación ordenada por filas del teclado físico. El mapa muestra **Ñ** en la distribución española. para que reciban negro durante el modo en vivo y en la vista previa. Esto no desactiva eléctricamente sus LED, envía RGB negro en cada cuadro.

La selección actual tiene 24 presets: 19 efectos que no usan audio y cinco visualizadores de audio. Se retiraron los otros 17 presets de audio que no encajaban con esta selección.

## Si algo falla
El registro está en `%APPDATA%\k673-tray\k673-tray.log` (también guarda ahí tus ajustes). Pasámelo.

## Qué está probado y qué no
La suite de Windows CI comprueba que los 24 presets generan cuadros válidos, que los visualizadores de audio reaccionan a señales sintéticas, que la velocidad cambia la animación, que los ajustes por preset se aíslan correctamente, que el zoom y las preferencias se serializan y que se conservan los ajustes antiguos con valores predeterminados para los campos nuevos. En Linux se probaron el protocolo con un teclado simulado, la vista previa sin escrituras, el modo en vivo con restauración, la recuperación, el color único y el nivel de negro. El usuario confirmó el funcionamiento del ejecutable y de los visualizadores existentes en Windows. El control de velocidad todavía necesita una prueba física; tampoco se midió el rendimiento sostenido a 45 o 60 FPS.

## Cómo está armado
`proto.rs` (protocolo), `hidio.rs` (hidapi), `audio.rs` (captura y espectro), `engine.rs` (presets en JavaScript con QuickJS: los mismos archivos de la página), `session.rs` (vista previa, modo en vivo y restauración), `main.rs` (ventana con egui). Fuente del protocolo: HIDra (GPL-3.0). Código propio.


## Área de notificación y controles de graves

En Windows, la opción de comportamiento de ventana puede dejar la app en el área de notificación al cerrar con la X. El menú permite volver a abrir, detener/restaurar el teclado o salir. La función se crea dentro del bucle de eventos y registra el error en el log si Windows no permite crear el icono.

La captura de audio ahora conserva los canales izquierdo y derecho para evitar cancelaciones por fase antes de la FFT. Usa 4096 muestras y las magnitudes de ambos canales se combinan después del análisis. El nuevo control **Respuesta de graves** ajusta de forma independiente la ganancia del detector.

## Guía técnica para continuar

Las decisiones de arquitectura, restricciones del protocolo, lógica del analizador, migración de ajustes, comportamiento de la bandeja y pruebas pendientes están documentadas en [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).


## Actualizaciones desde la aplicación

La sección **Actualizaciones** consulta GitHub Releases, descarga la versión estable y la aplica al reiniciar. Las comprobaciones y descargas se ejecutan en segundo plano, sin abrir una ventana de PowerShell. Si todavía no hay ninguna release publicada, la app lo informa como tal, no como un error ni como que ya tenés la última versión. Para que el canal funcione tiene que existir una release estable con el asset `k673-live.exe`. La primera versión pública ya está disponible como `v0.1.1` en GitHub Releases. La primera instalación de esta función requiere instalar manualmente ese ejecutable si todavía se usa una versión anterior sin actualizador. La app solo descarga versiones superiores a la instalada, por lo que `0.1.1` no ofrece `0.1.1` como actualización.
