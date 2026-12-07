/* Presets en vivo y analisis de audio para el K673SP. Solo calculo: no accede al teclado. */
const LIVE = (() => {
  const ASPECT = 2.615, H = 100 / ASPECT;
  const PTS = K673.KEYS.map((k, i) => ({ i, off: k.off, slot: k.slot, x: k.x + k.w / 2, y: (k.y + k.h / 2) / ASPECT,
    col: (k.x + k.w / 2) / 100, row: (k.y + k.h / 2) / 100 }));
  const clamp = (v, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
  const sin01 = (x) => 0.5 + 0.5 * Math.sin(x);
  const hsv = (h, s, v) => {
    h = ((h % 1) + 1) % 1; const i = Math.floor(h * 6), f = h * 6 - i, p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s);
    const c = [[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]][i % 6]; return [c[0] * 255, c[1] * 255, c[2] * 255];
  };
  const SILENT = Object.freeze({ level: 0, bass: 0, bassS: 0, mid: 0, treble: 0, beat: false, bars: new Float32Array(18) });
  const fire = (p, boost, t, speed) => {
    const fl = sin01(p.x * 0.7 + t * speed + Math.sin(t * 3 + p.x * 0.2) * 2), heat = clamp(p.row * 1.15 - 0.2 + (fl - 0.5) * 0.5 + boost);
    return hsv(0.01 + 0.1 * heat, 1, Math.pow(heat, 0.8));
  };
  const sparks = () => ({ a: new Float32Array(PTS.length) });
  const decay = (s, dt, k) => { for (let i = 0; i < s.a.length; i++) s.a[i] = Math.max(0, s.a[i] - dt * k); };

  // Cada preset: px(estado, tecla, tiempo, audio) devuelve [r,g,b] de 0 a 255. prep(...) corre una vez por cuadro.
  const PRESETS = [
    { id: "aurora", name: "Aurora", audio: false, px: (s, p, t) => hsv(0.45 + 0.3 * sin01(p.x * 0.03 + t * 0.1) + 0.08 * Math.sin(p.y * 0.2 + t * 0.7), 0.85, 0.3 + 0.7 * sin01(p.x * 0.09 - t * 0.8 + Math.sin(p.y * 0.3 + t * 0.5) * 1.5)) },
    { id: "fuego", name: "Fuego", audio: false, px: (s, p, t) => fire(p, 0, t, 6) },
    { id: "oceano", name: "Océano", audio: false, px: (s, p, t) => hsv(0.5 + 0.12 * sin01(p.x * 0.05 - t * 0.3), 0.9, 0.25 + 0.75 * sin01(p.x * 0.12 + t * 1.2 + p.row * 3)) },
    { id: "arcoiris", name: "Arcoíris diagonal", audio: false, px: (s, p, t) => hsv(p.x * 0.006 + p.y * 0.012 - t * 0.15, 1, 1) },
    { id: "lluvia", name: "Lluvia neón", audio: false,
      init: () => ({ head: Array.from({ length: 22 }, Math.random), v: Array.from({ length: 22 }, () => 0.25 + Math.random() * 0.5) }),
      prep: (s, t, dt) => s.head.forEach((h, i) => { s.head[i] = h + dt * s.v[i]; if (s.head[i] > 1.6) { s.head[i] = -Math.random() * 0.5; s.v[i] = 0.25 + Math.random() * 0.5; } }),
      px: (s, p) => { const d = s.head[Math.min(21, Math.floor(p.col * 22))] - p.row, v = d >= 0 ? clamp(1 - d * 2.2) : 0; return hsv(0.45 + 0.1 * p.col, d >= 0 && d < 0.06 ? 0.3 : 1, 0.03 + 0.97 * v * v); } },
    { id: "chispas", name: "Chispas", audio: false, init: sparks,
      prep: (s, t, dt) => { decay(s, dt, 1.6); if (Math.random() < dt * 14) s.a[(Math.random() * s.a.length) | 0] = 1; },
      px: (s, p, t) => hsv(0.6 + 0.3 * sin01(t * 0.2 + p.x * 0.02), 0.6 * (1 - s.a[p.i]), 0.04 + 0.96 * s.a[p.i]) },
    { id: "pulso", name: "Pulso central", audio: false, px: (s, p, t) => hsv(0.75 + Math.hypot(p.x - 50, p.y - H / 2) / 55 * 0.25, 1, 0.15 + 0.85 * sin01(Math.hypot(p.x - 50, p.y - H / 2) / 55 * 8 - t * 3)) },
    { id: "espectro", name: "Espectro (audio)", audio: true, px: (s, p, t, a) => { const up = 1 - p.row; return up <= a.bars[Math.min(17, Math.floor(p.col * 18))] ? hsv(0.33 - 0.33 * up, 1, 1) : hsv(0.6, 1, 0.03); } },
    { id: "graves", name: "Pulso de graves (audio)", audio: true, init: () => ({ hue: 0.6 }),
      prep: (s, t, dt, a) => { s.hue += dt * 0.03 + (a.beat ? 0.08 : 0); }, px: (s, p, t, a) => hsv(s.hue + p.col * 0.12, 1, 0.06 + 0.94 * a.bassS) },
    { id: "ondas", name: "Ondas del beat (audio)", audio: true, init: () => ({ r: [] }),
      prep: (s, t, dt, a) => { if (a.beat) s.r.push({ r: 0, h: Math.random() }); s.r.forEach((o) => { o.r += dt * 55; }); s.r = s.r.filter((o) => o.r < 80); },
      px: (s, p, t, a) => { const d = Math.hypot(p.x - 50, p.y - H / 2); let v = 0.03 + 0.1 * a.level, h = 0.6;
        for (const o of s.r) { const w = Math.exp(-(((d - o.r) / 7) ** 2)) * (1 - o.r / 80); if (w > v) { v = w; h = o.h; } } return hsv(h, 0.9, clamp(v)); } },
    { id: "fuegoaudio", name: "Fuego reactivo (audio)", audio: true, px: (s, p, t, a) => fire(p, a.level * 0.9 - 0.1, t, 6 + a.level * 8) },
    { id: "arcoirisaudio", name: "Arcoíris reactivo (audio)", audio: true, init: () => ({ ph: 0 }),
      prep: (s, t, dt, a) => { s.ph += dt * (0.05 + a.level * 0.9); }, px: (s, p, t, a) => hsv(p.x * 0.006 + p.y * 0.012 - s.ph, 1, 0.2 + 0.8 * Math.pow(a.level, 0.7)) },
    { id: "agudos", name: "Chispas por agudos (audio)", audio: true, init: sparks,
      prep: (s, t, dt, a) => { decay(s, dt, 2.2); for (let k = Math.round(a.treble * 6 * dt * 30); k > 0; k--) s.a[(Math.random() * s.a.length) | 0] = 1; },
      px: (s, p, t) => hsv(0.55 + 0.4 * p.col + t * 0.05, 0.8 - 0.5 * s.a[p.i], 0.03 + 0.97 * s.a[p.i]) },
    { id: "escaner", name: "Escáner", audio: false, px: (s, p, t) => { const d = p.col - sin01(t * 2.2); return hsv(0.98 + t * 0.02, 1, 0.03 + 0.97 * Math.exp(-d * d * 260)); } },
    { id: "cometas", name: "Cometas", audio: false,
      init: () => ({ c: Array.from({ length: 4 }, () => ({ x: Math.random() * 140 - 20, y: Math.random() * H, v: 25 + Math.random() * 25, h: Math.random() })) }),
      prep: (s, t, dt) => s.c.forEach((o) => { o.x += dt * o.v; o.y += dt * o.v * 0.25; if (o.x > 125 || o.y > H + 10) { o.x = -20 - Math.random() * 40; o.y = Math.random() * H * 0.8 - 5; o.v = 25 + Math.random() * 25; o.h = Math.random(); } }),
      px: (s, p) => { let v = 0.02, h = 0.6; for (const o of s.c) { const dx = o.x - p.x, dy = o.y - p.y, along = dx * 0.97 + dy * 0.24, side = dx * 0.24 - dy * 0.97;
        if (along >= 0) { const w = Math.exp(-along / 9) * Math.exp(-side * side / 6); if (w > v) { v = w; h = o.h; } } } return hsv(h, 0.8, clamp(v)); } },
    { id: "rayo", name: "Relámpagos", audio: false, init: () => ({ f: 0, x: 0.5 }),
      prep: (s, t, dt) => { s.f = Math.max(0, s.f - dt * 3.5); if (Math.random() < dt * 0.7) { s.f = 1; s.x = Math.random(); } },
      px: (s, p) => hsv(0.62, 0.35 * (1 - s.f) + 0.1, 0.02 + 0.98 * s.f * s.f * Math.exp(-Math.abs(p.col - s.x) * 1.6)) },
    { id: "lava", name: "Lava", audio: false, px: (s, p, t) => { const v = sin01(p.x * 0.08 + t * 0.4) * sin01(p.y * 0.35 - t * 0.6) + sin01(p.x * 0.05 - p.y * 0.2 + t * 0.3) * 0.5; return hsv(0.98 + 0.1 * clamp(v / 1.5), 1, 0.1 + 0.9 * clamp(v / 1.3)); } },
    { id: "latido", name: "Latido", audio: false, px: (s, p, t) => { const ph = t % 1.3, e = Math.exp(-7 * ph) + (ph > 0.25 ? 0.7 * Math.exp(-8 * (ph - 0.25)) : 0), d = Math.hypot(p.x - 50, p.y - H / 2) / 60; return hsv(0, 1, 0.04 + 0.96 * clamp(e) * clamp(1.15 - d)); } },
    { id: "espejo", name: "Espectro espejo (audio)", audio: true, px: (s, p, t, a) => { const i = Math.min(17, Math.floor(Math.abs(p.col - 0.5) * 2 * 18)); return Math.abs(p.row - 0.5) * 2 <= a.bars[i] ? hsv(0.55 + i * 0.025, 1, 1) : hsv(0.7, 1, 0.025); } },
    { id: "vu", name: "Medidor de nivel (audio)", audio: true, px: (s, p, t, a) => (p.col <= a.level ? hsv(0.33 - 0.33 * p.col, 1, 1) : hsv(0.5, 1, 0.025)) },
    { id: "plasma", name: "Plasma reactivo (audio)", audio: true, init: () => ({ ph: 0, hue: 0 }),
      prep: (s, t, dt, a) => { s.ph += dt * (0.4 + a.level * 3); s.hue += dt * 0.02 + (a.beat ? 0.1 : 0); },
      px: (s, p, t, a) => hsv(s.hue + 0.25 * sin01(p.x * 0.1 + s.ph) + 0.25 * sin01(p.y * 0.3 - s.ph * 0.7), 1, 0.1 + 0.9 * clamp(sin01(p.x * 0.12 - s.ph) * 0.5 + sin01(p.y * 0.4 + s.ph) * 0.5 + a.bassS * 0.5 - 0.2)) },
    { id: "destellos", name: "Destellos de graves (audio)", audio: true, init: sparks,
      prep: (s, t, dt, a) => { decay(s, dt, 2.5); if (a.beat) for (let k = 0; k < 14; k++) s.a[(Math.random() * s.a.length) | 0] = 1; },
      px: (s, p, t) => hsv(0.9 + 0.2 * p.col + t * 0.04, 0.9 - 0.4 * s.a[p.i], 0.03 + 0.97 * s.a[p.i]) },
    { id: "respira", name: "Respiración", audio: false, px: (s, p, t) => hsv(0.55 + 0.1 * p.col, 0.7, 0.08 + 0.92 * Math.pow(sin01(t * 0.9 - 1.57), 2)) },
    { id: "atardecer", name: "Atardecer", audio: false, px: (s, p, t) => hsv(0.88 + 0.17 * p.row + 0.03 * Math.sin(t * 0.2 + p.col * 2), 0.85, 0.45 + 0.3 * sin01(t * 0.3 + p.col * 2) + 0.25 * p.row) },
    { id: "luciernagas", name: "Luciérnagas", audio: false, px: (s, p, t) => hsv(0.16 + 0.03 * sin01(p.i), 0.8, 0.02 + 0.9 * Math.pow(sin01(t * (0.3 + 0.4 * ((p.i * 7) % 5) / 5) + p.i * 2.399), 14)) },
    { id: "ondasuaves", name: "Ondas suaves (audio)", audio: true, init: () => ({ lv: 0, ph: 0 }),
      prep: (s, t, dt, a) => { s.lv += (a.level - s.lv) * Math.min(1, dt * 2.5); s.ph += dt * (0.5 + s.lv * 1.5); },
      px: (s, p) => hsv(0.55 + 0.15 * p.col + 0.1 * s.lv, 0.75, 0.08 + 0.92 * s.lv * sin01(p.x * 0.1 - s.ph * 3 + p.row * 2)) },
    { id: "respiramusica", name: "Respira con la música (audio)", audio: true, init: () => ({ lv: 0, h: 0.6 }),
      prep: (s, t, dt, a) => { s.lv += (a.level - s.lv) * Math.min(1, dt * 2); s.h += dt * 0.01; }, px: (s, p) => hsv(s.h + 0.15 * p.col, 0.7, 0.06 + 0.94 * s.lv * s.lv) },
    { id: "auroraaudio", name: "Aurora reactiva (audio)", audio: true, init: () => ({ m: 0 }),
      prep: (s, t, dt, a) => { s.m += (a.mid - s.m) * Math.min(1, dt * 3); },
      px: (s, p, t) => hsv(0.45 + 0.3 * sin01(p.x * 0.03 + t * 0.1) + 0.15 * s.m, 0.85, 0.12 + 0.88 * s.m * sin01(p.x * 0.09 - t * 0.8 + Math.sin(p.y * 0.3 + t * 0.5) * 1.5)) },
    { id: "barrassuaves", name: "Barras suaves (audio)", audio: true, init: () => ({ b: new Float32Array(18) }),
      prep: (s, t, dt, a) => { for (let i = 0; i < 18; i++) s.b[i] = Math.max(a.bars[i], s.b[i] - dt * 0.9); },
      px: (s, p) => { const up = 1 - p.row; return up <= s.b[Math.min(17, Math.floor(p.col * 18))] ? hsv(0.55 + 0.2 * up, 0.8, 0.8) : hsv(0.65, 0.9, 0.03); } },
    {
      id: "kickbloom",
      name: "Explosión de graves (audio)",
      audio: true,
      init: () => ({ rings: [], flash: 0, hue: 0.84 }),
      prep: (s, t, dt, a) => {
        if (a.beat) {
          s.rings.push({ r: 0, h: s.hue, power: 1 });
          s.hue = (s.hue + 0.13) % 1;
          s.flash = 1;
        }
        s.flash = Math.max(0, s.flash - dt * 2.8);
        for (const ring of s.rings) {
          ring.r += dt * 58;
          ring.power = Math.max(0, ring.power - dt * 0.75);
        }
        s.rings = s.rings.filter(ring => ring.r < 75 && ring.power > 0.03);
        if (s.rings.length > 6) s.rings.splice(0, s.rings.length - 6);
      },
      px: (s, p, t, a) => {
        const d = Math.hypot(p.x - 50, p.y - H / 2);
        let v = 0.025 + 0.14 * a.bassS + 0.18 * s.flash;
        let h = 0.84 + 0.08 * p.col;
        for (const ring of s.rings) {
          const wave = Math.exp(-(((d - ring.r) / 5.2) ** 2)) * ring.power;
          if (wave > v) {
            v = wave;
            h = ring.h;
          }
        }
        return hsv(h, 0.92, clamp(v));
      }
    },

    // 2. Ecualizador de 18 bandas con suavizado y retención breve del pico.
    {
      id: "equalizer-neon",
      name: "Ecualizador neón (audio)",
      audio: true,
      init: () => ({ bands: new Float32Array(18), peaks: new Float32Array(18) }),
      prep: (s, t, dt, a) => {
        for (let i = 0; i < 18; i++) {
          s.bands[i] += (a.bars[i] - s.bands[i]) * Math.min(1, dt * 9);
          s.peaks[i] = Math.max(s.bands[i], s.peaks[i] - dt * 0.55);
        }
      },
      px: (s, p) => {
        const i = Math.min(17, Math.floor(p.col * 18));
        const y = clamp(p.row * 2.615);
        const height = s.bands[i];
        const top = 1 - height;
        const inside = y >= top;
        const cap = Math.exp(-(((y - top) / 0.055) ** 2)) * s.peaks[i];
        const v = Math.max(inside ? 0.28 + 0.72 * height : 0.012, cap * 0.95);
        return hsv(0.58 - (i / 17) * 0.50, 0.96, clamp(v));
      }
    },

    // 3. Tres zonas de frecuencia: graves magenta, medios cian y agudos ámbar.
    {
      id: "organ-rgb",
      name: "Órgano de frecuencias (audio)",
      audio: true,
      init: () => ({ bass: 0, mid: 0, treble: 0 }),
      prep: (s, t, dt, a) => {
        const k = Math.min(1, dt * 7);
        s.bass += (a.bassS - s.bass) * k;
        s.mid += (a.mid - s.mid) * k;
        s.treble += (a.treble - s.treble) * k;
      },
      px: (s, p, t) => {
        const bassZone = clamp(s.bass) * Math.exp(-(((p.col - 0.16) / 0.27) ** 2));
        const midZone = clamp(s.mid) * Math.exp(-(((p.col - 0.50) / 0.27) ** 2));
        const highZone = clamp(s.treble) * Math.exp(-(((p.col - 0.84) / 0.27) ** 2));
        const movement = 0.68 + 0.32 * sin01(p.x * 0.075 + t * 1.4 + p.row * 8);
        const low = bassZone * movement;
        const middle = midZone * movement;
        const high = highZone * movement;
        return [
          clamp((low * 205 + high * 255), 0, 255),
          clamp((low * 12 + middle * 220 + high * 118), 0, 255),
          clamp((low * 255 + middle * 255 + high * 8), 0, 255)
        ];
      }
    },

    // 4. Cada golpe de bombo dispara un cometa que cruza una fila del teclado.
    {
      id: "beat-comets",
      name: "Cometas del beat (audio)",
      audio: true,
      init: () => ({ comets: [], hue: 0.52 }),
      prep: (s, t, dt, a) => {
        if (a.beat) {
          s.comets.push({ x: -8, y: Math.random() * H, speed: 36 + Math.random() * 22, hue: s.hue, life: 1 });
          s.hue = (s.hue + 0.12) % 1;
        }
        for (const comet of s.comets) {
          comet.x += dt * comet.speed;
          comet.life = Math.max(0, comet.life - dt * 0.32);
        }
        s.comets = s.comets.filter(comet => comet.x < 115 && comet.life > 0.04);
        if (s.comets.length > 6) s.comets.splice(0, s.comets.length - 6);
      },
      px: (s, p, t, a) => {
        let v = 0.015 + 0.035 * a.treble;
        let h = 0.52;
        for (const comet of s.comets) {
          const dx = comet.x - p.x;
          const dy = p.y - comet.y;
          if (dx >= -1 && dx < 30) {
            const tail = Math.exp(-Math.max(0, dx) / 10) * Math.exp(-(dy * dy) / 5) * comet.life;
            const head = Math.exp(-((dx / 2.6) ** 2)) * Math.exp(-(dy * dy) / 2) * comet.life;
            const glow = Math.max(tail * 0.82, head);
            if (glow > v) {
              v = glow;
              h = comet.hue;
            }
          }
        }
        return hsv(h, 0.9, clamp(v));
      }
    },

    // 5. Ondas fluidas moduladas por medios, útiles para melodías y voces.
    {
      id: "mid-tide",
      name: "Marea de medios (audio)",
      audio: true,
      init: () => ({ mid: 0, phase: 0 }),
      prep: (s, t, dt, a) => {
        s.mid += (a.mid - s.mid) * Math.min(1, dt * 4.5);
        s.phase += dt * (0.75 + s.mid * 2.2);
      },
      px: (s, p) => {
        const y = clamp(p.row * 2.615);
        const waveA = sin01(p.x * 0.055 - s.phase + Math.sin(y * 7 + p.col * 4) * 1.3);
        const waveB = sin01(p.x * 0.031 + s.phase * 0.65 - y * 5);
        const v = 0.025 + 0.94 * s.mid * (0.22 + 0.48 * waveA + 0.30 * waveB);
        const h = 0.70 + 0.16 * waveA + 0.05 * y;
        return hsv(h, 0.88, clamp(v));
      }
    },

    // 6. Pulso de pista: cada beat cambia la paleta y hace respirar todo el teclado.
    {
      id: "club-rhythm",
      name: "Ritmo de club (audio)",
      audio: true,
      init: () => ({ hit: 0, level: 0, hue: 0.88, phase: 0 }),
      prep: (s, t, dt, a) => {
        if (a.beat) {
          s.hit = 1;
          s.hue = (s.hue + 0.115) % 1;
        }
        s.hit = Math.max(0, s.hit - dt * 2.4);
        s.level += (a.level - s.level) * Math.min(1, dt * 4);
        s.phase += dt * (0.6 + s.level * 2.0);
      },
      px: (s, p, t) => {
        const y = clamp(p.row * 2.615);
        const bands = 0.55 + 0.45 * sin01(p.x * 0.085 + y * 5 - s.phase * 2);
        const energy = Math.max(s.hit * 0.95, s.level * 0.62);
        const v = 0.018 + energy * (0.22 + 0.78 * bands);
        const h = s.hue + 0.12 * p.col + 0.035 * y + 0.025 * Math.sin(t * 1.7 + p.x * 0.025);
        return hsv(h, 0.96, clamp(v));
      }
  ];

  // Devuelve los 378 bytes del cuadro (R,G,B en el offset de cada tecla) y los colores para la vista previa.
  // opt.tint: [r,g,b] para usar un solo color (se conserva la forma del efecto). opt.floor: nivel de negro, 0 a 1.
  function renderFrame(preset, st, t, dt, a, master, opt) {
    if (preset.prep) preset.prep(st, t, dt, a);
    const tint = opt && opt.tint, f = ((opt && opt.floor) || 0) * 255;
    const data = new Uint8Array(378), colors = new Array(PTS.length);
    for (const p of PTS) {
      let c = preset.px(st, p, t, a);
      if (tint) { const v = Math.max(c[0], c[1], c[2]) / 255; c = [tint[0] * v, tint[1] * v, tint[2] * v]; }
      const o = c.map((v) => Math.round(clamp(v * master - f, 0, 255)));
      data[p.off] = o[0]; data[p.off + 1] = o[1]; data[p.off + 2] = o[2]; colors[p.i] = o;
    }
    return { data, colors };
  }

  // Analisis del espectro (bytes 0..255 de un AnalyserNode): graves, medios, agudos, 18 barras, nivel y beat.
  function makeAnalyzer(sampleRate, fftSize, nBars = 18) {
    const hz = sampleRate / fftSize, edges = Array.from({ length: nBars + 1 }, (_, i) => 40 * Math.pow(12000 / 40, i / nBars));
    const band = (b, lo, hi) => { const i0 = Math.max(1, Math.floor(lo / hz)), i1 = Math.max(i0 + 1, Math.ceil(hi / hz)); let s = 0; for (let i = i0; i < i1 && i < b.length; i++) s += b[i]; return s / (i1 - i0) / 255; };
    const st = { ref: 0.2, bassS: 0, avg: 0, since: 1 };
    return { update(bytes, dt, sens = 1) {
      const bass = band(bytes, 20, 150), mid = band(bytes, 150, 2000), treble = band(bytes, 2000, 8000);
      const level = (bass + mid + treble) / 3;
      st.ref = Math.max(level, st.ref * (1 - dt * 0.2), 0.12);  // control automatico de ganancia: se adapta al volumen
      const n = (v) => clamp((v / st.ref) * sens), nb = n(bass);
      const bars = new Float32Array(nBars); for (let i = 0; i < nBars; i++) bars[i] = n(band(bytes, edges[i], edges[i + 1]));
      st.bassS = Math.max(nb, st.bassS - dt * 2.5); st.since += dt;
      const beat = nb > st.avg * 1.35 + 0.08 && nb > 0.3 && st.since > 0.18;
      if (beat) st.since = 0;
      st.avg += (nb - st.avg) * Math.min(1, dt * 1.5);
      return { level: n(level), bass: nb, bassS: st.bassS, mid: n(mid), treble: n(treble), beat, bars };
    } };
  }
  return { PRESETS, PTS, SILENT, renderFrame, makeAnalyzer, hsv };
})();
