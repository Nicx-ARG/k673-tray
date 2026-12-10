# Análisis del software oficial K673 (OemDrv.exe)

Fecha del análisis: 2026-12-10.

Este documento registra únicamente lo que se pudo verificar en los archivos aportados:
- `OemDrv.exe`
- `Cfg.ini`
- `KB.ini`

No se ejecutó el instalador ni el programa. No se enviaron comandos al teclado durante este análisis.

## Identidad del dispositivo según KB.ini

El archivo identifica el dispositivo con:

| Campo | Valor |
|---|---|
| VID / PID cableado | `258A:010C` |
| VID / PID inalámbrico | `3554:FA09` |
| Firma `Psd` | `03 00 00 00 00 BA` |
| `Fw` | `24` |
| `Name` | `K673RGB-PRO-MAX Keyboard` |
| `ShortName` | `RGB-PRO-MAX` |
| `LayerNum` | `4` |
| `MaxEftKeyIndex` | `81` |
| `KeyNotToSet` | `81` |
| `DefLedIndex` | `10` |

La firma coincide byte por byte con la identidad BA observada previamente en el teclado conectado.

**Importante:** `LayerNum=4` demuestra que la configuración del software oficial declara cuatro capas para este perfil. No demuestra por sí sola que el comando de lectura `0x83` del protocolo de referencia usado por este proyecto permita leer cuatro capas ni que el formato de 504 bytes sea el correcto para el firmware BA.

## Capas y asignaciones

`KB.ini` contiene las secciones:
- `[KEY]`: mapa base y geometría visual de 81 teclas, con códigos de tecla e índices internos.
- `[FN1]`: asignaciones de funciones Fn, expresadas como códigos de uso/acción.
- `[FN2]`: sección presente, sin entradas.
- `[Tap]`: sección presente, sin entradas.

Por lo tanto, el perfil declara cuatro capas, pero el archivo solo contiene asignaciones explícitas en la capa base y en FN1. FN2 y Tap están vacías en este perfil. No se debe inferir que estén ausentes del firmware ni que tengan un formato de almacenamiento determinado.

El mapa base contiene una entrada adicional multimedia `K82` para Mute. El dibujo principal llega hasta `K81`; `MaxEftKeyIndex=81` y `KeyNotToSet=81` son parámetros separados y no deben interpretarse como un recuento directo de entradas del archivo.

## Capacidades visibles en la configuración

El perfil incluye parámetros para:
- RGB y efectos: `LedOpt1` a `LedOpt20`, `RGBIndex`, `GameRGBIndex`, `Light`, `Speed`, `LedMask`, `DefLedIndex`.
- Configuración por tecla y grupos: `GaoshouKey1`, `GaoshouGroupNum`, `GaoshouIndex`.
- Macros y funciones: las asignaciones Fn están presentes y el ejecutable contiene rutinas de gestión de macros.
- Distribución visual: coordenadas y códigos para cada tecla en `[KEY]`.

Las filas `LedOpt` tienen siete campos y el comentario del propio archivo dice `hw effect speed light direct random color`. Esto documenta la organización de esos campos en el perfil, pero no identifica el significado binario de los comandos HID que los guardan.

## Hallazgos del ejecutable

Propiedades PE verificadas:
- PE32, x86, aplicación GUI de Windows.
- Fecha PE: 2024-09-09.
- Tamaño: 2,642,944 bytes.
- SHA-256: `4f3eab8b3f6a7d15ceb89a1350d1abebfe9b9153dc036eecfd662dc22452dc70`.
- Importa `HID.DLL` y utiliza `HidD_GetFeature` y `HidD_SetFeature`.
- Importa SetupAPI para enumeración de interfaces HID.

Cadenas internas relevantes encontradas:
- `CDev3632::SetMatrix layer=%d`
- `CDev3632::GetMatrix layer=%d`
- `CDev3632::SetMacro`
- `CDev3632::SetLED`
- `CDev3632::GetLED`
- `CDev3632::SetOnBoard`
- `CDev3632::GetOnBoard`
- `SetLedRgbTab`
- `SetGame`
- `SetScreenParam`
- `ResetDevice`
- `FillMatrix (nMatrixNum=%d, nMaxFnNum=%d, bSyncKB=%d)`
- `Fn Matrix (Single key func)`
- `Fn Matrix (Fn Combo key func)`
- `WriteMacroData %d`
- `SetKeyMatrix error`

También aparecen mensajes de transporte que indican validación de comando, índice de paquete, CRC, longitud de respuesta, timeout y reintentos. Esto sugiere que el transporte oficial tiene una capa de paquetes más elaborada que una escritura HID aislada.

**No se recuperaron todavía las implementaciones de esas funciones ni los bytes exactos de sus comandos.** Las cadenas son evidencia de funciones y rutas internas, no una especificación del protocolo.

## Configuración global

`Cfg.ini` declara:
- `Title=Redragon K673RGB-PRO`
- `Appdir=BYCOMBO4`
- `Ver=0x200`
- Interfaz en español disponible mediante `Lang3=Español,Spanish`.

El título genérico de la aplicación y el nombre interno `K673RGB-PRO-MAX` del perfil no bastan para concluir que el teclado físico sea una variante MAX distinta. Los VID/PID y la firma de firmware son la identificación más específica disponible en estos archivos.

## Consecuencias para k673-tray

1. **No ampliar todavía el lector de keymap a una cuarta consulta.** La existencia de cuatro capas en `KB.ini` no valida el comando `0x83`, su longitud ni sus argumentos para la firma BA.
2. El lector actual de tres capas sigue siendo un sondeo de diagnóstico basado en una referencia de protocolo, no una implementación validada del transporte oficial para BA.
3. El siguiente paso de ingeniería debe ser reconstruir el transporte `CDev3632` y sus comandos a partir del código máquina del ejecutable, en especial el framing, los índices de paquete y el CRC.
4. La estructura del perfil `KB.ini` ya permite construir una representación de teclado y de las asignaciones base/Fn para la interfaz, pero no debe confundirse con una lectura confirmada de la memoria del teclado.
5. No habilitar escrituras de keymap ni macros hasta verificar el formato de paquete y probar primero lecturas de solo lectura que coincidan con el software oficial.

## Límites de este análisis

- No se ejecutó `OemDrv.exe`.
- No se modificó firmware ni memoria del teclado.
- No se conoce todavía el CRC ni el formato exacto de los paquetes `CDev3632`.
- Las secciones `FN2` y `Tap` están vacías en el perfil aportado.
- El valor `LayerNum=4` pertenece al perfil de configuración, no constituye por sí mismo evidencia de cuatro respuestas válidas al comando `0x83`.
