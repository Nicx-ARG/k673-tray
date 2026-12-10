/* Presets en vivo y analisis de audio para el K673SP. Solo calculo: no accede al teclado. */
const LIVE = (() => {
  const ASPECT = 2.615, H = 100 / ASPECT;
  const PTS = K673.KEYS.map((k, i) => ({
    i, off: k.off, slot: k.slot,
    x: k.x + k.w / 2,
    y: (k.y + k.h / 2) / ASPECT,
    col: (k.x + k.w / 2) / 100,
    row: (k.y + k.h / 2) / 100
  }));
  const clamp = (v, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
  const sin01 = x => 0.5 + 0.5 * Math.sin(x);
  const hsv = (h, s, v) => {
    h = ((h % 1) + 1) % 1;
    const i = Math.floor(h * 6), f = h * 6 - i;
    const p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s);
    const c = [[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]][i % 6];
    return [c[0] * 255, c[1] * 255, c[2] * 255];
  };
  const SILENT = Object.freeze({ level: 0, bass: 0, bassS: 0, mid: 0, treble: 0, beat: false, bars: new Float32Array(18) });
  const fire = (p, boost, t, speed) => {
    const fl = sin01(p.x * 0.7 + t * speed + Math.sin(t * 3 + p.x * 0.2) * 2);
    const heat = clamp(p.row * 1.15 - 0.2 + (fl - 0.5) * 0.5 + boost);
    return hsv(0.01 + 0.1 * heat, 1, Math.pow(heat, 0.8));
  };
  const sparks = () => ({ a: new Float32Array(PTS.length) });
  const decay = (s, dt, k) => { for (let i = 0; i < s.a.length; i++) s.a[i] = Math.max(0, s.a[i] - dt * k); };
  // Ganancia de respuesta del audio: controla expansión, pulsos y bandas, no un tope de brillo.
  const RADIAL_INTENSITY = 0.5;

  // Recorrido continuo del teclado: baja en zigzag hasta LCtrl y vuelve
  // por LShift, PgDn/PgUp y las filas superiores. Space ocupa tres pasos
  // virtuales para que el barrido no lo atraviese de forma imperceptible.
  const SNAKE_PATH = (() => {
    const rows = [];
    for (const p of PTS.slice().sort((a,b) => a.y - b.y)) {
      let row = rows[rows.length - 1];
      if (!row || Math.abs(row[0].y - p.y) > 2.5) rows.push(row = []);
      row.push(p);
    }
    rows.forEach((row, i) => row.sort((a,b) => (i % 2 ? b.x - a.x : a.x - b.x)));
    const down = rows.flat();
    const space = down.find(p => p.off === 105);
    const bottomLeft = down.find(p => p.off === 15);
    const shiftRow = rows.find(row => row.some(p => p.off === 12));
    const pgUp = down.find(p => p.off === 279);
    const pgDn = down.find(p => p.off === 282);
    const upperRows = rows.slice(0, 4).reverse().flatMap((row, i) => {
      const ordered = row.slice().sort((a,b) => (i % 2 ? a.x - b.x : b.x - a.x));
      return i === 0 ? ordered.filter(p => p.off !== 279) : ordered;
    });
    const topReturn = rows[0].slice().sort((a,b) => b.x - a.x);
    const repeatedSpace = space ? [space, space] : [];
    const returnPath = [
      ...(bottomLeft && shiftRow ? [bottomLeft, ...shiftRow] : []),
      ...(pgDn && pgUp ? [pgUp] : []),
      ...upperRows,
      ...topReturn
    ];
    return [...down.flatMap(p => p === space ? [p, ...repeatedSpace] : [p]), ...returnPath];
  })();
  // Algunas teclas aparecen en más de un tramo del recorrido. Guardamos
  // todas sus posiciones para que el segundo tramo también pueda iluminarlas.
  const SNAKE_INDEX = new Map();
  SNAKE_PATH.forEach((p, i) => {
    if (!SNAKE_INDEX.has(p.i)) SNAKE_INDEX.set(p.i, []);
    SNAKE_INDEX.get(p.i).push(i);
  });

  // Cada preset devuelve [r,g,b] de 0 a 255. prep(...) se ejecuta una vez por cuadro.
  const PRESETS = [
    // RGB de movimiento continuo, con paletas controladas.
    { id: "fuego", name: "Fuego", audio: false, px: (s, p, t) => fire(p, 0, t, 6) },
    { id: "oceano", name: "Océano", audio: false,
      px: (s, p, t) => hsv(0.5 + 0.12 * sin01(p.x * 0.05 - t * 0.3), 0.9, 0.25 + 0.75 * sin01(p.x * 0.12 + t * 1.2 + p.row * 3)) },
    { id: "chispas", name: "Chispas", audio: false, init: sparks,
      prep: (s, t, dt) => { decay(s, dt, 1.6); if (Math.random() < dt * 14) s.a[(Math.random() * s.a.length) | 0] = 1; },
      px: (s, p, t) => hsv(0.6 + 0.3 * sin01(t * 0.2 + p.x * 0.02), 0.6 * (1 - s.a[p.i]), 0.04 + 0.96 * s.a[p.i]) },
    { id: "lava", name: "Lava", audio: false,
      px: (s, p, t) => { const v = sin01(p.x * 0.08 + t * 0.4) * sin01(p.y * 0.35 - t * 0.6) + sin01(p.x * 0.05 - p.y * 0.2 + t * 0.3) * 0.5; return hsv(0.98 + 0.1 * clamp(v / 1.5), 1, 0.1 + 0.9 * clamp(v / 1.3)); } },
    { id: "retro-snake", name: "Retro Snake", audio: false,
      init: () => ({ head: 0 }),
      prep: (s, t, dt) => { s.head = (s.head + Math.min(Math.max(dt, 0), 0.1) * 9.0) % SNAKE_PATH.length; },
      px: (s, p) => {
        const indices = SNAKE_INDEX.get(p.i) || [];
        const tail = 7.5;
        let bestAge = Infinity, value = 0;
        for (const index of indices) {
          const age = (s.head - index + SNAKE_PATH.length) % SNAKE_PATH.length;
          const candidate = Math.pow(clamp(1 - age / tail), 1.35);
          if (candidate > value) { value = candidate; bestAge = age; }
        }
        if (value <= 0 || !Number.isFinite(bestAge)) return [0, 0, 0];
        const hue = (0.02 + (s.head - bestAge * 0.72) / SNAKE_PATH.length * 0.72 + 1) % 1;
        return hsv(hue, 0.82, value);
      } },
    { id: "bruma", name: "Bruma", audio: false,
      px: (s, p, t) => {
        const wave = 0.5 + 0.5 * Math.sin(p.x * 0.045 - t * 0.32 + Math.sin(p.y * 0.18 + t * 0.12) * 1.1);
        return hsv(0.57, 0.16, 0.08 + 0.48 * Math.pow(wave, 2.2));
      } },
    { id: "orbita", name: "Órbita", audio: false,
      px: (s, p, t) => {
        const angle = t * 0.72, x = 50 + Math.cos(angle) * 39, y = H / 2 + Math.sin(angle) * H * 0.31;
        const d = Math.hypot((p.x - x) * 0.72, (p.y - y) * 2.4);
        return hsv(0.56, 0.24, 0.025 + Math.exp(-d * d / 34) * 0.78 + Math.exp(-d * d / 210) * 0.22);
      } },
    { id: "marquesina", name: "Marquesina", audio: false,
      px: (s, p, t) => {
        const phase = ((p.i - t * 10) % PTS.length + PTS.length) % PTS.length;
        const d = Math.min(phase, PTS.length - phase);
        return hsv(0.105, 0.24, 0.025 + Math.exp(-d * d / 5.5) * 0.72);
      } },
    { id: "nebulosa", name: "Nebulosa", audio: false,
      px: (s, p, t) => {
        const cloud = 0.5 + 0.5 * Math.sin(p.x * 0.052 + Math.sin(p.y * 0.34 + t * 0.23) * 2.0 - t * 0.18);
        const core = Math.exp(-Math.pow((p.x - (52 + Math.sin(t * 0.16) * 18)) / 28, 2));
        return hsv(0.69 + 0.025 * Math.sin(p.y * 0.2 + t * 0.1), 0.58, 0.025 + cloud * 0.22 + core * 0.22);
      } },
    { id: "eclipse", name: "Eclipse", audio: false,
      px: (s, p, t) => {
        const x = 50 + Math.cos(t * 0.24) * 30, y = H * 0.5 + Math.sin(t * 0.31) * H * 0.22;
        const d = Math.hypot((p.x - x) * 0.8, (p.y - y) * 2.4);
        const rim = Math.exp(-Math.pow((d - 9) / 2.4, 2));
        const shadow = Math.exp(-d * d / 42);
        return hsv(0.08, 0.58, 0.018 + rim * 0.68 + (1 - shadow) * 0.07);
      } },

    // Efectos reactivos: se disparan con pulsaciones recibidas desde el propio K673.
    { id: "onda-tecla", name: "Onda de tecla", audio: false, init: () => ({ waves: [] }),
      prep: (s, t, dt, a, keys) => {
        for (const index of keys) { const p = PTS[index]; if (p) s.waves.push({ x: p.x, y: p.y, age: 0 }); }
        for (const wave of s.waves) wave.age += Math.min(Math.max(dt, 0), 0.1);
        s.waves = s.waves.filter(w => w.age < 1.35);
      },
      px: (s, p) => {
        let energy = 0;
        for (const w of s.waves) {
          const d = Math.hypot(p.x - w.x, (p.y - w.y) * 2.615);
          const ring = Math.exp(-Math.pow((d - w.age * 38) / 3.1, 2)) * Math.exp(-w.age * 2.1);
          energy = Math.max(energy, ring);
        }
        return hsv(0.54, 0.8, energy * 0.92);
      } },
    { id: "destello-tecla", name: "Destello de tecla", audio: false, init: () => ({ light: new Float32Array(PTS.length) }),
      prep: (s, t, dt, a, keys) => {
        for (let i = 0; i < s.light.length; i++) s.light[i] *= Math.exp(-Math.min(Math.max(dt, 0), 0.1) * 4.8);
        for (const index of keys) if (index >= 0 && index < s.light.length) s.light[index] = 1;
      },
      px: (s, p) => hsv(0.52, 0.78, s.light[p.i] * 0.95) },
    { id: "rastro-teclas", name: "Rastro de teclas", audio: false, init: () => ({ trail: [] }),
      prep: (s, t, dt, a, keys) => {
        for (const item of s.trail) item.age += Math.min(Math.max(dt, 0), 0.1);
        for (const index of keys) if (PTS[index]) s.trail.unshift({ index, age: 0 });
        s.trail = s.trail.filter(item => item.age < 1.6).slice(0, 18);
      },
      px: (s, p) => {
        let energy = 0;
        for (let i = 0; i < s.trail.length; i++) {
          if (s.trail[i].index === p.i) energy = Math.max(energy, Math.exp(-s.trail[i].age * 2.5) * Math.pow(0.88, i));
        }
        return hsv(0.59, 0.72, energy * 0.9);
      } },

    // Seis visualizadores de audio: tres originales y tres reemplazos.
    { id: "vu", name: "Medidor de nivel (audio)", audio: true,
      px: (s, p, t, a) => p.col <= a.level ? hsv(0.33 - 0.33 * p.col, 1, 1) : hsv(0.5, 1, 0.025) },
    { id: "impacto", name: "Impacto (audio)", audio: true, init: () => ({ pulse: 0, bass: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        if (a.beat) s.pulse = 1; else s.pulse *= Math.exp(-step * 3.4);
        s.bass += (a.bassS - s.bass) * (1 - Math.exp(-step * 5));
      },
      px: (s, p) => {
        const d = Math.hypot((p.x - 50) / 56.8, (p.y - H / 2) / 56.8);
        const wave = Math.exp(-Math.pow((d - (0.08 + (1 - s.pulse) * 0.78)) / 0.075, 2));
        return hsv(0.02 + 0.08 * p.row, 0.92, clamp(s.pulse * wave + s.bass * 0.12 * (1 - d)));
      } },
    { id: "radial", name: "Pulso radial (audio)", audio: true,
      init: () => ({ level: 0, radius: 0, pulse: 0, previous: 0, bands: new Float32Array(18) }),
      prep: (s, t, dt, a) => {
        const target = clamp(a.level * RADIAL_INTENSITY), attack = 1 - Math.exp(-dt * 15), release = 1 - Math.exp(-dt * 4.2);
        s.level += (target - s.level) * (target > s.level ? attack : release);
        const rise = Math.max(0, s.level - s.previous);
        s.pulse = Math.max(s.pulse * Math.exp(-dt * 3.6), clamp(rise * 2.4), a.beat ? 0.28 * RADIAL_INTENSITY : 0);
        s.previous = s.level;
        s.radius = 0.035 + s.level * 0.78 + s.pulse * 0.13;
        for (let i = 0; i < 18; i++) {
          const targetBand = clamp(a.bars[i] * RADIAL_INTENSITY);
          s.bands[i] += (targetBand - s.bands[i]) * (1 - Math.exp(-dt * (targetBand > s.bands[i] ? 13 : 4)));
        }
      },
      px: (s, p) => {
        if (s.level < 0.006 && s.pulse < 0.006) return [0, 0, 0];
        const dx = (p.x - 50) / 56.8, dy = (p.y - H / 2) / 56.8, d = Math.hypot(dx, dy);
        const angle = (Math.atan2(dy, dx) + Math.PI) / (2 * Math.PI);
        const band = s.bands[Math.min(17, Math.floor(angle * 18))];
        const radius = s.radius + band * 0.10;
        const edge = Math.exp(-Math.pow((d - radius) / 0.055, 2));
        const inside = d < radius ? 0.18 + 0.58 * (1 - d / Math.max(radius, 0.04)) : 0;
        const glow = Math.max(inside, edge * (0.48 + 0.42 * s.level));
        return hsv(0.57 - 0.055 * band, 0.88, clamp(glow * (0.35 + 0.65 * s.level) + s.pulse * edge * 0.35));
      } },
    { id: "equalizador", name: "Ecualizador (audio)", audio: true,
      px: (s, p, t, a) => {
        const band = Math.min(17, Math.floor(p.col * 18));
        const level = a.bars[band];
        const height = 0.10 + level * 0.90;
        const lit = p.row >= 1 - height;
        const segment = 0.16 + 0.84 * level;
        return lit ? hsv(0.57 - band * 0.003, 0.78, segment) : hsv(0.58, 0.3, 0.012);
      } },
    { id: "matriz", name: "Matriz de frecuencias (audio)", audio: true,
      init: () => ({ levels: new Float32Array(6), phase: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        for (let zone = 0; zone < 6; zone++) {
          let peak = 0;
          for (let j = zone * 3; j < zone * 3 + 3; j++) peak = Math.max(peak, a.bars[j]);
          s.levels[zone] += (peak - s.levels[zone]) * (1 - Math.exp(-step * (peak > s.levels[zone] ? 13 : 3)));
        }
        s.phase = (s.phase + step * (0.25 + a.level * 1.2)) % 1;
      },
      px: (s, p) => {
        const zone = Math.min(5, Math.floor(p.col * 6)), level = s.levels[zone];
        const cell = (Math.floor(p.row * 5) + zone) % 5;
        const pulse = 0.5 + 0.5 * Math.sin(s.phase * 6.283 + cell * 1.4 + zone * 0.7);
        const value = level * (0.25 + 0.75 * pulse) * (p.row > 0.82 ? 0.55 : 1);
        return hsv(0.47 + zone * 0.018, 0.82, value);
      } },
    { id: "resonancia", name: "Resonancia (audio)", audio: true,
      init: () => ({ level: 0, bass: 0, phase: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        s.level += (a.level - s.level) * (1 - Math.exp(-step * (a.level > s.level ? 10 : 2.8)));
        s.bass += (a.bassS - s.bass) * (1 - Math.exp(-step * (a.bassS > s.bass ? 14 : 4)));
        s.phase += step * (0.8 + s.level * 2.8 + (a.beat ? 1.8 : 0));
      },
      px: (s, p) => {
        if (s.level < 0.005) return [0, 0, 0];
        const wave = 0.5 + 0.5 * Math.sin(p.x * 0.11 - s.phase + Math.sin(p.y * 0.4 + s.phase * 0.45) * 1.3);
        const ridge = Math.pow(wave, 3.2) * (0.35 + s.level * 0.65);
        const warmth = 0.12 + s.bass * 0.28;
        return hsv(0.72 - warmth * 0.08 + p.row * 0.025, 0.72, clamp(ridge * (0.25 + s.level * 0.85)));
      } },
  ];
  // Ruta optimizada usada por Rust: reutiliza el buffer y evita crear el arreglo
  // de colores de la vista previa, que el motor nativo no necesita.
  function renderFrameInto(preset, st, t, dt, a, master, opt, output, keyEvents = []) {
    if (!(output instanceof Uint8Array) || output.length !== 378)
      throw new Error("el buffer de salida debe ser Uint8Array de 378 bytes");
    if (preset.prep) preset.prep(st, t, dt, a, keyEvents);
    const tint = opt && opt.tint, f = ((opt && opt.floor) || 0) * 255;
    output.fill(0);
    for (const p of PTS) {
      const c = preset.px(st, p, t, a);
      let r = c[0], g = c[1], b = c[2];
      if (tint) {
        const v = Math.max(r, g, b) / 255;
        r = tint[0] * v; g = tint[1] * v; b = tint[2] * v;
      }
      output[p.off] = Math.round(clamp(r * master - f, 0, 255));
      output[p.off + 1] = Math.round(clamp(g * master - f, 0, 255));
      output[p.off + 2] = Math.round(clamp(b * master - f, 0, 255));
    }
    return output;
  }

  // API de vista previa conservada para consumidores que sí necesitan colores.
  function renderFrame(preset, st, t, dt, a, master, opt, keyEvents = []) {
    const data = renderFrameInto(preset, st, t, dt, a, master, opt, new Uint8Array(378), keyEvents);
    const colors = PTS.map(p => [data[p.off], data[p.off + 1], data[p.off + 2]]);
    return { data, colors };
  }

  // Analisis del espectro: graves, medios, agudos, 18 barras, nivel y beat.
  function makeAnalyzer(sampleRate, fftSize, nBars = 18) {
    const hz = sampleRate / fftSize;
    const edges = Array.from({ length: nBars + 1 }, (_, i) => 35 * Math.pow(14000 / 35, i / nBars));
    // Calcula RMS y pico. En graves, el pico evita diluir una nota estrecha
    // entre todos los bins de una banda relativamente ancha.
    const bassBand = new Float32Array(2);
    const midBand = new Float32Array(2);
    const trebleBand = new Float32Array(2);
    const bandScratch = new Float32Array(2);
    const bars = new Float32Array(nBars);
    const result = { level: 0, bass: 0, bassS: 0, mid: 0, treble: 0, beat: false, bars };
    const band = (b, lo, hi, out) => {
      const i0 = Math.max(1, Math.floor(lo / hz));
      const i1 = Math.min(b.length, Math.max(i0 + 1, Math.ceil(hi / hz)));
      let power = 0, peak = 0, count = 0;
      for (let i = i0; i < i1; i++) {
        const v = b[i] / 255;
        power += v * v;
        peak = Math.max(peak, v);
        count++;
      }
      out[0] = count ? Math.sqrt(power / count) : 0;
      out[1] = peak;
    };
    const st = {
      ref: 0.16, bassRef: 0.07, bassS: 0, bassAvg: 0.08,
      previousBass: 0, since: 1
    };
    return { update(bytes, dt, sens = 1, bassSens = 1.4, trebleSens = 1) {
      const step = Math.min(Math.max(dt, 0), 0.1);
      band(bytes, 30, 180, bassBand);
      band(bytes, 180, 2200, midBand);
      band(bytes, 2200, 10000, trebleBand);
      // Mezcla RMS con pico para no perder golpes de bombo y notas graves sostenidas.
      const bassRaw = Math.max(bassBand[0], bassBand[1] * 0.72);
      const midRaw = midBand[0];
      const trebleRaw = trebleBand[0];
      const levelRaw = (bassBand[0] + midRaw + trebleRaw) / 3;
      st.ref = Math.max(levelRaw, st.ref * Math.exp(-step * 0.35), 0.045);
      st.bassRef = Math.max(bassRaw, st.bassRef * Math.exp(-step * 0.95), 0.035);
      const n = v => clamp((v / st.ref) * sens);
      const bass = clamp((bassRaw / st.bassRef) * sens * bassSens * 0.72);
      const mid = n(midRaw), level = n(levelRaw);
      for (let i = 0; i < nBars; i++) {
        const centerHz = Math.sqrt(edges[i] * edges[i + 1]);
        const bandGain = centerHz <= 180 ? bassSens : centerHz >= 2200 ? trebleSens : 1;
        band(bytes, edges[i], edges[i + 1], bandScratch);
        bars[i] = clamp(n(bandScratch[0]) * bandGain);
      }

      // Ataque sensible y baseline lento: los golpes no dependen de que los medios
      // dominen el volumen general de la canción.
      const release = 1 - Math.exp(-step * 2.6);
      st.bassS = Math.max(bass, st.bassS * (1 - release));
      const rise = Math.max(0, bass - st.previousBass);
      const beat = bass > st.bassAvg * 1.12 + 0.025 && bass > 0.10 &&
        rise > 0.018 && st.since > 0.14;
      if (beat) st.since = 0;
      else st.since += step;
      const baselineRate = bass > st.bassAvg ? 0.38 : 1.5;
      st.bassAvg += (bass - st.bassAvg) * Math.min(1, step * baselineRate);
      st.previousBass = bass;
      result.level = level;
      result.bass = bass;
      result.bassS = st.bassS;
      result.mid = mid;
      result.treble = clamp(n(trebleRaw) * trebleSens);
      result.beat = beat;
      return result;
    } };
  }
  return { PRESETS, PTS, SILENT, renderFrame, renderFrameInto, makeAnalyzer, hsv };
})();

