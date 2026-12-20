// Picks colours from a cover. Works on a tiny copy, so it takes about a
// millisecond, and remembers the last covers.
import { coverUrl } from './api.js';

const SIZE = 40;
const cache = new Map();

/** { accent, base, image } for a cover; accent is null for grey covers. */
export function palette(path) {
  if (!path) return Promise.resolve(null);
  if (!cache.has(path)) {
    cache.set(path, read(path).catch(() => null));
    if (cache.size > 40) cache.delete(cache.keys().next().value);
  }
  return cache.get(path);
}

async function read(path) {
  const image = new Image();
  image.crossOrigin = 'anonymous'; // allows reading the pixels back
  image.src = coverUrl(path);
  await image.decode();
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = SIZE;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(image, 0, 0, SIZE, SIZE);
  return { ...pick(ctx.getImageData(0, 0, SIZE, SIZE).data), image };
}

/** Exported for testing: RGBA bytes in, colours out. */
export function pick(px) {
  const hues = Array.from({ length: 12 }, () => ({ w: 0, r: 0, g: 0, b: 0 }));
  const all = { r: 0, g: 0, b: 0 };
  const n = px.length / 4;
  for (let i = 0; i < px.length; i += 4) {
    const [r, g, b] = [px[i], px[i + 1], px[i + 2]];
    all.r += r; all.g += g; all.b += b;
    const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
    if (max < 40 || d < 28) continue; // too dark or too grey to have a hue
    const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    const w = (d / max) * (max / 255) ** 0.5 * d;
    const s = hues[Math.floor(h * 2) % 12];
    s.w += w; s.r += r * w; s.g += g * w; s.b += b * w;
  }
  const hex = (r, g, b) => '#' + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
  const best = hues.reduce((a, b) => (b.w > a.w ? b : a));
  return {
    base: hex(all.r / n, all.g / n, all.b / n),
    accent: best.w > n * 1.5 ? hex(best.r / best.w, best.g / best.w, best.b / best.w) : null,
  };
}
