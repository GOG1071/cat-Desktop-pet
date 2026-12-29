/* Desktop Pet runtime built on top of the cat-cursor procedural 3D-to-2D engine. */
(function () {
  'use strict';

  const TAU = Math.PI * 2;
  const SE = Math.sin(CatRig.ELEVATION);
  const CE = Math.cos(CatRig.ELEVATION);
  const HERO = -Math.PI / 4;
  const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);

  const canvas = document.getElementById('pet');
  const toastEl = document.getElementById('hud-toast');
  let W = Math.max(1, window.innerWidth);
  let H = Math.max(1, window.innerHeight);
  let dpr = Math.min(window.devicePixelRatio || 1, 2);
  let ctx = fit(canvas, W, H);

  function fit(cv, w, h) {
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    const pw = Math.max(1, Math.round(w * dpr));
    const ph = Math.max(1, Math.round(h * dpr));
    if (cv.width !== pw || cv.height !== ph) {
      cv.width = pw;
      cv.height = ph;
    }
    const c = cv.getContext('2d', { alpha: true, colorSpace: 'srgb', desynchronized: false });
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    return c;
  }

  // Runtime configuration synced from host
  const cfg = {
    coat: 'kitsune',
    scale: 1.0,
    sound: true,
    soundVolume: 0.75,
    yarnEnabled: true,
    mode: 'follow', // 'follow' | 'roam' | 'sleep'
    reactClicks: true,
    reactScroll: true,
    reactShake: true,
    clickRipples: false,
    showOutline: true,
    showShadow: true,
    showBones: false,
    visible: true,
    cursorOffset: 22,
    petKind: 'cat', // 'cat' | 'vrm' (VRM = bò bốn chân, model đọc từ data/vrm)
    vrmModel: '',
  };

  // ------------------------------------------------------------------ VRM pet (bò bốn chân)
  const vrmState = { loading: false, loaded: '', scriptReady: false, scriptLoading: false, failed: false };
  function vlog(m) { try { if (window.petAPI && window.petAPI.log) window.petAPI.log('vrm: ' + m); } catch (_) {} }
  window.addEventListener('error', (e) => vlog('JS error: ' + e.message + ' @' + (e.filename||'') + ':' + e.lineno));
  window.addEventListener('unhandledrejection', (e) => vlog('JS rejection: ' + (e.reason && e.reason.stack || e.reason)));
  vlog('pet-app boot, petAPI.log ok');
  function ensureVrmScript(cb) {
    if (window.VrmPet) { vrmState.scriptReady = true; cb(); return; }
    if (vrmState.scriptLoading) return;
    vrmState.scriptLoading = true;
    const s = document.createElement('script');
    s.src = 'vrm-pet.bundle.js';
    s.onload = () => { vrmState.scriptReady = true; vrmState.scriptLoading = false; vlog('bundle loaded'); cb(); };
    s.onerror = () => { vrmState.scriptLoading = false; vrmState.failed = true; vlog('bundle FAILED to load'); };
    document.head.appendChild(s);
  }
  function syncVrm() {
    if (cfg.petKind !== 'vrm') {
      if (window.VrmPet) window.VrmPet.show(false);
      return;
    }
    ensureVrmScript(() => {
      window.VrmPet.init();
      const want = cfg.vrmModel;
      if (!want) { vrmState.failed = true; return; }
      if (vrmState.loaded === want || vrmState.loading) { window.VrmPet.show(cfg.visible); return; }
      vrmState.loading = true;
      vlog('loading ' + want);
      window.VrmPet.load('vrm/' + encodeURIComponent(want))
        .then((ok) => { if (ok) { vrmState.loaded = want; vrmState.failed = false; vlog('loaded ' + want); } window.VrmPet.show(cfg.visible); })
        .catch((e) => { vrmState.failed = true; vlog('load error: ' + (e && e.stack || e)); })
        .finally(() => { vrmState.loading = false; if (cfg.petKind === 'vrm' && cfg.vrmModel !== vrmState.loaded) syncVrm(); });
    });
  }
  function vrmActive() {
    return cfg.petKind === 'vrm' && !!window.VrmPet && window.VrmPet.ready && vrmState.loaded === cfg.vrmModel;
  }

  // Screen bounds in physical desktop coordinates (updated by host for DPI accuracy)
  const screenMap = {
    left: 0,
    top: 0,
    width: W,
    height: H,
  };

  let toastTimer = 0;
  function showToast(text) {
    if (!text) return;
    toastEl.textContent = text;
    toastEl.classList.add('show');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove('show'), 1800);
  }

  // ------------------------------------------------------------------ Cat Controller
  const cat = CatController.create({
    x: W * 0.5,
    y: H * 0.55,
    scale: cfg.scale,
    reducedMotion: false,
  });
  cat.setBounds(W, H);

  let state = 'idle';
  let frameCat = null;
  let lastCatPos = null;
  let dirty = [];
  let pointer = { x: W * 0.5, y: H * 0.5, seen: false };
  let loadLeft = 0;

  cat.on('state', (e) => {
    state = e.state;
  });

  // ------------------------------------------------------------------ Ball of Yarn (exact 3D floor physics from cat-cursor)
  const yarn = (() => {
    const b = {
      x: 0, z: 0, y: 0,
      vx: 0, vz: 0, vy: 0,
      r: 18,
      tail: [],
      m: [0.8, 0.36, 0.48, -0.6, 0.48, 0.64, 0, -0.8, 0.6],
    };
    const box = { x0: 0, x1: 1, z0: 0, z1: 1 };
    let placed = false;

    const strands = [];
    for (let f = 0; f < 3; f++) {
      for (const side of [1, -1]) {
        for (let k = -2; k <= 2; k++) {
          const axis = (f + 1) % 3;
          const d = k * 0.27;
          const q = Math.sqrt(1 - d * d);
          const line = [];
          for (let i = -9; i <= 9; i++) {
            const a = (i / 9) * 0.86;
            const p = [0, 0, 0];
            p[axis] = d;
            p[f] = side * q * Math.cos(a);
            p[3 - f - axis] = q * Math.sin(a);
            if (Math.abs(p[f]) >= Math.max(Math.abs(p[axis]), Math.abs(p[3 - f - axis])) - 0.03) {
              line.push(p);
            }
          }
          if (line.length > 1) strands.push(line);
        }
      }
    }

    function bounds(left, w, top, bottom, scale, reset) {
      b.r = 16 * scale;
      if (reset) {
        placed = false;
        b.tail = [];
        b.vx = b.vz = b.vy = b.y = 0;
      }
      const m = b.r + 12;
      box.x0 = left + m;
      box.x1 = Math.max(box.x0 + 10, left + w - m - b.r * 0.4);
      box.z0 = (top + m * 1.2) / SE;
      box.z1 = Math.max(box.z0 + 10, (bottom - b.r * 0.8) / SE);
      if (!placed) {
        placed = true;
        b.x = left + w * 0.72;
        b.z = (top + (bottom - top) * 0.78) / SE;
        b.tail = [];
        for (let i = 0; i < 15; i++) {
          b.tail.push({
            x: b.x + b.r * 0.2 + i * b.r * 0.2,
            z: b.z + b.r * 0.5 + Math.sin(i * 0.62) * b.r * 0.42,
          });
        }
      }
      b.x = clamp(b.x, box.x0, box.x1);
      b.z = clamp(b.z, box.z0, box.z1);
    }

    function toss(x, y) {
      b.x = clamp(x != null ? x : W * 0.5, box.x0, box.x1);
      b.z = clamp((y != null ? y : H * 0.5) / SE, box.z0, box.z1);
      b.y = 65;
      const ang = Math.random() * TAU;
      b.vx = Math.cos(ang) * 420;
      b.vz = Math.sin(ang) * 420;
      b.vy = 260;
      b.tail = [];
      for (let i = 0; i < 15; i++) {
        b.tail.push({
          x: b.x + b.r * 0.2 + i * b.r * 0.2,
          z: b.z + b.r * 0.5 + Math.sin(i * 0.62) * b.r * 0.42,
        });
      }
    }

    function roll(dx, dz) {
      const l = Math.hypot(dx, dz);
      if (l < 1e-4) return;
      const a = l / b.r;
      const ux = dz / l;
      const uz = -dx / l;
      const c = Math.cos(a);
      const s = Math.sin(a);
      const t = 1 - c;
      const R = [
        t * ux * ux + c, -s * uz, t * ux * uz,
        s * uz, c, -s * ux,
        t * ux * uz, s * ux, t * uz * uz + c,
      ];
      const m = b.m;
      const o = [];
      for (let i = 0; i < 3; i++) {
        for (let j = 0; j < 3; j++) {
          o.push(R[i * 3] * m[j] + R[i * 3 + 1] * m[3 + j] + R[i * 3 + 2] * m[6 + j]);
        }
      }
      b.m = o;
    }

    function push(vx, vz, up) {
      b.vx += vx;
      b.vz += vz;
      b.vy = Math.max(b.vy, up || 0);
      const v = Math.hypot(b.vx, b.vz);
      const cap = 1500;
      if (v > cap) {
        b.vx *= cap / v;
        b.vz *= cap / v;
      }
    }

    function carry(x, z, dt) {
      const dx = x - b.x;
      const dz = z - b.z;
      const q = 1 - Math.exp(-dt / 0.06);
      const k = 1 / Math.max(dt, 0.004);
      b.x = x;
      b.z = z;
      b.y = b.vy = 0;
      roll(dx, dz);
      b.vx += (dx * k - b.vx) * q;
      b.vz += (dz * k - b.vz) * q;
    }

    function step(dt, isHeld) {
      const v = isHeld ? 0 : Math.hypot(b.vx, b.vz);
      const home = 1 - Math.exp(-dt / 0.09);
      if (!isHeld) {
        for (const [a, lo, hi] of [['x', box.x0, box.x1], ['z', box.z0, box.z1]]) {
          const o = b[a] < lo ? lo - b[a] : b[a] > hi ? hi - b[a] : 0;
          if (o) {
            b[a] += Math.abs(o) < 0.5 ? o : o * home;
            b['v' + a] = 0;
          }
        }
      }
      if (v > 0) {
        const n = Math.max(0, v * Math.exp(-1.05 * dt) - 46 * dt);
        const k = n / v;
        b.vx *= k;
        b.vz *= k;
        const dx = b.vx * dt;
        const dz = b.vz * dt;
        b.x += dx;
        b.z += dz;
        roll(dx, dz);
        if (b.x < box.x0 && b.vx < 0) { b.x = box.x0; b.vx = Math.abs(b.vx) * 0.72; }
        if (b.x > box.x1 && b.vx > 0) { b.x = box.x1; b.vx = -Math.abs(b.vx) * 0.72; }
        if (b.z < box.z0 && b.vz < 0) { b.z = box.z0; b.vz = Math.abs(b.vz) * 0.72; }
        if (b.z > box.z1 && b.vz > 0) { b.z = box.z1; b.vz = -Math.abs(b.vz) * 0.72; }
      }
      if (b.y > 0 || b.vy > 0) {
        b.vy -= 1500 * dt;
        b.y += b.vy * dt;
        if (b.y <= 0) {
          b.y = 0;
          b.vy = b.vy < -90 ? -b.vy * 0.42 : 0;
        }
      }
      let px = b.x;
      let pz = b.z;
      let gap = b.r * 0.55;
      for (let i = 0; i < b.tail.length; i++) {
        const p = b.tail[i];
        const dx = p.x - px;
        const dz = p.z - pz;
        const l = Math.hypot(dx, dz) || 1;
        if (l > gap) {
          const nx = dx / l;
          const nz = dz / l;
          const kink = Math.min(l - gap, gap) * 0.5 * Math.sin(i * 0.75);
          p.x = px + nx * gap - nz * kink;
          p.z = pz + nz * gap + nx * kink;
        }
        px = p.x;
        pz = p.z;
        gap = b.r * 0.24;
      }
    }

    function path(c, pts) {
      c.beginPath();
      c.moveTo(pts[0].x, pts[0].y);
      for (let i = 1; i < pts.length - 1; i++) {
        c.quadraticCurveTo(pts[i].x, pts[i].y, (pts[i].x + pts[i + 1].x) / 2, (pts[i].y + pts[i + 1].y) / 2);
      }
      const e = pts[pts.length - 1];
      c.lineTo(e.x, e.y);
    }

    const center = () => ({ x: b.x, y: b.z * SE - (b.y + b.r) * CE });

    function shadow(c) {
      if (!cfg.showShadow) return;
      const r = b.r;
      const x = b.x + r * 0.5 + b.y * 0.34;
      const y = b.z * SE + r * 0.1 + b.y * 0.08;
      c.fillStyle = 'rgba(0,0,0,.04)';
      for (let i = 0; i < 6; i++) {
        const q = r * (1.22 - i * 0.12);
        c.beginPath();
        c.ellipse(x, y, q, q * SE, 0, 0, TAU);
        c.fill();
      }
    }

    function draw(c) {
      const r = b.r;
      const o = center();
      c.save();
      c.lineCap = c.lineJoin = 'round';
      shadow(c);
      const pts = [{ x: b.x, y: b.z * SE - 2 }].concat(b.tail.map((p) => ({ x: p.x, y: p.z * SE - 1.5 })));
      if (cfg.showOutline) {
        path(c, pts);
        c.strokeStyle = '#F6F6F3';
        c.lineWidth = r * 0.135 + 5;
        c.stroke();
        c.beginPath();
        c.arc(o.x, o.y, r + 3.4, 0, TAU);
        c.fillStyle = '#F6F6F3';
        c.fill();
      }
      path(c, pts);
      c.strokeStyle = '#E9B53A';
      c.lineWidth = r * 0.135;
      c.stroke();
      c.beginPath();
      c.arc(o.x, o.y, r, 0, TAU);
      c.fillStyle = '#E9B53A';
      c.fill();
      c.clip();
      c.strokeStyle = '#B98717';
      c.lineWidth = Math.max(1.3, r * 0.085);
      c.beginPath();
      const m = b.m;
      for (const line of strands) {
        let on = false;
        for (const p of line) {
          const x = m[0] * p[0] + m[1] * p[1] + m[2] * p[2];
          const y = m[3] * p[0] + m[4] * p[1] + m[5] * p[2];
          const z = m[6] * p[0] + m[7] * p[1] + m[8] * p[2];
          if (z * CE + y * SE < 0) { on = false; continue; }
          const sx = o.x + x * r;
          const sy = o.y + (z * SE - y * CE) * r;
          if (on) c.lineTo(sx, sy); else c.moveTo(sx, sy);
          on = true;
        }
      }
      c.stroke();
      c.restore();
    }

    function box2() {
      let x0 = b.x - b.r * 1.6;
      let x1 = b.x + b.r * 2.2 + b.y * 0.4;
      let y0 = b.z * SE - (b.y + b.r * 2.2) * CE - 10;
      let y1 = b.z * SE + b.r * 1.5;
      for (const p of b.tail) {
        x0 = Math.min(x0, p.x);
        x1 = Math.max(x1, p.x);
        y0 = Math.min(y0, p.z * SE);
        y1 = Math.max(y1, p.z * SE);
      }
      return [x0 - 10, y0 - 10, x1 + 10, y1 + 10];
    }

    // Drop the yarn calmly right beside a point (e.g. next to the cursor at start-up), so it never
    // spawns at 72% of a huge multi-monitor canvas — i.e. off on the far-right screen.
    function placeNear(x, y) {
      b.x = clamp(x + 150 * (b.r / 16), box.x0, box.x1);
      b.z = clamp((y + 40) / SE, box.z0, box.z1);
      b.y = 0;
      b.vx = b.vz = b.vy = 0;
      b.tail = [];
      for (let i = 0; i < 15; i++) {
        b.tail.push({
          x: b.x + b.r * 0.2 + i * b.r * 0.2,
          z: b.z + b.r * 0.5 + Math.sin(i * 0.62) * b.r * 0.42,
        });
      }
    }

    return { b, box, bounds, toss, push, step, carry, center, draw, box2, placeNear };
  })();

  // ------------------------------------------------------------------ Sound Engine (from cat-cursor CatSounds)
  const sound = (() => {
    const buf = {};
    const loops = {};
    const last = {};
    let audioCtx = null;
    let out = null;
    let sleepAt = -1e9;
    let fall = null;
    let turn = 0;

    function init() {
      if (!cfg.sound) return;
      if (!audioCtx) {
        const A = window.AudioContext || window.webkitAudioContext;
        if (!A) return;
        audioCtx = new A();
        out = audioCtx.createGain();
        out.gain.value = cfg.soundVolume;
        out.connect(audioCtx.destination);
        for (const n in CatSounds) {
          if (typeof CatSounds[n] === 'string') {
            const s = atob(CatSounds[n]);
            const bytes = new Uint8Array(s.length);
            for (let i = 0; i < s.length; i++) bytes[i] = s.charCodeAt(i);
            audioCtx.decodeAudioData(bytes.buffer, (decoded) => { buf[n] = decoded; }, () => {});
          }
        }
      }
      if (out) out.gain.value = cfg.soundVolume;
      if (audioCtx.state !== 'running') {
        const p = audioCtx.resume();
        if (p) p.catch(() => {});
      }
    }

    const ready = (n) => cfg.sound && audioCtx && audioCtx.state === 'running' && buf[n];
    const voice = () => (CatRig.coat === 'orange' ? 0.88 : CatRig.coat === 'white' ? 1.12 : 1.04);

    function node(n, rate, gain) {
      const s = audioCtx.createBufferSource();
      const g = audioCtx.createGain();
      s.buffer = buf[n];
      s.playbackRate.value = rate;
      g.gain.value = gain;
      s.connect(g);
      g.connect(out);
      return { s, g };
    }

    function play(n, o) {
      o = o || {};
      if (!ready(n)) return null;
      const t = audioCtx.currentTime;
      const k = o.group || n;
      if (t - (last[k] == null ? -9 : last[k]) < (o.gap || 0.04)) return null;
      last[k] = t;
      const vary = o.vary == null ? 0.1 : o.vary;
      const v = node(n, (o.rate || 1) * (1 + (Math.random() - 0.5) * vary), o.gain || 1);
      v.s.start();
      return v;
    }

    function loop(n, want, o) {
      o = o || {};
      const L = loops[n];
      if (want && !L) {
        if (!ready(n)) return;
        const v = node(n, o.rate || 1, 0);
        const [a, len] = CatSounds.loops[n];
        const t = audioCtx.currentTime;
        v.s.loop = true;
        v.s.loopStart = a;
        v.s.loopEnd = a + len;
        v.g.gain.setValueAtTime(0.0001, t);
        v.g.gain.linearRampToValueAtTime(o.gain || 1, t + (o.fade || 0.2));
        v.s.start(t, a);
        loops[n] = v;
      } else if (!want && L) {
        const t = audioCtx.currentTime;
        L.g.gain.cancelScheduledValues(t);
        L.g.gain.setTargetAtTime(0, t, (o.out || 0.2) / 3);
        try { L.s.stop(t + (o.out || 0.2) * 2); } catch (_) {}
        delete loops[n];
      }
    }

    function hush() {
      for (const n in loops) loop(n, false, { out: 0.05 });
      if (fall) {
        try { fall.s.stop(); } catch (_) {}
        fall = null;
      }
    }

    function meow(loud) {
      init();
      const n = loud > 0.5
        ? 'meow' + (1 + (turn = (turn + 1 + Math.floor(Math.random() * 2)) % 4))
        : 'mew' + (1 + Math.floor(Math.random() * 2));
      play(n, { rate: voice(), gap: loud > 0.5 ? 0.7 : 0.35, group: 'meow' });
    }

    function paw(side) {
      init();
      play(side === 'both' ? 'pats' : 'pat', { vary: 0.16 });
    }

    function change(s, prev) {
      init();
      if (s === 'stretch') play('rub');
      else if (prev === 'stretch' && s !== 'spinFall') play('drop');
      if (s === 'spinFall') fall = play('fall', { vary: 0 });
      else if (prev === 'spinFall') fall = null;
      if (s === 'sleep') sleepAt = performance.now();
    }

    function frame(s) {
      if (!audioCtx || !cfg.sound) {
        hush();
        return;
      }
      if (out) out.gain.value = cfg.soundVolume;
      loop('purr', s === 'purr360', { rate: voice(), fade: 0.35, out: 0.6 });
      loop('roll', s === 'roll', { fade: 0.08, out: 0.12 });
      loop('sleep', s === 'sleep' && performance.now() - sleepAt < 14000, { rate: voice(), fade: 1.2, out: 1.6 });
    }

    return { init, hush, meow, paw, change, frame };
  })();

  const ripples = [];
  cat.on('hit', ({ side, x, y }) => {
    sound.paw(side);
    if (cfg.clickRipples) {
      ripples.push({ x, y, t: 0, s: side === 'both' ? cfg.scale * 1.35 : cfg.scale });
    }
    if (!cfg.yarnEnabled) return;
    const s = cfg.scale;
    const b = yarn.b;
    const yaw = frameCat ? frameCat.pose.root.yaw : HERO;
    const dx = b.x - x;
    const dz = b.z - y / SE;
    const d = Math.hypot(dx, dz);
    if (d > b.r + 34 * s) return;
    const turn = side === 'both' ? 0 : side === 'left' ? -0.22 : 0.22;
    const a = yaw + turn;
    const k = d > 4 ? 0.45 / d : 0;
    let vx = Math.sin(a) + dx * k;
    let vz = Math.cos(a) + dz * k;
    const l = Math.hypot(vx, vz) || 1;
    const power = (780 + 160 * s) * (side === 'both' ? 1.4 : 1);
    b.vx *= 0.2;
    b.vz *= 0.2;
    yarn.push((vx / l) * power, (vz / l) * power, 220);
  });
  cat.on('meow', (e) => sound.meow(e.loud));
  cat.on('state', (e) => sound.change(e.state, e.prev));

  function bumpYarn(c, dt) {
    if (!cfg.yarnEnabled) return;
    const s = c.scale;
    const b = yarn.b;
    const yaw = c.pose.root.yaw;
    const z = c.y / SE;
    const cx = c.x + Math.sin(yaw) * 6 * s;
    const cz = z + Math.cos(yaw) * 6 * s;
    const vx = lastCatPos ? (c.x - lastCatPos.x) / dt : 0;
    const vz = lastCatPos ? (z - lastCatPos.z) / dt : 0;
    lastCatPos = { x: c.x, z };
    if (b.y > b.r * 1.5) return;
    const dx = b.x - cx;
    const dz = b.z - cz;
    const d = Math.hypot(dx, dz) || 1;
    const gap = 13 * s + b.r;
    if (d >= gap) return;
    const nx = dx / d;
    const nz = dz / d;
    const inward = (vx - b.vx) * nx + (vz - b.vz) * nz;
    b.x += nx * (gap - d);
    b.z += nz * (gap - d);
    if (inward > 0) {
      yarn.push(nx * inward * 1.15, nz * inward * 1.15, inward > 480 ? 95 : 0);
    }
  }

  // ------------------------------------------------------------------ Yarn Grab (Alt + Left Drag) & Demo
  let heldYarn = null; // { t, isDemo }
  let yarnUnder = false;
  let demo = null;

  function nearYarn(x, y) {
    if (!cfg.yarnEnabled) return false;
    const o = yarn.center();
    const b = yarn.b;
    const d = Math.hypot(x - o.x, y - o.y);
    if (Math.hypot(b.vx, b.vz) > 25 && d < b.r + 120) return true;
    return d < b.r + 22 || b.tail.some((p) => Math.hypot(x - p.x, y - p.z * SE) < 14);
  }

  function startYarnDemo() {
    if (!cfg.yarnEnabled) {
      cfg.yarnEnabled = true;
      yarn.bounds(0, W, 32, H - 48, cfg.scale, true);
    }
    if (demo || heldYarn) return;
    const o = yarn.center();
    const dir = o.x > W * 0.5 ? -1 : 1;
    demo = {
      t: 0,
      wait: 0,
      x: o.x,
      y: o.y,
      dir,
      w: Math.min(340, W * 0.4),
      h: Math.min(130, H * 0.25),
    };
    cat.pointerMove(o.x, o.y, performance.now());
  }

  function endYarnDemo() {
    if (!demo) return;
    demo = null;
    if (heldYarn && heldYarn.isDemo) {
      heldYarn = null;
      cat.drop();
      yarn.b.vx = yarn.b.vz = 0;
    }
  }

  function stepYarnDemo(c, dt) {
    const d = demo;
    const o = yarn.center();
    if (!heldYarn) {
      d.wait += dt;
      d.x = o.x;
      d.y = o.y;
      cat.pointerMove(o.x, o.y, performance.now());
      if (c.away > 42 && d.wait < 2.6) return;
      if (!cat.grab({ height: (yarn.b.r * 1.45) / cfg.scale, dy: yarn.b.r * CE })) {
        endYarnDemo();
        return;
      }
      heldYarn = { t: 0, isDemo: true };
    }
    d.t += dt;
    const u = clamp((d.t - 0.35) / 2.9, 0, 1);
    const a = (u * u * (3 - 2 * u)) * TAU;
    const tx = clamp(d.x + d.dir * d.w * (1 - Math.cos(a)) / 2, 60, W - 60);
    const ty = clamp(d.y - d.h * (1 - Math.cos(a)) / 2 - d.h * 0.35 * Math.sin(a), 80, H - 80);
    cat.pointerMove(tx, ty, performance.now());
    if (d.t > 3.6) endYarnDemo();
  }

  // ------------------------------------------------------------------ Autonomous Free-Roam Brain
  const roam = {
    nextAt: 0,
    targetX: W * 0.5,
    targetY: H * 0.55,
    chasingYarn: false,
    // Roam never hands the controller a far target at once: a gap > 150px is a "jump", which the
    // controller covers in a 0.3s dash (it looked like teleporting). Instead the target glides there.
    goal: null, // { x, y, speed } in CSS px, px/s
    cur: null,  // where the glided target is now
  };
  // Roam paces (px/s at 100% size). Each move starts at a random pace and may change pace on the way,
  // so the cat mixes walking and trotting. Both sit well clear of the controller's walk/run threshold
  // (in between, the gait flickers): 110 always walks, 300 always trots.
  const ROAM_WALK = 110, ROAM_TROT = 300, ROAM_TROT_CHANCE = 0.4;
  const roamPace = () => (Math.random() < ROAM_TROT_CHANCE ? ROAM_TROT : ROAM_WALK);
  const ROAM_SMOOTHNESS = 3; // action/gait changes blend this many times slower than in follow mode
  const ROAM_NAP_MS = 15000; // a roam nap lasts at least this long
  const ROAM_WAKE_STRETCH_MS = [1500, 5000]; // waking from a nap: always a stretch first, this long

  // Start gliding the roam target from the cat's current hotspot towards (x, y).
  function roamTo(x, y, speed) {
    const h = frameCat && frameCat.hotspot;
    roam.cur = h ? { x: h.x, y: h.y } : { x, y };
    roam.goal = { x, y, speed: speed * cfg.scale, paceAt: performance.now() + 1500 + Math.random() * 2500 };
    return Math.hypot(x - roam.cur.x, y - roam.cur.y) / roam.goal.speed * 1000; // ms to arrive
  }

  function glideRoam(dt, nowMs) {
    if (!roam.goal || !roam.cur) return;
    // Leash: wait while the cat is busy (purr spin, waking up) instead of letting the target run off;
    // a target far ahead when the clip ends makes the controller dash to it.
    if (frameCat && frameCat.away > 40 * cfg.scale) return;
    if (nowMs > roam.goal.paceAt) { // now and then, speed up into a trot or slow back to a walk
      roam.goal.speed = roamPace() * cfg.scale;
      roam.goal.paceAt = nowMs + 1500 + Math.random() * 2500;
    }
    const dx = roam.goal.x - roam.cur.x, dy = roam.goal.y - roam.cur.y, d = Math.hypot(dx, dy);
    const step = roam.goal.speed * dt;
    if (d <= step) { roam.cur.x = roam.goal.x; roam.cur.y = roam.goal.y; }
    else { roam.cur.x += (dx / d) * step; roam.cur.y += (dy / d) * step; }
    cat.pointerMove(roam.cur.x, roam.cur.y, nowMs);
  }

  // ------------------------------------------------------------------ Fetch: trot over to the yarn on a click
  // A click on the yarn far from the cat used to move the cat's target straight to the ball, a pointer jump
  // the controller covers with a 0.3s dash. Now the cat drops what it is doing and trots there first.
  const FETCH_NEAR = 40; // px at 100% size: closer than this, the cat reacts on the spot
  let fetch = null;      // { cur, speed, then: 'grab' | 'swat' | 'none' }

  function catIsFar(x, y) {
    const h = frameCat && frameCat.hotspot;
    return !h || Math.hypot(x - h.x, y - h.y) > FETCH_NEAR * cfg.scale;
  }

  function startFetch(then) {
    cat.cancel();
    roam.goal = null; roam.napping = false; roam.chasingYarn = false;
    const h = (frameCat && frameCat.hotspot) || yarn.center();
    fetch = { cur: { x: h.x, y: h.y }, speed: ROAM_TROT * cfg.scale, then };
  }

  function stepFetch(dt, nowMs) {
    if (!fetch) return;
    const o = yarn.center(), f = fetch;
    if (!frameCat || frameCat.away <= 40 * cfg.scale) { // leash: never run off ahead of the cat
      const dx = o.x - f.cur.x, dy = o.y - f.cur.y, d = Math.hypot(dx, dy), s = f.speed * dt;
      if (d <= s) { f.cur.x = o.x; f.cur.y = o.y; } else { f.cur.x += (dx / d) * s; f.cur.y += (dy / d) * s; }
    }
    cat.pointerMove(f.cur.x, f.cur.y, nowMs);
    const arrived = Math.hypot(o.x - f.cur.x, o.y - f.cur.y) < 12 * cfg.scale && frameCat && frameCat.away < 36;
    if (!arrived) return;
    fetch = null;
    roam.nextAt = nowMs + 1500 + Math.random() * 1500;
    if (f.then === 'grab' && heldYarn && heldYarn.fetching) {
      const grabbed = cat.grab({ height: (yarn.b.r * 1.45) / cfg.scale, dy: yarn.b.r * CE });
      heldYarn.fetching = false; heldYarn.freeCarry = !grabbed; heldYarn.t = 0;
    } else if (f.then === 'swat' && cfg.mode !== 'sleep') {
      cat.press(Math.random() < 0.5 ? 'left' : 'right', f.cur.x, f.cur.y, nowMs);
    }
  }

  function stepRoam(nowMs, dt) {
    if (demo || heldYarn || fetch) { roam.goal = null; return; }
    if (nowMs < roam.nextAt) {
      if (roam.chasingYarn && cfg.yarnEnabled) {
        const o = yarn.center();
        if (!roam.goal) roamTo(o.x, o.y, roamPace());
        roam.goal.x = o.x; roam.goal.y = o.y;
        // Swat only once the glided target has reached the ball: pressing at the ball while the target
        // is still on the way is a > 150px pointer jump, which the controller covers with a dash.
        const arrived = roam.cur && Math.hypot(o.x - roam.cur.x, o.y - roam.cur.y) < 12 * cfg.scale;
        if (arrived && frameCat && frameCat.away < 36) {
          cat.press(Math.random() < 0.5 ? 'left' : 'right', roam.cur.x, roam.cur.y, nowMs);
          roam.chasingYarn = false;
          roam.goal = null;
          roam.nextAt = nowMs + 1400 + Math.random() * 1800;
        }
      }
      glideRoam(dt, nowMs);
      return;
    }

    if (roam.napping) {
      // Waking up: always a good stretch (random length) before anything else.
      roam.napping = false;
      const [lo, hi] = ROAM_WAKE_STRETCH_MS, ms = lo + Math.random() * (hi - lo);
      cat.trigger('stretch', { ms });
      roam.nextAt = nowMs + ms + 400;
      return;
    }

    const roll = Math.random();
    if (cfg.yarnEnabled && roll < 0.32) {
      // Chase and swat the yarn ball!
      roam.chasingYarn = true;
      const o = yarn.center();
      roam.nextAt = nowMs + roamTo(o.x, o.y, roamPace()) + 2800 + Math.random() * 2000;
    } else if (roll < 0.44) {
      // Rest / nap for a bit
      roam.chasingYarn = false;
      roam.goal = null;
      roam.napping = true;
      cat.trigger('lieDown');
      roam.nextAt = nowMs + ROAM_NAP_MS + Math.random() * 10000;
    } else if (roll < 0.52) {
      // Visit near the user's real cursor
      roam.chasingYarn = false;
      const ox = (Math.random() - 0.5) * 140;
      const oy = (Math.random() - 0.5) * 100;
      roam.targetX = clamp(pointer.x + ox, 80, W - 80);
      roam.targetY = clamp(pointer.y + oy, 100, H - 90);
      roam.nextAt = nowMs + roamTo(roam.targetX, roam.targetY, roamPace()) + 2600 + Math.random() * 2400;
    } else if (roll < 0.58) {
      // Stretch or purr happily
      roam.chasingYarn = false;
      roam.goal = null;
      cat.trigger(Math.random() < 0.5 ? 'stretch' : 'purr360');
      roam.nextAt = nowMs + 2600 + Math.random() * 1800;
    } else {
      // Stroll to a new random spot on the desktop
      roam.chasingYarn = false;
      const padX = Math.min(140, W * 0.12);
      const padTop = Math.min(130, H * 0.14);
      const padBot = Math.min(100, H * 0.12);
      // A stroll: a few hundred px from where the cat is, not anywhere on a (possibly huge) desktop.
      const h = (frameCat && frameCat.hotspot) || { x: W * 0.5, y: H * 0.55 };
      const ang = Math.random() * TAU, dist = (220 + Math.random() * 480) * cfg.scale;
      roam.targetX = clamp(h.x + Math.cos(ang) * dist, padX, Math.max(padX, W - padX));
      roam.targetY = clamp(h.y + Math.sin(ang) * dist * 0.6, padTop, Math.max(padTop, H - padBot));
      roam.nextAt = nowMs + roamTo(roam.targetX, roam.targetY, roamPace()) + 2500 + Math.random() * 3500;
    }
  }

  // ------------------------------------------------------------------ Coordinate Mapping (Physical -> CSS px)
  function toLocal(physX, physY) {
    const sw = Math.max(1, screenMap.width);
    const sh = Math.max(1, screenMap.height);
    const lx = ((physX - screenMap.left) / sw) * W;
    const ly = ((physY - screenMap.top) / sh) * H;
    return { x: clamp(lx, 0, W), y: clamp(ly, 0, H) };
  }

  function applyOffset(lx, ly) {
    if (!cfg.cursorOffset || heldYarn) return { x: lx, y: ly };
    // Keep the cat slightly beside the cursor tip so it never blocks text editing
    const ox = lx + cfg.cursorOffset * cfg.scale;
    const oy = ly + cfg.cursorOffset * 0.55 * cfg.scale;
    return {
      x: clamp(ox, 16, W - 16),
      y: clamp(oy, 24, H - 16),
    };
  }

  // ------------------------------------------------------------------ Dirty-Rect Render Loop
  function catBox(c) {
    const s = c.scale;
    return [c.x - 130 * s, c.y - 180 * s, c.x + 130 * s, c.y + 88 * s];
  }

  function wipe() {
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
    ctx.clearRect(0, 0, W, H);
    dirty = [];
  }

  function drawRipple(r) {
    const u = r.t / 0.48;
    const e = 1 - Math.pow(1 - u, 3);
    const q = r.s * (8 + 30 * e);
    ctx.beginPath();
    ctx.ellipse(r.x, r.y, q, q * SE, 0, 0, TAU);
    ctx.fillStyle = `rgba(0,0,0,${0.06 * (1 - u)})`;
    ctx.fill();
    ctx.lineWidth = 2.2 * (1 - u) + 0.5;
    ctx.strokeStyle = `rgba(246,246,243,${0.85 * (1 - u)})`;
    ctx.stroke();
    dirty.push([r.x - q - 4, r.y - q - 4, r.x + q + 4, r.y + q + 4]);
  }

  let lastSentYarn = { x: -9999, y: -9999, r: -1 };
  function syncYarnHitbox(force) {
    if (!window.petAPI || !window.petAPI.updateYarnHitbox) return;
    if (!cfg.visible || !cfg.yarnEnabled) {
      if (force || lastSentYarn.r !== 0) {
        lastSentYarn = { x: 0, y: 0, r: 0 };
        window.petAPI.updateYarnHitbox(0, 0, 0);
      }
      return;
    }
    const o = yarn.center();
    const r = Math.round(yarn.b.r + 12);
    const ox = Math.round(o.x);
    const oy = Math.round(o.y);
    if (force || Math.abs(ox - lastSentYarn.x) >= 2 || Math.abs(oy - lastSentYarn.y) >= 2 || Math.abs(r - lastSentYarn.r) >= 2) {
      lastSentYarn = { x: ox, y: oy, r };
      window.petAPI.updateYarnHitbox(ox, oy, r);
    }
  }

  let prevTs = 0;
  function tick(ts) {
    requestAnimationFrame(tick);
    const dt = Math.min((ts - (prevTs || ts - 16)) / 1000, 0.05);
    prevTs = ts;
    if (dt <= 0) return;

    wipe();

    if (!cfg.visible) {
      sound.frame('');
      syncYarnHitbox(false);
      return;
    }

    const nowMs = performance.now();
    if (loadLeft > 0) {
      loadLeft = Math.max(0, loadLeft - dt);
      if (!loadLeft) cat.setLoading(false);
    }

    stepFetch(dt, nowMs);
    if (cfg.mode === 'roam') {
      stepRoam(nowMs, dt);
    }

    const c = (frameCat = cat.update(dt, nowMs));
    sound.frame(state);

    if (demo) stepYarnDemo(c, dt);

    if (cfg.yarnEnabled) {
      const b = yarn.b;
      if (heldYarn) {
        heldYarn.t += dt;
        if (heldYarn.freeCarry) {
          const tx = clamp(pointer.x, yarn.box.x0, yarn.box.x1);
          const ty = clamp(pointer.y + b.r * CE, yarn.box.z0 * SE, yarn.box.z1 * SE);
          const k = 1 - Math.exp(-dt / 0.025);
          yarn.carry(b.x + (tx - b.x) * k, b.z + (ty / SE - b.z) * k, dt);
          lastCatPos = null;
        } else {
          const g = c.grip ? c.grip.g : 0;
          const hx = c.hotspot.x;
          const hy = c.hotspot.y + b.r * CE;
          const k = Math.max(1 - Math.exp(-dt / 0.035), Math.min(1, heldYarn.t / 0.3));
          const yaw = c.pose.root.yaw;
          const gx = c.grip ? c.grip.x + Math.sin(yaw) * b.r * 0.85 : 0;
          const gy = c.grip ? c.grip.y + Math.cos(yaw) * b.r * 0.85 * SE : 0;
          const tx = hx + (gx - hx) * g;
          const ty = hy + (gy - hy) * g;
          yarn.carry(b.x + (tx - b.x) * k, b.z + (ty / SE - b.z) * k, dt);
          lastCatPos = null;
        }
      } else {
        bumpYarn(c, dt);
      }

      yarnUnder =
        (!!heldYarn && !!c.grip) ||
        (yarnUnder && !!c.grip) ||
        (yarnUnder && Math.hypot(b.x - c.x, b.z - c.y / SE) < 30 * c.scale + b.r);

      yarn.step(dt, !!heldYarn);
    }

    syncYarnHitbox(false);

    for (let i = ripples.length; i--;) {
      ripples[i].t += dt;
      if (ripples[i].t >= 0.48) ripples.splice(i, 1);
      else drawRipple(ripples[i]);
    }

    const yarnFront = cfg.yarnEnabled && !yarnUnder && yarn.b.z * SE > c.y;
    if (cfg.yarnEnabled && !yarnFront) yarn.draw(ctx);

    if (vrmActive()) {
      window.VrmPet.frame({
        dt,
        x: c.x,
        y: c.y,
        scale: cfg.scale,
        lookX: pointer.x,
        lookY: pointer.y,
      });
    } else {
      CatRig.draw(ctx, c.pose, {
        x: c.x,
        y: c.y,
        scale: c.scale,
        outline: cfg.showOutline,
        shadow: cfg.showShadow,
        debug: cfg.showBones,
        view: [0, 0, W, H],
      });
    }

    if (cfg.yarnEnabled && yarnFront) yarn.draw(ctx);

    dirty.push(catBox(c));
    if (cfg.yarnEnabled) dirty.push(yarn.box2());
  }

  // ------------------------------------------------------------------ Resize
  function onResize() {
    W = Math.max(1, window.innerWidth);
    H = Math.max(1, window.innerHeight);
    ctx = fit(canvas, W, H);
    ctx.clearRect(0, 0, W, H);
    dirty = [];
    cat.setBounds(W, H);
    yarn.bounds(0, W, 32, H - 48, cfg.scale, false);
    lastCatPos = null;
  }
  window.addEventListener('resize', onResize);

  // ------------------------------------------------------------------ Host Bridge (Fast String + JSON)
  function applyConfig(next, silent) {
    if (!next) return;
    if (next.coat && CatRig.COATS[next.coat]) {
      cfg.coat = next.coat;
      CatRig.coat = next.coat;
    }
    if (typeof next.scale === 'number' && next.scale > 0.2) {
      cfg.scale = next.scale;
      cat.setScale(cfg.scale);
      yarn.bounds(0, W, 32, H - 48, cfg.scale, false);
    }
    if (typeof next.sound === 'boolean') {
      cfg.sound = next.sound;
      if (cfg.sound) sound.init(); else sound.hush();
    }
    if (typeof next.soundVolume === 'number') {
      cfg.soundVolume = clamp(next.soundVolume, 0, 1);
    }
    if (typeof next.yarnEnabled === 'boolean') {
      const was = cfg.yarnEnabled;
      cfg.yarnEnabled = next.yarnEnabled;
      if (!was && cfg.yarnEnabled) yarn.bounds(0, W, 32, H - 48, cfg.scale, true);
      if (!cfg.yarnEnabled) {
        endYarnDemo();
        if (heldYarn) { heldYarn = null; cat.drop(); }
      }
    }
    if (typeof next.mode === 'string' && ['follow', 'roam', 'sleep'].includes(next.mode)) {
      const prevMode = cfg.mode;
      cfg.mode = next.mode;
      // Roam decides when the cat naps; the controller must not doze off between strolls on its own.
      cat.setAutoSleep(cfg.mode !== 'roam');
      // Roam: ease from one action into the next instead of snapping (follow mode stays quick to react).
      cat.setSmoothness(cfg.mode === 'roam' ? ROAM_SMOOTHNESS : 1);
      if (leftDrag) { if (leftDrag.active) cat.drop(); leftDrag = null; }
      if (cfg.mode === 'sleep') {
        endYarnDemo();
        fetch = null;
        cat.trigger('lieDown');
      } else if (cfg.mode === 'roam') {
        roam.nextAt = performance.now() + 200;
        roam.goal = null;
        roam.napping = false;
      } else if (prevMode === 'sleep') {
        cat.pointerMove(pointer.x, pointer.y, performance.now());
      }
    }
    if (typeof next.reactClicks === 'boolean') cfg.reactClicks = next.reactClicks;
    if (typeof next.reactScroll === 'boolean') cfg.reactScroll = next.reactScroll;
    if (typeof next.reactShake === 'boolean') cfg.reactShake = next.reactShake;
    if (typeof next.clickRipples === 'boolean') cfg.clickRipples = next.clickRipples;
    if (typeof next.showOutline === 'boolean') cfg.showOutline = next.showOutline;
    if (typeof next.showShadow === 'boolean') cfg.showShadow = next.showShadow;
    if (typeof next.showBones === 'boolean') cfg.showBones = next.showBones;
    if (typeof next.visible === 'boolean') {
      cfg.visible = next.visible;
      if (!cfg.visible) {
        if (leftDrag) { if (leftDrag.active) cat.drop(); leftDrag = null; }
        ctx.clearRect(0, 0, W, H);
        dirty = [];
      }
    }
    if (typeof next.cursorOffset === 'number') cfg.cursorOffset = clamp(next.cursorOffset, 0, 80);
    vlog('applyConfig petKind=' + next.petKind + ' vrmModel=' + next.vrmModel);
    if (typeof next.petKind === 'string' || typeof next.vrmModel === 'string') {
      if (typeof next.petKind === 'string' && (next.petKind === 'cat' || next.petKind === 'vrm')) cfg.petKind = next.petKind;
      if (typeof next.vrmModel === 'string') cfg.vrmModel = next.vrmModel;
      syncVrm();
    }
    if (window.VrmPet && typeof next.visible === 'boolean') window.VrmPet.show(cfg.visible && cfg.petKind === 'vrm');

    if (!silent && next.toast) showToast(next.toast);
  }

  function handleAction(action, payload) {
    sound.init();
    const nowMs = performance.now();
    switch (action) {
      case 'meow':
        cat.meow(payload && payload.loud != null ? payload.loud : 1);
        break;
      case 'purr':
        cat.trigger('purr360');
        break;
      case 'spinFall':
        cat.trigger('spinFall');
        break;
      case 'stretch':
        cat.trigger('stretch');
        break;
      case 'roll':
        cat.trigger('roll');
        break;
      case 'sleep':
        cat.trigger('lieDown');
        break;
      case 'pawBoth':
        cat.trigger('pawBoth');
        break;
      case 'loading':
        loadLeft = loadLeft > 0 ? 0 : 5;
        cat.setLoading(loadLeft > 0);
        showToast(loadLeft > 0 ? 'Loading...' : 'Done loading!');
        break;
      case 'tossYarn':
        cfg.yarnEnabled = true;
        yarn.bounds(0, W, 32, H - 48, cfg.scale, false);
        yarn.toss(pointer.x, pointer.y);
        showToast('New yarn ball!');
        break;
      case 'demoYarn':
        startYarnDemo();
        showToast('The cat is hugging the yarn!');
        break;
      case 'toast':
        showToast(payload && payload.text);
        break;
    }
  }

  let leftDrag = null; // { x0, y0, active } — web-style long stretch & paws-on-drag when dragging files/windows!

  // Fast string protocol from C# for high-frequency mouse/wheel events:
  // "m:<physX>,<physY>"
  // "d:<btn>,<physX>,<physY>,<alt>"  (btn: 0=left,1=right,2=middle)
  // "u:<btn>,<physX>,<physY>"
  // "w:<dx>,<dy>"
  // "v:<loud>"  (volume key)
  // "b:<left>,<top>,<width>,<height>" (physical monitor bounds)
  function onFastMessage(str) {
    const type = str.charAt(0);
    const parts = str.slice(2).split(',');
    const nowMs = performance.now();

    if (type === 'm') {
      const p = toLocal(+parts[0], +parts[1]);
      pointer.x = p.x;
      pointer.y = p.y;
      if (!pointer.seen && !heldYarn && !demo) {
        // First real cursor fix: bring the yarn to where the user actually is.
        yarn.placeNear(p.x, p.y);
        syncYarnHitbox(true);
      }
      pointer.seen = true;
      if (!cfg.visible) return;
      if (heldYarn && !heldYarn.isDemo) {
        if (!heldYarn.fetching) cat.pointerMove(p.x, p.y, nowMs);
        return;
      }
      if (fetch) return; // trotting to the yarn: let it get there
      if (cfg.mode === 'follow' && !demo) {
        if (leftDrag && cfg.reactClicks) {
          if (!leftDrag.active && Math.hypot(p.x - leftDrag.x0, p.y - leftDrag.y0) > 10) {
            leftDrag.active = true;
            cat.grab({ height: 18, dy: 0 });
          }
          if (leftDrag.active) {
            cat.pointerMove(p.x, p.y, nowMs);
            return;
          }
        }
        const dest = applyOffset(p.x, p.y);
        cat.pointerMove(dest.x, dest.y, nowMs);
      }
      return;
    }

    if (type === 'd') {
      const btn = +parts[0];
      const p = toLocal(+parts[1], +parts[2]);
      const hitFlag = +parts[3] || 0; // 1 = Alt held, 2 = direct hit on yarn ball (click swallowed by bridge)
      pointer.x = p.x;
      pointer.y = p.y;
      if (!cfg.visible) return;
      sound.init();

      // Direct Left Click on yarn ball (no Alt needed, click blocked from passing through) OR Alt+Click near yarn
      if (btn === 0 && cfg.yarnEnabled && (hitFlag === 2 || (hitFlag === 1 && nearYarn(p.x, p.y)))) {
        leftDrag = null;
        endYarnDemo();
        if (catIsFar(p.x, p.y)) {
          // The cursor carries the yarn while the cat trots over; it takes the yarn when it arrives.
          heldYarn = { t: 0, isDemo: false, freeCarry: true, fetching: true, t0: nowMs, x0: p.x, y0: p.y };
          startFetch('grab');
          return;
        }
        cat.cancel();
        cat.pointerMove(p.x, p.y, nowMs);
        const grabbedByCat = cat.grab({ height: (yarn.b.r * 1.45) / cfg.scale, dy: yarn.b.r * CE });
        heldYarn = { t: 0, isDemo: false, freeCarry: !grabbedByCat, t0: nowMs, x0: p.x, y0: p.y };
        return;
      }

      // Direct Right Click on yarn ball -> flick/toss it playfully without opening desktop context menu!
      if (btn === 1 && cfg.yarnEnabled && hitFlag === 2) {
        endYarnDemo();
        const ang = Math.random() * TAU;
        yarn.push(Math.cos(ang) * 520, Math.sin(ang) * 520, 240);
        if (cfg.mode !== 'sleep' && catIsFar(p.x, p.y)) { startFetch('swat'); return; }
        if (cfg.mode !== 'sleep') {
          cat.cancel();
          cat.pointerMove(p.x, p.y, nowMs);
          cat.press('right', p.x, p.y, nowMs);
        }
        return;
      }

      if (!cfg.reactClicks || cfg.mode === 'sleep') return;
      if (cfg.mode === 'follow') {
        if (btn === 0) {
          leftDrag = { x0: p.x, y0: p.y, active: false };
        }
        const dest = applyOffset(p.x, p.y);
        const side = btn === 1 ? 'right' : btn === 2 ? 'both' : 'left';
        cat.press(side, dest.x, dest.y, nowMs);
      }
      return;
    }

    if (type === 'u') {
      const btn = +parts[0];
      if (btn === 0) {
        if (leftDrag) {
          if (leftDrag.active) cat.drop();
          leftDrag = null;
        }
        if (heldYarn && !heldYarn.isDemo) {
          const wasFetching = !!heldYarn.fetching;
          if (wasFetching && fetch) fetch.then = 'none'; // let go before the cat got there
          const wasCatGrab = !heldYarn.freeCarry;
          const quickClick =
            heldYarn.t0 != null &&
            nowMs - heldYarn.t0 < 230 &&
            Math.hypot(pointer.x - heldYarn.x0, pointer.y - heldYarn.y0) < 8;
          heldYarn = null;
          if (wasCatGrab) cat.drop();
          const b = yarn.b;
          if (quickClick) {
            // Click (no hold) = paw-kick the yarn away from the cursor, like the original web toy.
            const o = yarn.center();
            let dx = o.x - pointer.x;
            let dy = o.y - pointer.y;
            const len = Math.hypot(dx, dy);
            if (len < 3) {
              const ang = Math.random() * TAU;
              dx = Math.cos(ang);
              dy = Math.sin(ang);
            } else {
              dx /= len;
              dy /= len;
            }
            const speed = 560 + Math.random() * 160;
            b.vx = 0;
            b.vz = 0;
            yarn.push(dx * speed, (dy * speed) / SE, 260);
            if (wasFetching && fetch) fetch.then = 'swat'; // still on its way: swat the ball when it gets there
            else if (cfg.mode !== 'sleep') cat.press('left', pointer.x, pointer.y, nowMs);
            sound.init();
          } else {
            const v = Math.hypot(b.vx, b.vz);
            const k = v < 60 ? 0 : Math.min(1, 1100 / v);
            b.vx *= k;
            b.vz *= k;
          }
        }
      }
      return;
    }

    if (type === 'w') {
      if (!cfg.visible || !cfg.reactScroll || cfg.mode === 'sleep') return;
      cat.scroll(+parts[0], +parts[1], nowMs);
      return;
    }

    if (type === 'v') {
      if (!cfg.visible) return;
      sound.init();
      cat.meow(+parts[0]);
      return;
    }

    if (type === 'b') {
      screenMap.left = +parts[0];
      screenMap.top = +parts[1];
      screenMap.width = Math.max(1, +parts[2]);
      screenMap.height = Math.max(1, +parts[3]);
      syncYarnHitbox(true);
      return;
    }
  }

  // Listen to Electron preload bridge OR WebView2 host messages
  if (window.petAPI) {
    window.petAPI.onFastMessage(onFastMessage);
    window.petAPI.onConfig((data) => applyConfig(data && data.config, !!(data && data.silent)));
    window.petAPI.onAction((data) => handleAction(data && data.action, data && data.payload));
  } else if (window.chrome && window.chrome.webview) {
    window.chrome.webview.addEventListener('message', (e) => {
      const data = e.data;
      if (typeof data === 'string') {
        onFastMessage(data);
        return;
      }
      if (data && typeof data === 'object') {
        if (data.type === 'config') applyConfig(data.config, !!data.silent);
        else if (data.type === 'action') handleAction(data.action, data.payload);
      }
    });
  }

  // Expose debug API
  window.DesktopPet = { cfg, cat, yarn, applyConfig, handleAction, onFastMessage };

  // Boot
  yarn.bounds(0, W, 32, H - 48, cfg.scale, true);
  sound.init();
  requestAnimationFrame(tick);

  if (window.petAPI) {
    window.petAPI.sendReady();
  } else if (window.chrome && window.chrome.webview) {
    window.chrome.webview.postMessage({ type: 'ready' });
  }
})();
