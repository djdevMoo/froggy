// Shh. Loaded only when somebody finds something.
import { h, info } from '../api.js';
import { store } from '../state.js';

document.head.append(h('link', { rel: 'stylesheet', href: new URL('./secrets.css', import.meta.url).href }));

export const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
export const rand = (a, b) => a + Math.random() * (b - a);
export const pick = (list) => list[Math.floor(Math.random() * list.length)];
/** Frogs sing in a pentatonic scale, so they always sound good together. */
const SCALE = [0, 2, 4, 7, 9, 12].map((n) => 0.8 * 2 ** (n / 12));

/** Frog head without the app icon's background. */
export const frogSvg = (body = '#7ccf5f') => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 84" width="200" height="168" aria-hidden="true"><circle cx="28" cy="25" r="20" fill="${body}"/><circle cx="72" cy="25" r="20" fill="${body}"/><ellipse cx="50" cy="54" rx="46" ry="29" fill="${body}"/><circle cx="28" cy="24" r="13" fill="#fff"/><circle cx="72" cy="24" r="13" fill="#fff"/><circle cx="30" cy="26" r="8" fill="#14261c"/><circle cx="70" cy="26" r="8" fill="#14261c"/><circle cx="33" cy="22" r="3" fill="#fff"/><circle cx="73" cy="22" r="3" fill="#fff"/><path d="M28 57C36 71 64 71 72 57" fill="none" stroke="#22552b" stroke-width="4" stroke-linecap="round"/><ellipse cx="18" cy="56" rx="6" ry="4" fill="#ff8ea6" opacity=".8"/><ellipse cx="82" cy="56" rx="6" ry="4" fill="#ff8ea6" opacity=".8"/></svg>`;

// ---------- ribbit ----------

// A real Pacific tree frog, recorded by hannawacker on iNaturalist (CC0),
// with the background hiss removed:
// https://www.inaturalist.org/observations/264773868
const recording = fetch(new URL('./ribbit.wav', import.meta.url)).then((r) => r.arrayBuffer());
const MAX_VOICES = 4;
const voices = [];
let audio = null;
let sample = null;
let lastCroak = 0;

/** Plays the ribbit, following the volume slider. */
export async function croak(pitch = 1, delay = 0) {
  const level = (store.player.volume / 100) ** 3 * 0.15; // the music's curve, well below it; four at once cannot clip
  if (level <= 0) return;
  if (!audio) {
    audio = new AudioContext({ latencyHint: 'interactive' });
    sample = recording.then((data) => audio.decodeAudioData(data));
  }
  const buffer = await sample;
  if (audio.state !== 'running') await audio.resume();
  const at = audio.currentTime + delay;
  // Too many frogs: the oldest one fades out instead of being cut off.
  if (voices.length >= MAX_VOICES) {
    const old = voices.shift();
    old.gain.gain.setTargetAtTime(0, at, 0.015);
    old.source.stop(at + 0.1);
  }
  const voice = { source: new AudioBufferSourceNode(audio, { buffer, playbackRate: pitch }), gain: new GainNode(audio, { gain: level }) };
  voice.source.connect(voice.gain).connect(audio.destination);
  voice.source.onended = () => {
    voice.gain.disconnect();
    const i = voices.indexOf(voice);
    if (i >= 0) voices.splice(i, 1);
  };
  voices.push(voice);
  voice.source.start(at);
}
/** For crowds: a few croaks a second at most, each frog a little different. */
export function croakSometimes() {
  if (performance.now() - lastCroak < 320) return;
  lastCroak = performance.now();
  croak(rand(0.92, 1.12));
}

export function hop(el, height = 26) {
  el.animate([
    { transform: 'none' },
    { transform: 'scale(1.16,.8)', offset: 0.2 },
    { transform: `translateY(-${calm() ? 4 : height}px) scale(.92,1.1)`, offset: 0.55 },
    { transform: 'scale(1.1,.88)', offset: 0.85 },
    { transform: 'none' },
  ], { duration: 440, easing: 'ease-out' });
}

// ---------- the logo ----------

let pokes = 0;
let lastPoke = 0;
export async function pokeLogo(logo) {
  pokes = performance.now() - lastPoke < 1200 ? pokes + 1 : 1;
  lastPoke = performance.now();
  croak(0.94 + pokes * 0.03);
  hop(logo, 10 + pokes * 2);
  if (pokes === 7) {
    pokes = 0;
    (await import('./flood.js')).flood();
  }
}

// ---------- the fly ----------

const EATEN = 'froggy.flies';
let fly = null;
let air = null;
export function releaseFly(logo) {
  if (fly) return;
  air = h('div', { class: 'air', 'aria-hidden': 'true' });
  fly = h('button', {
    class: 'fly',
    tabindex: -1,
    html: '<svg viewBox="0 0 24 24"><g class="wings" fill="#cfe3ee"><ellipse cx="7.500" cy="8" rx="5.500" ry="3" transform="rotate(35 7.500 8)"/><ellipse cx="16.500" cy="8" rx="5.500" ry="3" transform="rotate(-35 16.500 8)"/></g><ellipse cx="12" cy="13.500" rx="3.600" ry="5" fill="#39414a"/><circle cx="10.300" cy="9.300" r="1.700" fill="#d8484d"/><circle cx="13.700" cy="9.300" r="1.700" fill="#d8484d"/></svg>',
  });
  air.append(fly);
  document.body.append(air);
  // Starts where it was disturbed, wanders about, then leaves.
  const spots = [[60, innerHeight - 130]];
  for (let i = 0; i < 9; i++) spots.push([rand(40, innerWidth - 80), rand(40, innerHeight - 170)]);
  spots.push([innerWidth + 60, rand(0, innerHeight / 2)]);
  const flight = fly.animate(spots.map(([x, y]) => ({ transform: `translate(${x}px,${y}px)`, easing: 'ease-in-out' })), { duration: calm() ? 26000 : 15000, fill: 'forwards' });
  const gone = () => { air.remove(); fly = null; };
  flight.onfinish = gone;
  // On press rather than click, because it moves.
  fly.onpointerdown = (e) => {
    e.preventDefault();
    flight.onfinish = null;
    flight.pause();
    fly.onpointerdown = null;
    snap(logo, gone);
  };
}

/** The frog in the corner catches the fly with its tongue. */
function snap(logo, gone) {
  const a = logo.getBoundingClientRect(), b = fly.getBoundingClientRect();
  const [x, y] = [a.left + a.width / 2, a.top + a.height * 0.68];
  const [dx, dy] = [b.left + b.width / 2 - x, b.top + b.height / 2 - y];
  const tongue = h('div', { class: 'tongue' });
  tongue.style.cssText = `left:${x}px;top:${y - 4}px;width:${Math.hypot(dx, dy)}px`;
  air.prepend(tongue);
  const turn = `rotate(${Math.atan2(dy, dx)}rad)`;
  tongue.animate([{ transform: `${turn} scaleX(0)` }, { transform: `${turn} scaleX(1)` }], { duration: 130, easing: 'ease-out', fill: 'forwards' }).onfinish = () => {
    const back = { duration: 200, easing: 'ease-in', fill: 'forwards' };
    tongue.animate([{ transform: `${turn} scaleX(1)` }, { transform: `${turn} scaleX(0)` }], back);
    fly.animate([{ translate: '0 0' }, { translate: `${-dx}px ${-dy}px`, scale: 0.4 }], back).onfinish = () => {
      gone();
      hop(logo, 8);
      croak(0.94);
      count();
    };
  };
}

function count() {
  const n = (Number(localStorage.getItem(EATEN)) || 0) + 1;
  localStorage.setItem(EATEN, n);
  if (n === 10) {
    window.Look.unlock('golden');
    [0.92, 1, 1.12].forEach((p, i) => croak(p, i * 0.3));
    info('Ten flies! You found the Golden Frog theme.', { label: 'Put it on', run: () => window.Look.set({ theme: 'golden', accent: null, bg: null }) });
  } else info(n === 1 ? 'Gulp! That’s one fly.' : `Gulp! ${n} flies so far.`);
}

// ---------- the frog that stands in for a missing cover ----------

let dancing = false;
/** A silent little dance: bobbing, blinking, looking around, mouthing along. */
export async function dance(art) {
  if (dancing) return;
  dancing = true;
  try {
    // The picture becomes inline, so its parts can move.
    if (!art.querySelector('svg')) {
      const img = art.querySelector('img');
      const svg = await (await fetch(img.src)).text();
      if (!img.isConnected) return; // another song started
      art.innerHTML = svg;
    }
    const part = (name) => [...art.querySelectorAll(`.${name}`)];
    const time = calm() ? 1200 : 2600;
    const move = (name, frames, options = {}) => part(name).map((el) => el.animate(frames, { duration: time, easing: 'ease-in-out', ...options }));
    const beat = (a, b) => [0, a, b, a, b, 0];
    const bob = calm() ? 1 : 1.7;
    const head = move('f-all', beat(-6, 6).map((deg, i) => ({ transform: `translateY(${i % 2 ? -16 * bob : 10 * bob}px) rotate(${deg * bob}deg) scale(${i % 2 ? 1.03 : 1})` })));
    move('f-cheek', beat(1.3, 1).map((k) => ({ transform: `scale(${k || 1})` })));
    move('f-mouth', [1, 1.7, 0.8, 1.7, 0.8, 1.5, 1].map((y) => ({ transform: `scaleY(${y})` })));
    move('f-look', [[0, 0], [-22, 0], [-22, 0], [22, 0], [22, 0], [0, -14], [0, 0]].map(([x, y]) => ({ transform: `translate(${x}px,${y}px)` })));
    const open = { transform: 'scaleY(1)' }, shut = { transform: 'scaleY(.06)' };
    move('f-eye', [open, { ...open, offset: 0.2 }, { ...shut, offset: 0.23 }, { ...open, offset: 0.27 }, { ...open, offset: 0.62 }, { ...shut, offset: 0.65 }, { ...open, offset: 0.69 }, { ...shut, offset: 0.73 }, { ...open, offset: 0.77 }, open], { easing: 'linear' });
    notes(art);
    await Promise.all(head.map((a) => a.finished));
  } finally {
    dancing = false;
  }
}

function notes(art) {
  const r = art.getBoundingClientRect();
  for (let i = 0; i < (calm() ? 2 : 10); i++) {
    const note = h('span', { class: 'note' }, pick(['♪', '♫', '♩', '♬']));
    const left = i % 2 === 0;
    note.style.cssText = `left:${left ? r.left + rand(-30, 30) : r.right + rand(-50, 10)}px;top:${r.top + r.height * rand(0.35, 0.6)}px`;
    art.closest('.now').append(note);
    note.animate([
      { transform: 'translateY(0) scale(.4)', opacity: 0 },
      { opacity: 1, offset: 0.25 },
      { transform: `translate(${left ? rand(-130, -30) : rand(30, 130)}px,-${rand(140, 280)}px) rotate(${rand(-40, 40)}deg) scale(1.2)`, opacity: 0 },
    ], { duration: rand(1400, 2100), delay: i * 170, easing: 'ease-out', fill: 'both' }).onfinish = () => note.remove();
  }
}

// ---------- searching for the right word ----------

/** Five frogs, five notes: a small instrument. */
export function choir() {
  const colours = ['#2f8f57', '#4fa65a', '#7ccf5f', '#a8e07a', '#d3e86a'];
  const singers = colours.map((colour, i) => {
    const el = h('button', { class: 'singer', 'aria-label': `Frog ${i + 1}` }, h('span', { class: 'bubble' }, pick(['Ribbit', 'Ribbit!', 'Croak', 'Rrribbit'])), h('span', { class: 'frog', html: frogSvg(colour) }));
    el.style.setProperty('--size', `${112 - i * 12}px`);
    el.onclick = () => {
      croak(SCALE[i]);
      hop(el.lastChild, 14);
      el.firstChild.animate([{ opacity: 0, transform: 'translateY(8px)' }, { opacity: 1, transform: 'none', offset: 0.15 }, { opacity: 1, offset: 0.75 }, { opacity: 0 }], { duration: 1000 });
    };
    return el;
  });
  const el = h('div', { class: 'empty' }, h('div', { class: 'choir' }, singers), h('p', {}, 'You speak frog! Play them a song.'));
  el.mount = () => [0, 1, 2, 3, 4].forEach((i) => setTimeout(() => { if (el.isConnected) singers[i].click(); }, 300 + i * 340));
  return el;
}
