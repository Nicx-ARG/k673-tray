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

**Esta sección describe el estado anterior y queda supersedida por los hallazgos de la segunda pasada de desensamblado y las actualizaciones posteriores.** En particular, `CDev3632` es la ruta RF delegada, no el transporte USB cableado del K673 `Fw=24`. La ruta cableada relevante es `CDevG5KB`. Las escrituras de keymap y macros siguen deshabilitadas.

## Límites de este análisis

- No se ejecutó `OemDrv.exe`.
- No se modificó firmware ni memoria del teclado.
- No se conoce todavía el CRC ni el formato exacto de los paquetes `CDev3632`.
- Las secciones `FN2` y `Tap` están vacías en el perfil aportado.
- El valor `LayerNum=4` pertenece al perfil de configuración, no constituye por sí mismo evidencia de cuatro respuestas válidas al comando `0x83`.


## Observación del teclado conectado: lectura BA (2026-12-10)

El registro de K673 Studio aportado después del análisis estático contiene una consulta real de solo lectura:

- Identidad recibida: `03 00 00 00 00 BA`, coincidente con `Psd` de `KB.ini`.
- Las capas 0, 1 y 2 respondieron sin errores.
- Cada respuesta tuvo 512 bytes en bruto: 1 byte de Report ID, 7 bytes restantes de cabecera y 504 bytes de datos.
- La cabecera observada sigue el patrón `06 83 <capa> 00 01 00 F8 01`.
- Las ocho posiciones finales de los 504 bytes de datos son cero en las tres respuestas.
- Las capas base y Fn contienen datos no nulos. La respuesta de Fn2 contiene 504 bytes en cero.
- Resultado del sondeo: 3/3 respuestas, cero fallos.

Esto confirma que el firmware BA conectado responde al sondeo `0x83` con la longitud y la cabecera estructural que espera el lector actual. **No confirma el significado de los registros de cuatro bytes**, el orden físico de las teclas, ni que el formato sea compatible con escrituras. Tampoco confirma una cuarta capa. El hecho de que Fn2 responda con ceros puede significar una capa vacía o una región no utilizada; no permite distinguir ambas posibilidades.

### Rendimiento observado durante la prueba

Durante la sesión de Pulso radial (audio), los promedios registrados se mantuvieron aproximadamente en:

- Captura de audio: 0,32–0,79 ms.
- Motor del efecto: 2,42–4,30 ms.
- Cuadro completo: 2,80–4,74 ms.
- Interfaz: 0,62–1,22 ms.

Hubo picos aislados de cuadro de hasta 63,22 ms y de UI de hasta 43,01 ms. Los promedios no muestran un cuello de botella sostenido en audio, motor o HID; los máximos aislados no bastan para atribuir una causa. Este registro no es una medición formal de FPS ni demuestra que todos los cuadros cumplan un presupuesto fijo.

## Investigación externa de la familia CDev3632: pista, no equivalencia

Se encontró una auditoría pública de otro paquete de software Royal Kludge que identifica una clase `CDev3632`. En ese binario, distinto del `OemDrv.exe` de este proyecto, la implementación analizada construye registros de 20 bytes con marcador `0x13`, hasta 14 bytes de carga por paquete y suma aditiva en el byte 19. La auditoría también documenta selectores como `0x44`, `0x04`, `0x88` y `0x0B`.

Referencias de esa investigación:
- [Auditoría de framing y respuestas CDev3632, paquete 4.06](https://github.com/shubh-3011/rk-keyboard-software-research/blob/main/docs/rk-3632-response-semantics-audit.md)
- [Auditoría de framing y selectores CDev3632, paquete 4.6](https://github.com/shubh-3011/rk-keyboard-software-research/blob/main/docs/rk-v4.6-cdev3632-frame-and-selector-audit.md)

La coincidencia del nombre de clase es una pista útil para orientar el análisis estático, pero **no demuestra que ambos ejecutables compartan la misma implementación ni el mismo transporte**. La auditoría externa describe una ruta de registros de 20 bytes mediante `ReadFile`/`WriteFile`; el ejecutable K673 examinado aquí importa `HidD_GetFeature` y `HidD_SetFeature`. Hasta comparar las funciones y sus instrucciones en ambos binarios, no se deben copiar el framing, los selectores ni el checksum al K673 Studio.

### Próxima comprobación estática prioritaria

En el `OemDrv.exe` exacto, localizar las implementaciones de `CDev3632::GetMatrix` y `CDev3632::SetMatrix`, seguir sus llamadas hasta las rutinas HID y registrar:
1. Tamaño y contenido de cada buffer antes de `HidD_SetFeature` o después de `HidD_GetFeature`.
2. Identificador de reporte, offsets de comando/capa y longitud.
3. Cualquier fragmentación, contador de paquete, checksum o validación de respuesta.
4. Diferencias entre `GetMatrix`, `SetMatrix` y `FillMatrix`.

Hasta completar esa comparación, las tres capas del firmware BA permanecen como volcados opacos de solo lectura.

## Contraste con implementaciones públicas específicas del K673

Se inspeccionaron además dos referencias públicas centradas en el K673:

- [A7ALABS/redragon-k673-macos](https://github.com/A7ALABS/redragon-k673-macos), implementación para el receptor 2.4 GHz, declarada como reverse-engineered del software BeiYing/OemDrv y probada en hardware.
- [orgixmh/HIDra, sinowealth.rs](https://github.com/orgixmh/HIDra/blob/main/src-tauri/src/sinowealth.rs) y [devices.rs](https://github.com/orgixmh/HIDra/blob/main/src-tauri/src/devices.rs), implementación de Feature Reports para el K673SP.

### Lo que sí queda corroborado

1. El proyecto A7ALABS identifica explícitamente al configurador Windows como `OemDrv.exe`, con directorio de datos `BYCOMBO4`, coincidente con `Cfg.ini`.
2. A7ALABS documenta el receptor 2.4 GHz como Report ID `0x13` con 19 bytes de payload y comandos para perfil, paleta, colores por tecla y matriz de teclas. Su implementación reconstruye matrices de 126 registros de cuatro bytes.
3. HIDra implementa el transporte cableado SinoWealth con Feature Reports de 520 bytes, cabecera de ocho bytes y consulta de identidad `0x82`. La identidad BA observada en este teclado coincide con la especificación K673SP de HIDra.
4. El código cableado de HIDra separa explícitamente el protocolo Compx de 20 bytes del protocolo SinoWealth de 520 bytes. También limita las escrituras a comandos de iluminación conocidos, no implementa escrituras arbitrarias de matriz.

### Lo que no se debe trasladar al firmware BA por analogía

El formato de matriz de 126 × 4 bytes documentado por A7ALABS corresponde a la ruta del receptor 2.4 GHz. No valida que la consulta cableada `0x83` use el mismo orden, los mismos registros ni el mismo formato de escritura. Tampoco valida que el transporte CDev3632 del ejecutable Windows use los mismos bytes que el proyecto macOS: la API HID y la representación de reportes son distintas.

Por tanto, se mantienen separadas estas tres piezas:

| Ruta | Evidencia | Estado para keymap BA cableado |
|---|---|---|
| SinoWealth cableado, Feature Report 520 bytes | Identidad BA y lectura `0x83` de tres capas observadas en hardware | Lectura estructural confirmada; semántica de registros y escritura no confirmadas |
| Compx/CDev3632 por receptor, Report ID `0x13` | Implementación pública específica del K673, probada por su autor en RF | Referencia para RF; no trasladar al cable |
| `CDev3632` del OemDrv.exe oficial | Nombres de métodos y uso de `HidD_GetFeature`/`HidD_SetFeature` confirmados estáticamente | Falta desensamblar las funciones para conocer framing y CRC exactos |

### Estado del siguiente paso

La inspección de código fuente público ya no aporta evidencia suficiente para reconstruir el `GetMatrix`/`SetMatrix` cableado del ejecutable oficial. El avance requiere el binario exacto `OemDrv.exe` para desensamblar esas funciones y seguir las llamadas a HID. No se debe sustituir ese análisis con el framing de 20 bytes del receptor ni con el checksum de otros paquetes CDev3632.

## Segunda pasada de desensamblado: hallazgos reportados por Gemini (2026-12-10)

Se recibió un segundo informe de análisis estático de `OemDrv.exe`, supuestamente realizado con `objdump` y scripts Python. El informe identifica correctamente una separación arquitectónica que cambia la interpretación de las cadenas iniciales:

- `CDevG5KB` sería la implementación USB cableada seleccionada para `Fw=24`, VID/PID `258A:010C`, UsagePage `FF00` / Usage `01`, Feature Report ID `06`, longitud 520.
- `CDev3632` sería el delegado para el receptor 2.4 GHz, VID/PID `3554:FA09`, UsagePage `FF02` / Usage `02`, transporte `ReadFile`/`WriteFile`, reportes de 20 bytes.
- `CDev916KB` y los strings `Fn Matrix (Single key func)`, `Fn Matrix (Fn Combo key func)` y `SetKeyMatrix` corresponderían a otra familia de firmware (`Fw=22`), no al K673 `Fw=24`.

El informe atribuye a `CDevG5KB` los comandos cableados `GetMatrix=0x83` y `SetMatrix=0x03`, con cabecera de 8 bytes, fragmentos de hasta 512 bytes y reintentos de `HidD_SetFeature`. También reporta que `LayerNum=4` se usa para iterar las capas 0..3 y que las asignaciones Fn se almacenan en la capa 1. Estos hallazgos son plausibles y mucho más específicos que la primera pasada, pero todavía no se han contrastado byte por byte contra el ejecutable en este entorno.

### Conflicto pendiente: longitud de matriz

El informe de Gemini describe un máximo de 144 entradas de 4 bytes (576 bytes, dos paquetes) y recomienda consultar 576 bytes. Sin embargo, la captura real previa del K673 conectado muestra una respuesta de 512 bytes totales: 8 bytes de cabecera + **504 bytes de payload**, con cabecera `06 83 <capa> 00 01 00 F8 01`. Además, el lector actual del proyecto consulta 504 bytes y obtuvo respuestas completas en las capas 0, 1 y 2.

Por tanto, no deben mezclarse estos dos tamaños:

- **504 bytes / 126 entradas**: longitud realmente observada en las respuestas del firmware BA conectado.
- **576 bytes / 144 entradas**: máximo de buffer que Gemini atribuye a la ruta `ApplySetting` del software oficial. No está demostrado que sea la longitud utilizada por defecto para este teclado ni que el firmware BA devuelva 576 bytes.

El informe también menciona 96 índices físicos definidos en `KB.ini` (0..95). Esto no equivale necesariamente al tamaño de la matriz serializada: el ejecutable podría reservar slots adicionales o usar una longitud de matriz configurable.

### Capas: evidencia y límite

El informe atribuye a `FillMatrix` y `ApplySetting` un bucle de cuatro capas. La configuración `KB.ini` también declara `LayerNum=4`. La prueba real del dispositivo, sin embargo, solo consultó capas 0, 1 y 2. La capa 3 todavía no está observada en el hardware. No se debe ampliar silenciosamente el lector ni asumir que una lectura de capa 3 funciona hasta ejecutar una consulta de solo lectura y registrar su respuesta.

### Estado de implementación

No se habilitan escrituras de keymap ni macros a partir de este informe. Antes de implementarlas deben resolverse, como mínimo:

1. Obtener evidencia reproducible de la longitud exacta usada por `ApplySetting` para el perfil K673 BA: 504, 384 o 576 bytes.
2. Consultar de forma aislada la capa 3 con el mismo framing de lectura y registrar longitud/cabecera/respuesta.
3. Contrastar la estructura de los cuatro bytes por entrada con una lectura real del teclado y con los índices de `KB.ini`.
4. Confirmar el tratamiento de los fragmentos: en particular, si una lectura de 576 bytes requiere dos transacciones SetFeature/GetFeature y cómo se valida la cabecera de la segunda.
5. Implementar escritura detrás de una barrera explícita y solo después de contar con un respaldo legible del mapa original y una estrategia de restauración.

El informe de Gemini aporta direcciones virtuales, offsets y pseudocódigo útiles como guía de verificación, pero hasta disponer del binario y repetir el análisis de forma independiente, las direcciones y semánticas específicas se consideran **hallazgos reportados, no verificación independiente del proyecto**.


## Actualización de implementación: lector cableado de cuatro capas

Tras el informe de desensamblado de Gemini se actualizó el diagnóstico de solo lectura:

- `CDevG5KB` queda identificado como la ruta USB cableada para `Fw=24`; `CDev3632` corresponde al delegado RF y no se usa para el transporte cableado.
- El lector ahora contempla las cuatro capas `0..3`: Base, Fn1, Fn2 y Tap.
- Primero solicita el máximo de 576 bytes (144 entradas × 4 bytes), usando dos transacciones Feature Report: 512 y 64 bytes. Cada fragmento valida Report ID, comando, capa, cantidad/índice de paquete y longitud.
- Si el dispositivo no entrega correctamente la matriz de 576 bytes, el diagnóstico vuelve a consultar 504 bytes, tamaño que sí está observado en los volcados previos del firmware BA.
- Los datos permanecen opacos. No se decodifican ni se escriben matrices, macros o configuraciones de teclas.

Esta estrategia separa explícitamente el máximo del buffer que el driver oficial admite (576 bytes) del tamaño histórico ya observado en el dispositivo (504 bytes). El resultado de la próxima consulta física determinará si el firmware BA devuelve los dos fragmentos completos o si debe conservarse el fallback de 504 bytes. La cuarta capa Tap también queda pendiente de confirmación física.


## Modelo lossless de matriz

El módulo `src/keymap.rs` agrupa los datos en registros de cuatro bytes y permite conservarlos, modificarlos en memoria por capa e índice y serializarlos sin alterar los bytes no editados. Solo identifica como vacío el registro de cuatro ceros.

**No decodifica todavía teclas HID, multimedia, mouse ni macros.** Aunque el análisis estático identificó la función `EncodeKey`, no se debe dar por confirmada la semántica de cada variante hasta reconstruir y contrastar sus ramas y valores. La interfaz futura debe mostrar temporalmente los registros como datos sin interpretar, no asignarles etiquetas supuestas.



### Precisión sobre la semántica de los registros

Se retiró la clasificación provisional de registros por tipo. Los valores de opcode no deben inferirse solo por patrones plausibles: hasta verificar cada rama de `EncodeKey` y su decodificador complementario, el diagnóstico informa únicamente registros vacíos y no vacíos. Esta restricción evita mostrar asignaciones incorrectas o construir una futura escritura a partir de una interpretación especulativa.


## Inspector visual de matrices

La sección de configuración del teclado ahora conserva en memoria el último resultado de la consulta de solo lectura y permite inspeccionar Base, Fn1, Fn2 y Tap por separado. La tabla muestra el índice de matriz, los cuatro bytes hexadecimales y si el registro está vacío o permanece sin interpretar.

El inspector no asume que `matrix_index` sea una posición física del teclado. Tampoco convierte bytes en nombres de teclas ni ofrece todavía un botón para enviar cambios. Esa separación es intencional: primero se valida la correspondencia entre índices físicos y registros del firmware, después se habilita una edición visual con significado confiable.


## Borradores de edición raw

El inspector permite seleccionar un registro de la capa leída y editar sus cuatro bytes como valores hexadecimales. La vista compara el borrador con la lectura original, permite descartar todos los cambios y exportar la capa a un JSON local versionado.

El archivo exportado conserva tanto la lista de cuatro bytes por entrada como una representación hexadecimal concatenada. No es un archivo de firmware ni se puede aplicar directamente al dispositivo. La escritura HID sigue deshabilitada: antes hacen falta el mapa físico verificado, la semántica de `EncodeKey` y una estrategia de escritura con lectura de retorno y recuperación.


### Decodificación parcial de EncodeKey

Con el informe estático detallado disponible se incorporó una primera decodificación limitada a ramas reportadas explícitamente: estándar `0x00`, mouse `0x01`, Consumer `0x02`, macro `0x03` y Fn `0x08 00 00 00`. Los campos se muestran en hexadecimal o como parámetros, sin convertir los valores VK a nombres ni deducir teclas físicas.

La familia `0x09` queda sin decodificar: el análisis reporta que el tratamiento del parámetro cambia según el subtipo (incluye una ruta con `bswap32`), pero no se habilita una interpretación parcial hasta disponer de todas las ramas y validar su orden exacto. Los códigos no confirmados permanecen raw. Esta decodificación es una ayuda de inspección, no un encoder de escritura.


El borrador local dispone de historial de deshacer/rehacer limitado a 100 estados. El selector de capa queda bloqueado mientras existan cambios sin guardar, para impedir que una navegación accidental descarte bytes editados. Guardar actualiza el punto de control local; descartar vuelve al último punto de control. La carga del JSON valida la versión, la capa, el número de registros y que el volcado hexadecimal coincida exactamente con los cuatro bytes de cada entrada.


## Mapa físico K1–K82 integrado desde KB.ini

Se recuperó el archivo original `KB.ini` del perfil `258A:010C`, `Fw=24`, firma `03 00 00 00 00 BA`, y se incorporó la correspondencia de las 82 entradas `K1`–`K82`. El último campo de cada entrada `Kx` es el `matrix_index` usado por la matriz de keymap. El mapa se encuentra en `src/keymap.rs` como `PHYSICAL_KEY_MAP` y tiene una prueba que comprueba 82 claves, índices únicos y referencias conocidas.

La aplicación reutiliza el layout geométrico de K673 que ya existe en el motor de vista previa y ahora permite seleccionar una tecla física para saltar a su entrada de matriz. La tecla Mute (K82, índice 90) no forma parte del dibujo principal y se ofrece como control separado. La matriz lógica sigue mostrando todos los slots, incluidos los que no están asociados a teclas visibles.

**Separación de índices:** el último campo de `Kx` es el índice de matriz. El campo `off` de `K673.KEYS` en JavaScript es un offset RGB y su slot es `off / 3`. No son intercambiables. El mapa físico procede del archivo de perfil aportado y no depende de una inferencia sobre la distribución RGB.


## Límite entre KB.ini y los registros de GetMatrix

El mapa físico de `[KEY]` y los valores de `[FN1]` del archivo `KB.ini` describen la configuración que consume la interfaz oficial. No se deben copiar sus tuplas directamente a los registros de cuatro bytes devueltos por `GetMatrix`: no hay evidencia suficiente de que ambos formatos sean idénticos ni de que compartan el mismo orden de campos.

En particular, `[FN1]` contiene entradas de tres campos con valores `0x09` y parámetros de 32 bits, mientras que el borrador de matriz trabaja con registros de cuatro bytes. Que ambos contengan valores parecidos no demuestra equivalencia binaria. La familia `0x09` continúa sin interpretación y no puede editarse semánticamente.

La decodificación parcial actual tiene dos garantías:
- Solo clasifica ramas cuyo formato de cuatro bytes fue reportado en el análisis estático de `CDevG5KB::EncodeKey`.
- Para toda acción clasificada, `encode_known(decode_known(raw))` debe reconstruir exactamente el registro original. Los opcodes con campos incompatibles quedan como raw.

Se agregaron pruebas de propiedad sobre combinaciones de opcodes y campos, además de casos malformados para evitar que un registro incompleto se interprete como una acción válida. Esto valida la consistencia interna del decodificador, no sustituye la confirmación física del firmware.


## Validación de identidad antes del diagnóstico de keymap

La consulta de matrices ahora exige que la respuesta de identidad sea exactamente `03 00 00 00 00 BA` antes de solicitar cualquiera de las cuatro capas. El VID/PID `258A:010C` por sí solo no identifica de forma inequívoca al K673SP. Si la firma difiere o la respuesta tiene otra longitud, el diagnóstico se detiene y no muestra matrices de un dispositivo no confirmado.

La validación tiene pruebas para la firma esperada, una firma vecina distinta y una respuesta truncada. Esta barrera aplica al inspector de keymap; no habilita escrituras.
