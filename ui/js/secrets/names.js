// A night pond at the end of Settings, where the fireflies can spell.
import { h } from '../api.js';
import { michael, troy } from './brothers.js';
import { calm, croak, hop, rand } from './frogs.js';

const TEXT = 'Troy & Michael';
const W = 680;
const H = 390;

export function fireflies(place) {
  if (!place || place.querySelector('.night')) return;
  const canvas = h('canvas', { role: 'img', 'aria-label': TEXT });
  const scale = Math.min(2, devicePixelRatio || 1);
  canvas.width = W * scale;
  canvas.height = H * scale;
  const frog = (name, picture, pitch) => {
    const el = h('button', { class: 'pad', 'aria-label': name }, h('span', { class: 'frog', html: picture }), h('span', { class: 'pad-leaf' }));
    el.onclick = () => { croak(pitch); hop(el.firstChild, 34); scatter(el.offsetLeft + el.offsetWidth / 2, H - 140, 190); };
    return el;
  };
  const scene = h('div', { class: 'night' }, h('span', { class: 'moon' }), canvas, h('div', { class: 'pads' }, frog('Troy', troy(), 1), frog('Michael', michael(), 0.9)));
  place.append(scene);

  // Where the letters are.
  const sample = document.createElement('canvas');
  sample.width = W;
  sample.height = H;
  const s = sample.getContext('2d', { willReadFrequently: true });
  s.font = '700 82px "Segoe UI Variable Display", "Segoe UI", sans-serif';
  s.textAlign = 'center';
  s.textBaseline = 'middle';
  s.fillText(TEXT, W / 2, 104, W - 60);
  const px = s.getImageData(0, 0, W, H).data;
  const spots = [];
  for (let y = 40; y < 170; y += 5) for (let x = 0; x < W; x += 5) if (px[(y * W + x) * 4 + 3] > 130) spots.push([x + rand(-1, 1), y + rand(-1, 1)]);

  const glow = document.createElement('canvas');
  glow.width = glow.height = 24;
  const g = glow.getContext('2d');
  const light = g.createRadialGradient(12, 12, 0, 12, 12, 12);
  light.addColorStop(0, 'rgba(255,255,210,1)');
  light.addColorStop(0.22, 'rgba(232,245,120,.75)');
  light.addColorStop(1, 'rgba(190,230,80,0)');
  g.fillStyle = light;
  g.fillRect(0, 0, 24, 24);

  // They rise from the water, wander, then find their places.
  const bugs = spots.map(([tx, ty]) => ({ tx, ty, x: rand(0, W), y: rand(H - 70, H + 40), vx: 0, vy: 0, a: rand(0, 6.28), p: rand(0, 6.28), home: calm() ? 0 : rand(900, 2700) }));
  const strays = Array.from({ length: 22 }, () => ({ x: rand(0, W), y: rand(20, H - 60), vx: 0, vy: 0, a: rand(0, 6.28), p: rand(0, 6.28), home: Infinity }));
  const all = [...bugs, ...strays];

  function scatter(x, y, reach) {
    for (const b of all) {
      const dx = b.x - x, dy = b.y - y, d = Math.hypot(dx, dy) || 1;
      if (d < reach) { const f = ((reach - d) / reach) * 9; b.vx += (dx / d) * f; b.vy += (dy / d) * f; }
    }
  }
  canvas.onpointermove = (e) => {
    const r = canvas.getBoundingClientRect();
    scatter(((e.clientX - r.left) / r.width) * W, ((e.clientY - r.top) / r.height) * H, 46);
  };

  const ctx = canvas.getContext('2d');
  ctx.scale(scale, scale);
  const born = performance.now();
  let last = 0;
  requestAnimationFrame(function frame(now) {
    if (!canvas.isConnected) return; // left Settings: everything stops
    requestAnimationFrame(frame);
    if (now - last < 15) return; // 60 a second is plenty on fast screens
    last = now;
    const age = now - born;
    ctx.clearRect(0, 0, W, H);
    ctx.globalCompositeOperation = 'lighter';
    for (const b of all) {
      const settled = age > b.home;
      if (settled) { b.vx += (b.tx - b.x) * 0.012; b.vy += (b.ty - b.y) * 0.012; }
      else { b.a += rand(-0.3, 0.3); b.vx += Math.cos(b.a) * 0.09; b.vy += Math.sin(b.a) * 0.08 - (b.y > H - 90 ? 0.1 : 0); }
      const drag = settled ? 0.86 : 0.95;
      b.vx *= drag;
      b.vy *= drag;
      b.x += b.vx;
      b.y += b.vy;
      if (b.home === Infinity) { b.x = (b.x + W) % W; b.y = Math.max(10, Math.min(H - 20, b.y)); }
      const size = settled ? 5.5 : 8;
      ctx.globalAlpha = 0.5 + 0.5 * Math.sin(now / 420 + b.p);
      ctx.drawImage(glow, b.x - size, b.y - size, size * 2, size * 2);
      if (settled) { ctx.globalAlpha = 0.5; ctx.drawImage(glow, b.x - 3.5, b.y - 3.5, 7, 7); }
    }
    ctx.globalAlpha = 1;
  });

  croak(1);
  croak(0.9, 0.45);
  scene.scrollIntoView({ block: 'end', behavior: 'smooth' });
}
