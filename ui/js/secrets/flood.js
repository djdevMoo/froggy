// The pond floods the window: springy water, diving frogs, fireflies.
// One canvas and one animation loop, both gone when the water has drained.
import { h } from '../api.js';
import { calm, croakSometimes, frogSvg, pick, rand } from './frogs.js';

const COLUMN = 12; // px between water points
const STEP = 1000 / 60;
const STAY = 17000;
const COLOURS = ['#7ccf5f', '#9be36f', '#4fa65a', '#3fc7c0', '#f5c84b', '#f58fb6'];
let running = false;

export async function flood() {
  if (running) return;
  running = true;
  const canvas = h('canvas', { class: 'flood', 'aria-hidden': 'true' });
  const ctx = canvas.getContext('2d');
  const sprites = await Promise.all(COLOURS.map(async (c) => {
    const i = new Image();
    i.src = `data:image/svg+xml,${encodeURIComponent(frogSvg(c))}`;
    await i.decode();
    return i;
  }));
  document.body.append(canvas);

  let W, H, n, up, speed, water, shine;
  function resize() {
    W = canvas.width = innerWidth;
    H = canvas.height = innerHeight;
    n = Math.ceil(W / COLUMN) + 2;
    up = new Float32Array(n); // height above the resting level
    speed = new Float32Array(n);
    water = ctx.createLinearGradient(0, H * 0.6, 0, H);
    water.addColorStop(0, 'rgba(38,140,112,.62)');
    water.addColorStop(1, 'rgba(6,38,44,.88)');
  }
  resize();
  shine = document.createElement('canvas');
  shine.width = shine.height = 32;
  const g = shine.getContext('2d');
  const glow = g.createRadialGradient(16, 16, 0, 16, 16, 16);
  glow.addColorStop(0, 'rgba(250,255,180,1)');
  glow.addColorStop(0.25, 'rgba(225,245,110,.7)');
  glow.addColorStop(1, 'rgba(190,230,80,0)');
  g.fillStyle = glow;
  g.fillRect(0, 0, 32, 32);

  const quiet = calm();
  const frogs = Array.from({ length: quiet ? 4 : 18 }, (_, i) => ({
    img: pick(sprites), r: rand(20, 40), x: rand(40, W - 40), y: rand(-160, -60), vx: rand(-1, 1), vy: 0, turn: 0, spin: rand(-0.08, 0.08),
    wait: 900 + i * rand(160, 330), floating: false, nextHop: 0,
  }));
  const pads = Array.from({ length: Math.round(W / 190) }, (_, i) => ({ x: (i + rand(0.2, 0.8)) * 190, r: rand(34, 62), drift: rand(-0.12, 0.12), hue: pick(['#2f7d4f', '#3c9159', '#256b45']) }));
  const lights = Array.from({ length: 26 }, () => ({ x: rand(0, W), y: rand(H * 0.1, H * 0.6), a: rand(0, 6.28), s: rand(8, 20), p: rand(0, 6.28) }));
  const drops = [];

  const born = performance.now();
  let draining = 0;
  let level = 0;
  const surface = (x) => {
    const i = Math.max(0, Math.min(n - 2, x / COLUMN)), k = Math.floor(i);
    return H - level - (up[k] + (up[k + 1] - up[k]) * (i - k));
  };
  const push = (x, force, reach = 2) => {
    const c = Math.round(x / COLUMN);
    for (let i = -reach; i <= reach; i++) if (speed[c + i] !== undefined) speed[c + i] += force * (1 - Math.abs(i) / (reach + 1));
  };
  function splash(f) {
    push(f.x, -Math.min(14, f.vy) * 0.9, 3);
    for (let i = 0; i < 9 && drops.length < 160; i++) drops.push({ x: f.x + rand(-12, 12), y: surface(f.x), vx: rand(-3.2, 3.2), vy: -rand(2, 7.5), r: rand(1.5, 4) });
    croakSometimes();
  }
  function leap(f, power = rand(7, 11)) {
    f.floating = false;
    f.vy = -power;
    f.vx = rand(-3.5, 3.5);
    f.spin = f.vx * 0.02;
    push(f.x, -4, 2);
  }

  function step(t) {
    const age = t - born;
    if (!draining && age > STAY) draining = t;
    const full = H * 0.36;
    if (draining) level -= Math.max(0.6, level * 0.018);
    else level += (full - level) * 0.022;

    for (let i = 0; i < n; i++) {
      // A slow swell underneath keeps the water alive.
      const swell = Math.sin(t / 900 + i * 0.16) * 3 + Math.sin(t / 530 + i * 0.07) * 2;
      speed[i] += (swell - up[i]) * 0.018 - speed[i] * 0.026;
    }
    for (let pass = 0; pass < 3; pass++) {
      for (let i = 1; i < n; i++) {
        const d = (up[i] - up[i - 1]) * 0.08;
        speed[i - 1] += d;
        speed[i] -= d;
      }
    }
    for (let i = 0; i < n; i++) up[i] += speed[i];

    for (const f of frogs) {
      if (age < f.wait) continue;
      const top = surface(f.x);
      if (f.floating) {
        const slope = Math.atan2(surface(f.x + 14) - surface(f.x - 14), 28);
        f.y += (top - f.r * 0.25 - f.y) * 0.3;
        f.turn += (slope - f.turn) * 0.15;
        f.x += slope * 1.6;
        for (const o of frogs) { // make room for each other
          const gap = f.x - o.x;
          if (o !== f && o.floating && Math.abs(gap) < (f.r + o.r) * 0.9) f.x += gap < 0 ? -0.5 : 0.5;
        }
        if (f.x < 30 || f.x > W - 30) f.x = Math.max(30, Math.min(W - 30, f.x));
        if (t > f.nextHop && !draining && !quiet) leap(f);
      } else {
        f.vy += 0.34;
        f.x += f.vx;
        f.y += f.vy;
        f.turn += f.spin;
        if (f.x < f.r || f.x > W - f.r) { f.vx *= -1; f.x = Math.max(f.r, Math.min(W - f.r, f.x)); }
        if (f.vy > 0 && f.y > top) {
          splash(f);
          f.floating = true;
          f.turn = Math.atan2(Math.sin(f.turn), Math.cos(f.turn));
          f.nextHop = t + rand(1800, 6000);
        }
      }
    }
    for (let i = drops.length - 1; i >= 0; i--) {
      const d = drops[i];
      d.vy += 0.3;
      d.x += d.vx;
      d.y += d.vy;
      if (d.vy > 0 && d.y > surface(d.x)) { push(d.x, -0.5, 0); drops.splice(i, 1); }
    }
    for (const p of pads) { p.x += p.drift; if (p.x < -70) p.x = W + 70; if (p.x > W + 70) p.x = -70; }
    for (const l of lights) { l.a += rand(-0.14, 0.14); l.x += Math.cos(l.a) * 0.7; l.y += Math.sin(l.a) * 0.5; if (l.y < H * 0.06 || l.y > H * 0.62) l.a = -l.a; }
  }

  function draw(t) {
    ctx.clearRect(0, 0, W, H);
    const tide = Math.min(1, level / (H * 0.36));
    ctx.fillStyle = `rgba(4,16,22,${0.46 * tide})`; // night falls with the water
    ctx.fillRect(0, 0, W, H);
    for (const f of frogs) {
      if (t - born < f.wait) continue;
      ctx.save();
      ctx.translate(f.x, f.y);
      ctx.rotate(f.turn);
      const squash = f.floating ? 1 : Math.max(0.85, Math.min(1.15, 1 + Math.abs(f.vy) * 0.012));
      ctx.drawImage(f.img, -f.r / squash, -f.r * 0.84 * squash, (f.r * 2) / squash, f.r * 1.68 * squash);
      ctx.restore();
    }
    ctx.beginPath();
    ctx.moveTo(0, H);
    for (let i = 0; i < n; i++) ctx.lineTo(i * COLUMN, H - level - up[i]);
    ctx.lineTo(W + COLUMN, H);
    ctx.fillStyle = water;
    ctx.fill();
    ctx.beginPath();
    for (let i = 0; i < n; i++) ctx.lineTo(i * COLUMN, H - level - up[i]);
    ctx.strokeStyle = 'rgba(200,255,224,.65)';
    ctx.lineWidth = 2.5;
    ctx.stroke();
    if (level > 8) {
      for (const p of pads) {
        ctx.save();
        ctx.translate(p.x, surface(p.x) + 3);
        ctx.rotate(Math.max(-0.3, Math.min(0.3, Math.atan2(surface(p.x + 40) - surface(p.x - 40), 80))));
        ctx.scale(1, 0.26);
        ctx.beginPath();
        ctx.moveTo(0, 0);
        ctx.arc(0, 0, p.r, 0.35, 5.95);
        ctx.fillStyle = p.hue;
        ctx.fill();
        ctx.restore();
      }
    }
    ctx.fillStyle = 'rgba(200,255,230,.85)';
    for (const d of drops) { ctx.beginPath(); ctx.arc(d.x, d.y, d.r, 0, 6.29); ctx.fill(); }
    ctx.globalCompositeOperation = 'lighter';
    for (const l of lights) {
      ctx.globalAlpha = tide * (0.35 + 0.65 * Math.max(0, Math.sin(t / 620 + l.p)));
      ctx.drawImage(shine, l.x - l.s, l.y - l.s, l.s * 2, l.s * 2);
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  }

  // The app underneath stays usable; only a press on a frog is kept from it.
  const stop = new AbortController();
  const listen = (type, fn) => addEventListener(type, fn, { signal: stop.signal, capture: true });
  const hit = (e) => frogs.find((f) => performance.now() - born > f.wait && Math.hypot(e.clientX - f.x, e.clientY - f.y) < f.r * 1.1);
  let caught = false;
  listen('pointermove', (e) => { if (Math.abs(e.clientY - surface(e.clientX)) < 46) push(e.clientX, Math.max(-3, Math.min(3, -e.movementY * 0.25)) - Math.abs(e.movementX) * 0.02, 1); });
  listen('pointerdown', (e) => {
    const f = hit(e);
    caught = !!f;
    if (!f) return;
    e.stopPropagation();
    e.preventDefault();
    leap(f, 13);
    croakSometimes();
  });
  listen('click', (e) => { if (caught) { e.stopPropagation(); e.preventDefault(); caught = false; } });
  listen('keydown', (e) => { if (e.key === 'Escape' && !draining) draining = performance.now(); });
  listen('resize', resize);

  let last = born;
  let clock = born;
  requestAnimationFrame(function frame(now) {
    last = Math.max(last, now - 100); // after a hidden window, carry on instead of catching up
    while (last + STEP <= now) { last += STEP; clock += STEP; step(clock); }
    draw(clock);
    if (draining && level <= 0) {
      stop.abort();
      canvas.remove();
      running = false;
    } else requestAnimationFrame(frame);
  });
}
