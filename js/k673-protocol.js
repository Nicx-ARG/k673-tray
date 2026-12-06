/* Protocolo SinoWealth del K673SP por USB cableado. Lectura, escritura de efectos y editor por tecla (fases 2 y 3).
   Implementacion propia segun el comportamiento documentado en PROTOCOL.md. */
const K673 = (() => {
  const REPORT_ID = 0x06, FRAME_LEN = 520, DATA_LEN = 519, HEADER_LEN = 8;
  const IDENTITY = [0x03, 0x00, 0x00, 0x00, 0x00, 0xba];
  // Lista blanca de consultas de lectura.
  const QUERIES = Object.freeze({
    identity: Object.freeze({ cmd: 0x82, arg: 1, len: 6 }),
    config: Object.freeze({ cmd: 0x84, arg: 0, len: 128 }),
    palette: Object.freeze({ cmd: 0x8a, arg: 0, len: 512 }),
    custom: Object.freeze({ cmd: 0x86, arg: 0, len: 384 }),
  });
  const same = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);
  const toBytes = (x) => x instanceof Uint8Array ? x
    : ArrayBuffer.isView(x) ? new Uint8Array(x.buffer, x.byteOffset, x.byteLength) : new Uint8Array(x);

  // Trama estilo hidapi: 520 bytes, el primero es el Report ID.
  function buildQuery(q) {
    if (!Object.values(QUERIES).includes(q)) throw new Error("consulta fuera de la lista blanca");
    const f = new Uint8Array(FRAME_LEN);
    f.set([REPORT_ID, q.cmd, q.arg, 0, 1, 0, q.len & 255, q.len >> 8]);
    return f;
  }
  // WebHID recibe el Report ID aparte, asi que los datos son 519 bytes (HIPOTESIS a confirmar en hardware).
  const toWebHidData = (frame) => frame.slice(1);

  // Acepta la respuesta con o sin Report ID y dice cual de las dos formas llego.
  function decodeReply(q, raw) {
    const r = toBytes(raw), head = Array.from(buildQuery(q).slice(0, HEADER_LEN));
    const withId = new Uint8Array(r.length + 1); withId[0] = REPORT_ID; withId.set(r, 1);
    for (const [form, c] of [["con Report ID", r], ["sin Report ID", withId]]) {
      if (c.length >= HEADER_LEN + q.len && same(Array.from(c.slice(0, HEADER_LEN)), head)) {
        const data = c.slice(HEADER_LEN, HEADER_LEN + q.len);
        if (q.cmd === 0x84 && !(data[126] === 0x5a && data[127] === 0xa5))
          throw new Error("falta el marcador 5A A5 en la configuracion");
        return { data, form };
      }
    }
    throw new Error("respuesta incompleta o distinta de la consulta (" + r.length + " bytes)");
  }
  const isK673Identity = (data) => same(Array.from(data), IDENTITY);
  const describeConfig = (c) => ({
    custom: c[9] === 1, effectId: c[10], marker: c[126] === 0x5a && c[127] === 0xa5,
  });
  const toHex = (u8) => Array.from(u8, (b) => b.toString(16).padStart(2, "0")).join(" ").toUpperCase();
  const hexDump = (u8) => {
    const rows = [];
    for (let i = 0; i < u8.length; i += 16)
      rows.push(i.toString(16).padStart(4, "0") + "  " + toHex(u8.slice(i, i + 16)));
    return rows.join("\n");
  };

  // Efectos OEM del K673SP (id, nombre, admite color, admite velocidad, offset en la configuracion). Fuente: HIDra devices.rs.
  const EFFECTS = Object.freeze([
    [1, "Fixed on", 1, 0, 58], [2, "Respire", 1, 1, 60], [3, "Rainbow", 0, 1, 62], [4, "Flash away", 1, 1, 64],
    [5, "Raindrops", 1, 1, 66], [6, "Rainbow wheel", 1, 1, 68], [7, "Ripples shining", 1, 1, 70], [8, "Stars twinkle", 1, 1, 72],
    [9, "Shadow disappear", 1, 1, 74], [10, "Retro snake", 1, 1, 76], [11, "Neon stream", 1, 1, 78], [12, "Reaction", 1, 1, 80],
    [13, "Sine wave", 1, 1, 82], [14, "Retinue scanning", 1, 1, 84], [15, "Rotating windmill", 0, 1, 86],
    [16, "Colorful waterfall", 0, 1, 88], [17, "Blossoming", 0, 1, 90], [18, "Rotating storm", 1, 1, 92],
  ].map(([id, name, color, speed, offset]) => Object.freeze({ id, name, color: !!color, speed: !!speed, offset })));
  const MAX_LEVEL = 4;
  // Lista blanca de escrituras: configuracion (0x04), paleta (0x0A) y buffer RGB (0x06). Sin firmware, bootloader ni reset.
  const WRITES = Object.freeze({ config: Object.freeze({ cmd: 0x04, len: 128 }), palette: Object.freeze({ cmd: 0x0a, len: 512 }), custom: Object.freeze({ cmd: 0x06, len: 384 }) });
  // Stream volatil (comando 08, 378 bytes, RGB intercalado: R,G,B en el offset de cada tecla). No se lee de vuelta ni se guarda.
  const STREAM = Object.freeze({ cmd: 0x08, len: 378 });
  const LIVE_PATCH = Object.freeze([[9, 1], [10, 21], [59, 0x47]]);  // cambios de configuracion previos al stream (fuente: HIDra)
  const hasMarker = (c) => c.length === 128 && c[126] === 0x5a && c[127] === 0xa5;

  function buildWrite(w, data) {
    if (![...Object.values(WRITES), STREAM].includes(w)) throw new Error("escritura fuera de la lista blanca");
    if (data.length !== w.len) throw new Error("longitud de bloque invalida");
    if (w === WRITES.config && !hasMarker(data)) throw new Error("bloque de configuracion sin marcador 5A A5");
    const f = new Uint8Array(FRAME_LEN);
    f.set([REPORT_ID, w.cmd, 0, 0, 1, 0, w.len & 255, w.len >> 8]); f.set(data, 8);
    return f;
  }
  // Devuelve copias modificadas. Solo toca: bytes 9 y 10, brillo/velocidad/color del efecto elegido y su color en la paleta.
  function updateLighting(config, palette, o) {
    if (!hasMarker(config) || palette.length !== 512) throw new Error("instantanea invalida");
    if (!(o.brightness >= 0 && o.brightness <= MAX_LEVEL && o.speed >= 0 && o.speed <= MAX_LEVEL)) throw new Error("valor fuera de rango");
    const meta = EFFECTS.find((e) => e.id === o.effect);
    if (o.effect !== 0 && !meta) throw new Error("efecto desconocido");
    const c = Uint8Array.from(config), p = Uint8Array.from(palette);
    c[9] = 0; c[10] = o.effect;
    if (meta) {
      c[meta.offset] = o.brightness;
      if (meta.speed) c[meta.offset + 1] = (c[meta.offset + 1] & 15) | (o.speed << 4);
      if (meta.color && o.rgb) { c[meta.offset + 1] &= 0xf0; p.set(o.rgb, meta.id * 21); } // ranura 0 = color de usuario
    }
    return { config: c, palette: p };
  }
  function readLighting(c, p) {
    const effect = c[10], meta = EFFECTS.find((e) => e.id === effect) || null;
    if (!meta) return { effect, meta, custom: c[9] === 1 };
    const slot = c[meta.offset + 1] & 15, o = effect * 21 + slot * 3;
    return { effect, meta, custom: c[9] === 1, brightness: c[meta.offset], speed: c[meta.offset + 1] >> 4, slot,
      rgb: meta.color && slot <= 6 ? Array.from(p.slice(o, o + 3)) : null };
  }

  // Mapa fisico del K673SP: 81 teclas visibles. off = offset RGB (slot = off / 3). x, y, w, h en % del ancho y del alto
  // (relacion de aspecto 2.615). Fuente: HIDra devices.rs (datos OEM). El knob no esta documentado y no se incluye.
  const PLANE = 126, CUSTOM_LEN = 384, KEY_H = 12.389;
  const row = (y, list) => list.map(([label, off, x, w = 4.174, yy = y]) => [label, off, x, yy, w]);
  const KEYS = Object.freeze([
    ...row(0, [["Esc", 0, 0], ["F1", 36, 12.521], ["F2", 54, 18.698], ["F3", 72, 24.875], ["F4", 90, 31.052], ["F5", 108, 40.401], ["F6", 126, 46.578],
      ["F7", 144, 52.755], ["F8", 162, 59.098], ["F9", 180, 68.28], ["F10", 198, 74.624], ["F11", 216, 80.801], ["F12", 234, 86.978]]),
    ...row(19.027, [["`", 3, 0], ["1", 21, 6.177], ["2", 39, 12.521], ["3", 57, 18.698], ["4", 75, 24.875], ["5", 93, 31.052], ["6", 111, 37.229],
      ["7", 129, 43.573], ["8", 147, 49.75], ["9", 165, 55.927], ["0", 183, 62.104], ["-", 201, 68.447], ["=", 219, 74.624],
      ["Backspace", 237, 80.801, 10.351], ["Insert", 273, 95.826]]),
    ...row(35.398, [["Tab", 6, 0, 7.346], ["Q", 24, 9.349], ["W", 42, 15.526], ["E", 60, 21.703], ["R", 78, 27.88], ["T", 96, 34.224], ["Y", 114, 40.401],
      ["U", 132, 46.578], ["I", 150, 52.922], ["O", 168, 59.098], ["P", 186, 65.275], ["[", 204, 71.452], ["]", 222, 77.629],
      ["\\", 240, 83.806, 7.346], ["Delete", 276, 95.826]]),
    ...row(52.212, [["CapsLock", 9, 0.167, 8.848], ["A", 27, 11.018], ["S", 45, 17.195], ["D", 63, 23.372], ["F", 81, 29.549], ["G", 99, 35.726],
      ["H", 117, 42.07], ["J", 135, 48.247], ["K", 153, 54.424], ["L", 171, 60.601], [";", 189, 66.778], ["'", 207, 73.122],
      ["Enter", 243, 79.299, 11.853], ["PgUp", 279, 95.826]]),
    ...row(68.584, [["LShift", 12, 0.167, 11.853], ["Z", 30, 14.023], ["X", 48, 20.2], ["C", 66, 26.377], ["V", 84, 32.554], ["B", 102, 38.898],
      ["N", 120, 45.075], ["M", 138, 51.252], [",", 156, 57.429], [".", 174, 63.773], ["/", 192, 69.95], ["RShift", 246, 76.127, 9.015],
      ["Up", 264, 88.314, 4.174, 71.239], ["PgDn", 282, 95.826]]),
    ...row(84.956, [["LCtrl", 15, 0.167, 5.676], ["LWin", 33, 7.846, 5.676], ["LAlt", 51, 15.693, 5.676], ["Space", 105, 23.372, 36.728],
      ["RAlt", 159, 62.104], ["FN", 177, 68.28], ["RCtrl", 195, 74.624], ["Left", 249, 81.97, 4.174, 87.611], ["Down", 267, 88.314, 4.174, 87.611],
      ["Right", 285, 94.491, 4.174, 87.611]]),
  ].map(([label, off, x, y, w]) => Object.freeze({ label, off, slot: off / 3, x, y, w, h: KEY_H })));
  // Buffer RGB: tres planos consecutivos de 126 bytes (R, G, B) y 6 bytes finales que se conservan.
  const getKeyColor = (buf, slot) => [buf[slot], buf[PLANE + slot], buf[2 * PLANE + slot]];
  function buildCustomUpdate(config, custom, changes) {
    if (!hasMarker(config) || custom.length !== CUSTOM_LEN) throw new Error("instantanea invalida");
    const valid = new Set(KEYS.map((k) => k.slot)), n = Uint8Array.from(custom);
    for (const [slot, rgb] of changes) {
      if (!valid.has(slot)) throw new Error("tecla desconocida");
      if (rgb.length !== 3 || rgb.some((v) => !(v >= 0 && v <= 255))) throw new Error("color invalido");
      n[slot] = rgb[0]; n[PLANE + slot] = rgb[1]; n[2 * PLANE + slot] = rgb[2];
    }
    const c = Uint8Array.from(config); c[9] = 1; c[10] = 21;  // modo Custom
    return { config: c, custom: n };
  }

  // Perfiles de colores (JSON portable por nombre de tecla) y copias completas del teclado.
  const rgbHex = (c) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
  const makeProfile = (name, colorOf) => ({ format: "k673-profile", version: 1, name, created: new Date().toISOString(),
    keys: Object.fromEntries(KEYS.map((k) => [k.label, rgbHex(colorOf(k.slot))])) });
  const parseJson = (text) => { try { return JSON.parse(text); } catch (e) { throw new Error("el archivo no es JSON valido"); } };
  function parseProfile(text) {
    const o = parseJson(text);
    if (!o || o.format !== "k673-profile" || o.version !== 1 || typeof o.keys !== "object" || !o.keys) throw new Error("no es un perfil K673 version 1");
    const colors = new Map(); let ignored = 0;
    for (const [label, v] of Object.entries(o.keys)) {
      const k = KEYS.find((x) => x.label === label);
      if (!k || typeof v !== "string" || !/^#[0-9a-fA-F]{6}$/.test(v)) { ignored++; continue; }
      colors.set(k.slot, [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16)));
    }
    if (!colors.size) throw new Error("el perfil no tiene teclas validas");
    return { name: String(o.name || "sin nombre").slice(0, 60), colors, ignored };
  }
  function parseBackup(text) {
    const o = parseJson(text), src = o && (o.config ? o : o.original);
    if (!src || (o.vidpid && o.vidpid !== "258A:010C")) throw new Error("no es una copia del K673SP");
    const out = {};
    for (const [n, len] of [["config", 128], ["palette", 512], ["custom", 384]]) {
      const t = typeof src[n] === "string" ? src[n].trim().split(/\s+/) : [];
      if (t.length !== len || t.some((x) => !/^[0-9a-fA-F]{2}$/.test(x))) throw new Error("copia invalida en " + n);
      out[n] = Uint8Array.from(t, (x) => parseInt(x, 16));
    }
    if (!hasMarker(out.config)) throw new Error("copia invalida: falta el marcador 5A A5");
    return out;
  }
  function liveEntryConfig(config) {
    if (!hasMarker(config)) throw new Error("instantanea invalida");
    const c = Uint8Array.from(config); for (const [i, v] of LIVE_PATCH) c[i] = v; return c;
  }
  // Por cada efecto: brillo, velocidad, ranura de color y los 7 colores de su paleta (para diagnosticar efectos que no andan).
  const effectSummary = (config, palette) => EFFECTS.map((e) => ({ id: e.id, name: e.name, brightness: config[e.offset], speed: config[e.offset + 1] >> 4,
    slot: config[e.offset + 1] & 15, palette: Array.from({ length: 7 }, (_, i) => rgbHex(Array.from(palette.slice(e.id * 21 + i * 3, e.id * 21 + i * 3 + 3)))) }));
  // Escribe palette, custom y luego config (solo lo que cambia), lee de nuevo y compara. Si falla, restaura y verifica.
  async function applyVerified(io, original, next) {
    const steps = ["palette", "custom", "config"].filter((n) => original[n] && next[n] && !same(Array.from(original[n]), Array.from(next[n])));
    const done = [];
    const put = async (n, d) => { await io.write(n, d); const back = await io.read(n); if (!same(Array.from(back), Array.from(d))) throw new Error("el teclado no confirmo " + n); };
    try { for (const n of steps) { done.push(n); await put(n, next[n]); } return { status: "verificada" }; }
    catch (error) {
      try { for (const n of done.reverse()) await put(n, original[n]); return { status: "restaurada", error }; }
      catch (restoreError) { return { status: "sin-restaurar", error, restoreError }; }
    }
  }
  return { STREAM, hasMarker, liveEntryConfig, effectSummary, makeProfile, parseProfile, parseBackup, KEYS, getKeyColor, buildCustomUpdate, EFFECTS, WRITES, buildWrite, updateLighting, readLighting, applyVerified, REPORT_ID, FRAME_LEN, DATA_LEN, IDENTITY, QUERIES, buildQuery, toWebHidData,
    decodeReply, isK673Identity, describeConfig, toHex, hexDump };
})();
