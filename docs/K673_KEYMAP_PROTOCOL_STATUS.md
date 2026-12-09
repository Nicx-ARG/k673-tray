# K673SP: estado del protocolo de remapeo

## Estado

El acceso USB actual de K673 Studio identifica el dispositivo por VID/PID `258A:010C` y la respuesta de identidad de seis bytes `03 00 00 00 00 BA`. Esa coincidencia se conserva como puerta de entrada: el VID/PID por sí solo no identifica el firmware, porque lo comparten teclados SinoWealth de otros fabricantes.

El K673 Studio todavía no escribe mapas de teclas ni macros. La implementación comunitaria específica de K673 que se ha podido contrastar públicamente identifica otra firma (`03 00 00 00 00 73`) y documenta únicamente el envío de cuadros RGB `0x08`. No debe mezclarse esa revisión con la firma `.BA` que utiliza esta instalación.

## Sonda de lectura añadida

Se incorpora una comprobación manual y de solo lectura para consultar las dos capas de keymap:

- Report ID: `0x06`, 520 bytes.
- Solicitud base: `06 83 00 00 01 00 00 02`.
- Solicitud Fn: `06 83 01 00 01 00 00 02`.
- Tamaño esperado por capa: 512 bytes, 128 entradas de cuatro bytes.
- El decodificador tolera que el firmware responda con `0x83` o eco `0x03`, pero valida el resto de la cabecera y exige el marcador final `5A A5` del bloque.

Esta trama está documentada para la familia AULA/SinoWealth `CDevG5KB`, no está demostrada todavía en el K673SP con firma `.BA`. Por eso la función queda limitada a lectura, solo se ejecuta al pulsar **Comprobar compatibilidad** y no hay comandos de escritura `0x03` ni de macros `0x05` en esta implementación.

Una respuesta de 512 bytes por sí sola no basta. La sonda también comprueba que el mapa base contenga un número mínimo de códigos HID normales. El resultado se comunica en el estado de la aplicación y no cambia la configuración del teclado.

## Evidencia pública

- [Controlador comunitario RGB para K673](https://github.com/Steammaker212/signalrgb-redragon-k673rgb-pro): firma `.73`, USB `258A:010C`, comandos RGB en vivo.
- [AULA F75 Studio, protocolo](https://github.com/trenbolone1122/aula-f75-linux/blob/main/src/protocol.rs): formato cableado `CDevG5KB`, keymap de 512 bytes y lectura mediante `0x83`.
- [AULA F75 Studio, acceso al dispositivo](https://github.com/trenbolone1122/aula-f75-linux/blob/main/src/device.rs): implementación de lectura/escritura keymap en el modelo F75. No es prueba de compatibilidad K673.
- [Kreo Hive Control](https://github.com/SyedEhsan06/hive-control): ejemplo adicional de otro firmware que comparte `258A:010C` y el informe HID de 520 bytes, pero utiliza otro protocolo.

## Lo que sigue bloqueado

- Escritura de keymap base o Fn.
- Remapeo persistente.
- Subida, edición o asignación de macros.
- Restauración de mapas de fábrica.

Estas funciones requieren confirmar el contrato del firmware `.BA` y su geometría real de matriz. La sonda no habilita esas operaciones automáticamente.
