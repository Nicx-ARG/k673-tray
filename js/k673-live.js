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

  // Orden físico serpenteante para Retro Snake: cada fila invierte el sentido.
  const SNAKE_PATH = (() => {
    const rows = [];
    for (const p of PTS.slice().sort((a,b) => a.y - b.y)) {
      let row = rows[rows.length - 1];
      if (!row || Math.abs(row[0].y - p.y) > 2.5) rows.push(row = []);
      row.push(p);
    }
    rows.forEach((row, i) => row.sort((a,b) => (i % 2 ? b.x - a.x : a.x - b.x)));
    return rows.flat();
  })();
  const SNAKE_INDEX = new Map(SNAKE_PATH.map((p, i) => [p.i, i]));

  // Cada preset devuelve [r,g,b] de 0 a 255. prep(...) se ejecuta una vez por cuadro.
  const PRESETS = [
    { id: "aurora", name: "Aurora", audio: false,
      px: (s, p, t) => hsv(0.45 + 0.3 * sin01(p.x * 0.03 + t * 0.1) + 0.08 * Math.sin(p.y * 0.2 + t * 0.7), 0.85, 0.3 + 0.7 * sin01(p.x * 0.09 - t * 0.8 + Math.sin(p.y * 0.3 + t * 0.5) * 1.5)) },
    { id: "fuego", name: "Fuego", audio: false, px: (s, p, t) => fire(p, 0, t, 6) },
    { id: "oceano", name: "Océano", audio: false,
      px: (s, p, t) => hsv(0.5 + 0.12 * sin01(p.x * 0.05 - t * 0.3), 0.9, 0.25 + 0.75 * sin01(p.x * 0.12 + t * 1.2 + p.row * 3)) },
    { id: "arcoiris", name: "Arcoíris diagonal", audio: false, px: (s, p, t) => hsv(p.x * 0.006 + p.y * 0.012 - t * 0.15, 1, 1) },
    { id: "lluvia", name: "Lluvia neón", audio: false,
      init: () => ({ head: Array.from({ length: 22 }, Math.random), v: Array.from({ length: 22 }, () => 0.25 + Math.random() * 0.5) }),
      prep: (s, t, dt) => s.head.forEach((h, i) => { s.head[i] = h + dt * s.v[i]; if (s.head[i] > 1.6) { s.head[i] = -Math.random() * 0.5; s.v[i] = 0.25 + Math.random() * 0.5; } }),
      px: (s, p) => { const d = s.head[Math.min(21, Math.floor(p.col * 22))] - p.row; const v = d >= 0 ? clamp(1 - d * 2.2) : 0; return hsv(0.45 + 0.1 * p.col, d >= 0 && d < 0.06 ? 0.3 : 1, 0.03 + 0.97 * v * v); } },
    { id: "chispas", name: "Chispas", audio: false, init: sparks,
      prep: (s, t, dt) => { decay(s, dt, 1.6); if (Math.random() < dt * 14) s.a[(Math.random() * s.a.length) | 0] = 1; },
      px: (s, p, t) => hsv(0.6 + 0.3 * sin01(t * 0.2 + p.x * 0.02), 0.6 * (1 - s.a[p.i]), 0.04 + 0.96 * s.a[p.i]) },
    { id: "pulso", name: "Pulso central", audio: false,
      px: (s, p, t) => hsv(0.75 + Math.hypot(p.x - 50, p.y - H / 2) / 55 * 0.25, 1, 0.15 + 0.85 * sin01(Math.hypot(p.x - 50, p.y - H / 2) / 55 * 8 - t * 3)) },
    { id: "espectro", name: "Espectro (audio)", audio: true,
      px: (s, p, t, a) => { const up = 1 - p.row; return up <= a.bars[Math.min(17, Math.floor(p.col * 18))] ? hsv(0.33 - 0.33 * up, 1, 1) : hsv(0.6, 1, 0.03); } },
    { id: "escaner", name: "Escáner", audio: false,
      px: (s, p, t) => { const d = p.col - sin01(t * 2.2); return hsv(0.98 + t * 0.02, 1, 0.03 + 0.97 * Math.exp(-d * d * 260)); } },
    { id: "cometas", name: "Cometas", audio: false,
      init: () => ({ c: Array.from({ length: 4 }, () => ({ x: Math.random() * 140 - 20, y: Math.random() * H, v: 25 + Math.random() * 25, h: Math.random() })) }),
      prep: (s, t, dt) => s.c.forEach(o => { o.x += dt * o.v; o.y += dt * o.v * 0.25; if (o.x > 125 || o.y > H + 10) { o.x = -20 - Math.random() * 40; o.y = Math.random() * H * 0.8 - 5; o.v = 25 + Math.random() * 25; o.h = Math.random(); } }),
      px: (s, p) => { let v = 0.02, h = 0.6; for (const o of s.c) { const dx = o.x - p.x, dy = o.y - p.y, along = dx * 0.97 + dy * 0.24, side = dx * 0.24 - dy * 0.97; if (along >= 0) { const w = Math.exp(-along / 9) * Math.exp(-side * side / 6); if (w > v) { v = w; h = o.h; } } } return hsv(h, 0.8, clamp(v)); } },
    { id: "rayo", name: "Relámpagos", audio: false, init: () => ({ f: 0, x: 0.5 }),
      prep: (s, t, dt) => { s.f = Math.max(0, s.f - dt * 3.5); if (Math.random() < dt * 0.7) { s.f = 1; s.x = Math.random(); } },
      px: (s, p) => hsv(0.62, 0.35 * (1 - s.f) + 0.1, 0.02 + 0.98 * s.f * s.f * Math.exp(-Math.abs(p.col - s.x) * 1.6)) },
    { id: "lava", name: "Lava", audio: false,
      px: (s, p, t) => { const v = sin01(p.x * 0.08 + t * 0.4) * sin01(p.y * 0.35 - t * 0.6) + sin01(p.x * 0.05 - p.y * 0.2 + t * 0.3) * 0.5; return hsv(0.98 + 0.1 * clamp(v / 1.5), 1, 0.1 + 0.9 * clamp(v / 1.3)); } },
    { id: "latido", name: "Latido", audio: false,
      px: (s, p, t) => { const ph = t % 1.3, e = Math.exp(-7 * ph) + (ph > 0.25 ? 0.7 * Math.exp(-8 * (ph - 0.25)) : 0), d = Math.hypot(p.x - 50, p.y - H / 2) / 60; return hsv(0, 1, 0.04 + 0.96 * clamp(e) * clamp(1.15 - d)); } },
    { id: "espejo", name: "Espectro espejo (audio)", audio: true,
      px: (s, p, t, a) => { const i = Math.min(17, Math.floor(Math.abs(p.col - 0.5) * 2 * 18)); return Math.abs(p.row - 0.5) * 2 <= a.bars[i] ? hsv(0.55 + i * 0.025, 1, 1) : hsv(0.7, 1, 0.025); } },
    { id: "vu", name: "Medidor de nivel (audio)", audio: true,
      px: (s, p, t, a) => p.col <= a.level ? hsv(0.33 - 0.33 * p.col, 1, 1) : hsv(0.5, 1, 0.025) },
    { id: "respira", name: "Respiración", audio: false, px: (s, p, t) => hsv(0.55 + 0.1 * p.col, 0.7, 0.08 + 0.92 * Math.pow(sin01(t * 0.9 - 1.57), 2)) },
    { id: "atardecer", name: "Atardecer", audio: false,
      px: (s, p, t) => hsv(0.88 + 0.17 * p.row + 0.03 * Math.sin(t * 0.2 + p.col * 2), 0.85, 0.45 + 0.3 * sin01(t * 0.3 + p.col * 2) + 0.25 * p.row) },
    { id: "luciernagas", name: "Luciérnagas", audio: false,
      px: (s, p, t) => hsv(0.16 + 0.03 * sin01(p.i), 0.8, 0.02 + 0.9 * Math.pow(sin01(t * (0.3 + 0.4 * ((p.i * 7) % 5) / 5) + p.i * 2.399), 14)) },
    { id: "perla", name: "Nácar", audio: false,
      px: (s, p, t) => {
        const sheen = sin01(p.col * 3.4 - t * 0.18 + Math.sin(p.row * 2.2 + t * 0.12) * 0.55);
        const hue = 0.76 + 0.20 * sheen + 0.025 * p.row;
        const sat = 0.18 + 0.10 * (1 - sheen);
        const value = 0.66 + 0.16 * sheen;
        return hsv(hue, sat, value);
      } },
    { id: "hielo", name: "Hielo", audio: false,
      px: (s, p, t) => hsv(0.53 + 0.08 * Math.sin(p.col * 3.2 - t * 0.28) + 0.025 * p.row, 0.62, 0.38 + 0.42 * sin01(p.col * 5.5 - t * 0.55 + p.row)) },
    { id: "brasa", name: "Brasa", audio: false,
      px: (s, p, t) => { const v = 0.18 + 0.58 * Math.pow(sin01(t * 0.55 + p.col * 2.4 + p.row * 0.7), 2); return hsv(0.035 + 0.045 * p.row, 0.92, v); } },
    { id: "raindrop", name: "Raindrop", audio: false,
      // Gotas deslizándose por un vidrio: recorrido vertical irregular, estela larga y sin impacto inferior.
      init: () => ({ drops: Array.from({ length: 13 }, () => ({
        x: 3 + Math.random() * 94,
        y: Math.random() * (H + 12) - 6,
        speed: 1.1 + Math.random() * 2.1,
        length: 7 + Math.random() * 15,
        width: 0.65 + Math.random() * 0.65
      })) }),
      prep: (s, t, dt) => {
        for (const d of s.drops) {
          d.y += dt * d.speed;
          if (d.y - d.length > H + 2) {
            d.y = -2 - Math.random() * 10;
            d.x = 3 + Math.random() * 94;
            d.speed = 1.1 + Math.random() * 2.1;
            d.length = 7 + Math.random() * 15;
            d.width = 0.65 + Math.random() * 0.65;
          }
        }
      },
      px: (s, p) => {
        let value = 0;
        for (const d of s.drops) {
          const dx = (p.x - d.x) / d.width;
          if (Math.abs(dx) > 4) continue;
          const across = Math.exp(-dx * dx * 1.35);
          const behind = d.y - p.y;
          const trail = behind > 0 && behind < d.length
            ? Math.pow(1 - behind / d.length, 1.7) * across * 0.34
            : 0;
          const bead = Math.exp(-Math.pow((p.y - d.y) / 1.25, 2)) * across * 0.62;
          value = Math.max(value, trail, bead);
        }
        return hsv(0.55, 0.30, value * 0.58);
      } },
    { id: "retro-snake", name: "Retro Snake", audio: false,
      init: () => ({ head: 0 }),
      // Avanza lentamente por el recorrido. El brillo se interpola entre teclas y
      // la cola larga usa una curva continua para evitar saltos y parpadeos.
      prep: (s, t, dt) => { s.head = (s.head + Math.min(Math.max(dt, 0), 0.1) * 3.0) % SNAKE_PATH.length; },
      px: (s, p) => {
        const index = SNAKE_INDEX.get(p.i);
        const age = (s.head - index + SNAKE_PATH.length) % SNAKE_PATH.length;
        const tail = 7.5;
        const fade = clamp(1 - age / tail);
        const value = Math.pow(fade, 1.35);
        const hue = (0.02 + (s.head - age * 0.72) / SNAKE_PATH.length * 0.72 + 1) % 1;
        return hsv(hue, 0.82, value);
      } },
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
    {
      id: "radial", name: "Pulso radial (audio)", audio: true,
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
        // Evita que el radio base deje las teclas centrales encendidas cuando no hay señal.
        if (s.level < 0.006 && s.pulse < 0.006) return [0, 0, 0];
        const dx = (p.x - 50) / 56.8;
        const dy = (p.y - H / 2) / 56.8;
        const d = Math.hypot(dx, dy);
        const angle = (Math.atan2(dy, dx) + Math.PI) / (2 * Math.PI);
        const band = s.bands[Math.min(17, Math.floor(angle * 18))];
        const radius = s.radius + band * 0.10;
        const edge = Math.exp(-Math.pow((d - radius) / 0.055, 2));
        const inside = d < radius ? 0.18 + 0.58 * (1 - d / Math.max(radius, 0.04)) : 0;
        const glow = Math.max(inside, edge * (0.48 + 0.42 * s.level));
        const value = clamp(glow * (0.35 + 0.65 * s.level) + s.pulse * edge * 0.35);
        return hsv(0.57 - 0.055 * band, 0.88, value);
      }
    },
    {
      id: "anillos-graves", name: "Anillos de graves (audio)", audio: true,
      init: () => ({ rings: [], bass: 0 }),
      prep: (s, t, dt, a) => {
        const step = Math.min(Math.max(dt, 0), 0.1);
        s.bass += (a.bassS - s.bass) * (1 - Math.exp(-step * 10));
        if (a.beat) {
          s.rings.push({ radius: 0, strength: clamp(0.35 + a.bassS * 0.65), life: 1 });
          if (s.rings.length > 4) s.rings.shift();
        }
        for (const ring of s.rings) {
          ring.radius += step * 0.82;
          ring.life *= Math.exp(-step * 1.3);
        }
        s.rings = s.rings.filter(ring => ring.radius < 1.15 && ring.life > 0.04);
      },
      px: (s, p) => {
        const d = Math.hypot((p.x - 50) / 56.8, (p.y - H / 2) / 56.8);
        let wave = 0;
        for (const ring of s.rings) {
          const edge = Math.exp(-Math.pow((d - ring.radius) / 0.055, 2));
          wave = Math.max(wave, edge * ring.life * ring.strength);
        }
        const value = clamp(0.015 + s.bass * 0.07 + wave * 0.9);
        return hsv(0.53, 0.86, value);
      }
    }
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

