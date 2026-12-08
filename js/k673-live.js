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
    // RGB sobrios: animaciones de movimiento lento y paletas contenidas.
    { id: "aurora", name: "Aurora", audio: false,
      px: (s, p, t) => hsv(0.45 + 0.3 * sin01(p.x * 0.03 + t * 0.1) + 0.08 * Math.sin(p.y * 0.2 + t * 0.7), 0.85, 0.3 + 0.7 * sin01(p.x * 0.09 - t * 0.8 + Math.sin(p.y * 0.3 + t * 0.5) * 1.5)) },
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

    // Nuevos RGB: un solo foco o una gama casi monocromática, sin arcoíris aleatorios.
    { id: "bruma", name: "Bruma", audio: false,
      px: (s, p, t) => {
        const wave = 0.5 + 0.5 * Math.sin(p.x * 0.045 - t * 0.32 + Math.sin(p.y * 0.18 + t * 0.12) * 1.1);
        const value = 0.08 + 0.48 * Math.pow(wave, 2.2);
        return hsv(0.57, 0.16, value);
      } },
    { id: "orbita", name: "Órbita", audio: false,
      px: (s, p, t) => {
        const angle = t * 0.72;
        const x = 50 + Math.cos(angle) * 39;
        const y = H / 2 + Math.sin(angle) * H * 0.31;
        const d = Math.hypot((p.x - x) * 0.72, (p.y - y) * 2.4);
        const glow = Math.exp(-d * d / 34);
        const halo = Math.exp(-d * d / 210) * 0.22;
        return hsv(0.56, 0.24, 0.025 + glow * 0.78 + halo);
      } },
    { id: "marquesina", name: "Marquesina", audio: false,
      px: (s, p, t) => {
        const phase = ((p.i - t * 10) % PTS.length + PTS.length) % PTS.length;
        const d = Math.min(phase, PTS.length - phase);
        const light = Math.exp(-d * d / 5.5);
        return hsv(0.105, 0.24, 0.025 + light * 0.72);
      } },
    { id: "ceniza", name: "Ceniza", audio: false,
      px: (s, p, t) => {
        const grain = 0.5 + 0.5 * Math.sin(p.i * 12.9898 + Math.sin(t * 0.22 + p.x * 0.03) * 1.7);
        const drift = 0.5 + 0.5 * Math.sin(p.col * 5.4 - t * 0.16 + p.row * 1.3);
        return hsv(0.58, 0.07, 0.055 + 0.23 * drift * (0.65 + grain * 0.35));
      } },

    // Visualizadores existentes, conservados por su comportamiento diferenciado.
    { id: "vu", name: "Medidor de nivel (audio)", audio: true,
      px: (s, p, t, a) => p.col <= a.level ? hsv(0.33 - 0.33 * p.col, 1, 1) : hsv(0.5, 1, 0.025) },
    { id: "impacto", name: "Impacto (audio)", audio: true,
      init: () => ({ pulse: 0, bass: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        if (a.beat) s.pulse = 1;
        else s.pulse *= Math.exp(-step * 3.4);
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
        const target = clamp(a.level * RADIAL_INTENSITY);
        const attack = 1 - Math.exp(-dt * 15);
        const release = 1 - Math.exp(-dt * 4.2);
        s.level += (target - s.level) * (target > s.level ? attack : release);
        const rise = Math.max(0, s.level - s.previous);
        s.pulse = Math.max(s.pulse * Math.exp(-dt * 3.6), clamp(rise * 2.4), a.beat ? 0.28 * RADIAL_INTENSITY : 0);
        s.previous = s.level;
        s.radius = 0.035 + s.level * 0.78 + s.pulse * 0.13;
        for (let i = 0; i < 18; i++) {
          const targetBand = clamp(a.bars[i] * RADIAL_INTENSITY);
          const k = 1 - Math.exp(-dt * (targetBand > s.bands[i] ? 13 : 4));
          s.bands[i] += (targetBand - s.bands[i]) * k;
        }
      },
      px: (s, p) => {
        if (s.level < 0.006 && s.pulse < 0.006) return [0, 0, 0];
        const dx = (p.x - 50) / 56.8, dy = (p.y - H / 2) / 56.8;
        const d = Math.hypot(dx, dy);
        const angle = (Math.atan2(dy, dx) + Math.PI) / (2 * Math.PI);
        const band = s.bands[Math.min(17, Math.floor(angle * 18))];
        const radius = s.radius + band * 0.10;
        const edge = Math.exp(-Math.pow((d - radius) / 0.055, 2));
        const inside = d < radius ? 0.18 + 0.58 * (1 - d / Math.max(radius, 0.04)) : 0;
        const glow = Math.max(inside, edge * (0.48 + 0.42 * s.level));
        const value = clamp(glow * (0.35 + 0.65 * s.level) + s.pulse * edge * 0.35);
        return hsv(0.57 - 0.055 * band, 0.88, value);
      } },

    // Nuevos visualizadores: cada uno aísla una zona distinta del espectro.
    { id: "bassline", name: "Pulso de graves (audio)", audio: true,
      init: () => ({ energy: 0, phase: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        s.energy += (a.bassS - s.energy) * (1 - Math.exp(-step * (a.bassS > s.energy ? 12 : 3.2)));
        s.phase = (s.phase + step * (0.35 + s.energy * 1.8)) % 1;
      },
      px: (s, p) => {
        if (s.energy < 0.008) return [0, 0, 0];
        const wave = Math.exp(-Math.pow((p.col - s.phase) / 0.13, 2));
        const body = Math.max(0, 1 - Math.abs(p.col - s.phase) * 1.4) * 0.22;
        return hsv(0.54, 0.72, clamp((wave * 0.72 + body) * s.energy));
      } },
    { id: "voces", name: "Voces (audio)", audio: true,
      init: () => ({ mid: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        s.mid += (a.mid - s.mid) * (1 - Math.exp(-step * (a.mid > s.mid ? 10 : 2.8)));
      },
      px: (s, p) => {
        if (s.mid < 0.008) return [0, 0, 0];
        const dx = (p.x - 50) / 33, dy = (p.y - H / 2) / (H * 0.48);
        const focus = Math.exp(-(dx * dx * 1.2 + dy * dy * 1.5));
        const detail = 0.72 + 0.28 * Math.sin(p.x * 0.22 + p.y * 0.8);
        return hsv(0.105, 0.48, clamp(s.mid * focus * detail));
      } },
    { id: "agudos", name: "Agudos (audio)", audio: true,
      init: () => ({ treble: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        s.treble += (a.treble - s.treble) * (1 - Math.exp(-step * (a.treble > s.treble ? 15 : 5)));
      },
      px: (s, p) => {
        if (s.treble < 0.012) return [0, 0, 0];
        const pattern = 0.5 + 0.5 * Math.sin(p.i * 2.17 + p.col * 9.1);
        const rowBias = 0.32 + 0.68 * (1 - p.row);
        const sparkle = Math.pow(pattern, 7) * rowBias;
        return hsv(0.56, 0.22, clamp(s.treble * (0.12 + sparkle * 1.35)));
      } },
    { id: "cascada", name: "Cascada espectral (audio)", audio: true,
      init: () => ({ history: new Float32Array(8 * 18), cursor: 0 }),
      prep: (s, t, dt, a) => {
        const base = s.cursor * 18;
        for (let i = 0; i < 18; i++) s.history[base + i] = a.bars[i];
        s.cursor = (s.cursor + 1) % 8;
      },
      px: (s, p) => {
        const band = Math.min(17, Math.floor(p.col * 18));
        const age = Math.min(7, Math.floor((1 - p.row) * 8));
        const slot = (s.cursor - 1 - age + 8) % 8;
        const value = s.history[slot * 18 + band];
        return hsv(0.56 - band * 0.003, 0.58, value * 0.9);
      } },
  ];
  // Devuelve los 378 bytes del cuadro (R,G,B en el offset de cada tecla) y los colores para la vista previa.
  // opt.tint: [r,g,b] para usar un solo color. opt.floor: nivel de negro, 0 a 1.
  function renderFrame(preset, st, t, dt, a, master, opt) {
    if (preset.prep) preset.prep(st, t, dt, a);
    const tint = opt && opt.tint, f = ((opt && opt.floor) || 0) * 255;
    const data = new Uint8Array(378), colors = new Array(PTS.length);
    for (const p of PTS) {
      let c = preset.px(st, p, t, a);
      if (tint) { const v = Math.max(c[0], c[1], c[2]) / 255; c = [tint[0] * v, tint[1] * v, tint[2] * v]; }
      const o = c.map(v => Math.round(clamp(v * master - f, 0, 255)));
      data[p.off] = o[0]; data[p.off + 1] = o[1]; data[p.off + 2] = o[2]; colors[p.i] = o;
    }
    return { data, colors };
  }

  // Analisis del espectro: graves, medios, agudos, 18 barras, nivel y beat.
  function makeAnalyzer(sampleRate, fftSize, nBars = 18) {
    const hz = sampleRate / fftSize;
    const edges = Array.from({ length: nBars + 1 }, (_, i) => 35 * Math.pow(14000 / 35, i / nBars));
    // Calcula RMS y pico. En graves, el pico evita diluir una nota estrecha
    // entre todos los bins de una banda relativamente ancha.
    const band = (b, lo, hi) => {
      const i0 = Math.max(1, Math.floor(lo / hz));
      const i1 = Math.min(b.length, Math.max(i0 + 1, Math.ceil(hi / hz)));
      let power = 0, peak = 0, count = 0;
      for (let i = i0; i < i1; i++) {
        const v = b[i] / 255;
        power += v * v;
        peak = Math.max(peak, v);
        count++;
      }
      return count ? { rms: Math.sqrt(power / count), peak } : { rms: 0, peak: 0 };
    };
    const st = {
      ref: 0.16, bassRef: 0.07, bassS: 0, bassAvg: 0.08,
      previousBass: 0, since: 1
    };
    return { update(bytes, dt, sens = 1, bassSens = 1.4) {
      const step = Math.min(Math.max(dt, 0), 0.1);
      const bassBand = band(bytes, 30, 180);
      const midBand = band(bytes, 180, 2200);
      const trebleBand = band(bytes, 2200, 10000);
      // Mezcla RMS con pico para no perder golpes de bombo y notas graves sostenidas.
      const bassRaw = Math.max(bassBand.rms, bassBand.peak * 0.72);
      const midRaw = midBand.rms;
      const trebleRaw = trebleBand.rms;
      const levelRaw = (bassBand.rms + midRaw + trebleRaw) / 3;
      st.ref = Math.max(levelRaw, st.ref * Math.exp(-step * 0.35), 0.045);
      st.bassRef = Math.max(bassRaw, st.bassRef * Math.exp(-step * 0.95), 0.035);
      const n = v => clamp((v / st.ref) * sens);
      const bass = clamp((bassRaw / st.bassRef) * sens * bassSens * 0.72);
      const mid = n(midRaw), treble = n(trebleRaw), level = n(levelRaw);
      const bars = new Float32Array(nBars);
      for (let i = 0; i < nBars; i++) bars[i] = n(band(bytes, edges[i], edges[i + 1]).rms);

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
      return { level, bass, bassS: st.bassS, mid, treble, beat, bars };
    } };
  }
  return { PRESETS, PTS, SILENT, renderFrame, makeAnalyzer, hsv };
})();

