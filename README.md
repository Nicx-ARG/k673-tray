# K673 en vivo (app de bandeja para Windows)

App chica en Rust que corre en la bandeja del sistema (al lado del reloj) y manda al Redragon K673SP, por cable USB, los presets en vivo: propios y reactivos al audio. No usa navegador. El editor por tecla y los perfiles siguen en la página web.

## Cómo conseguir el .exe (sin instalar nada en tu PC)
1. Creá una cuenta en github.com (gratis) y un repositorio nuevo, por ejemplo `k673-tray` (puede ser privado).
2. En el repositorio: **Add file > Upload files**. Arrastrá todo el contenido de esta carpeta, incluida la carpeta `.github`. Si la carpeta `.github` no se sube, creá el archivo a mano: **Add file > Create new file**, nombre `.github/workflows/build.yml` y pegá el contenido de ese archivo. Después **Commit changes**.
3. Pestaña **Actions**. Se ejecuta sola ("build"); si no, **build > Run workflow**. Tarda unos 5 a 10 minutos.
4. Cuando termina en verde, entrá a la ejecución y bajá **k673-tray** de la sección *Artifacts*. Es un zip con `k673-tray.exe`.
5. Si el build falla: copiá las últimas líneas rojas del log y pasámelas.

## Uso
- Cerrá la página web antes (las dos no pueden usar el teclado a la vez).
- Ejecutá `k673-tray.exe`. Aparece un icono con un anillo de colores (puede estar escondido en la flecha `^` de la bandeja). Clic para abrir el menú.
- Elegí un preset: arranca el modo en vivo. **Detener y restaurar** devuelve la configuración del teclado y la verifica. **Salir** también restaura.
- Cuadros por segundo, brillo y sensibilidad del audio están en el menú. Se recuerdan al reabrir.
- El audio es lo que suena por el dispositivo de salida predeterminado (incluye notificaciones y Discord).
- **Restaurar configuración anterior**: solo si la app se cerró a la fuerza en medio del modo en vivo. No escribe nada si la configuración actual no tiene los cambios del modo en vivo.
- Para que arranque con Windows: `Win + R`, escribí `shell:startup` y pegá ahí un acceso directo al `.exe`.
- Windows puede mostrar un aviso de SmartScreen porque el `.exe` no está firmado.

## Si algo falla
El registro está en `%APPDATA%\k673-tray\k673-tray.log`. Pasámelo.

## Qué está probado y qué no
Probado con un teclado simulado (Linux): protocolo, entrar y salir del modo en vivo con restauración, recuperación, los 29 presets y el análisis de audio. Sin probar en Windows: la conexión real con el teclado (se prueban las interfaces hasta que una responde con la identidad), la captura de audio (WASAPI loopback), el icono de bandeja y llegar a 45 o 60 cuadros por segundo.

## Cómo está armado
`proto.rs` (protocolo), `hidio.rs` (hidapi), `audio.rs` (captura y espectro), `engine.rs` (presets en JavaScript con QuickJS, los mismos archivos de la página), `session.rs` (modo en vivo y restauración), `main.rs` (bandeja). Fuente del protocolo: HIDra (GPL-3.0). Código propio.
