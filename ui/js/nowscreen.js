// The full-window now playing screen, coloured by the album cover.
import { h, people, setCover, toast } from './api.js';
import { toggleEffects } from './effects.js';
import { icons } from './icons.js';
import { lyricsPanel } from './lyrics.js';
import { bindSeek, bindTransport, qualityParts } from './nowplaying.js';
import { palette } from './palette.js';
import { navigate } from './router.js';
import { store, on } from './state.js';

const $ = (id) => document.getElementById(id);
const FALLBACK = '#1c3a2a';
const win = () => window.__TAURI__.window.getCurrentWindow();

let screen;
let ui;
let lyrics;
let wantLyrics = localStorage.getItem('froggy.nowLyrics') !== 'off';
let hasLyrics = false;
let front = 0; // which backdrop canvas is showing
let shownId = null;
let fullscreen = false;
let idleTimer;

export const isNowOpen = () => !!screen && !screen.hidden;

function build() {
  const iconBtn = (icon, title, onclick) => h('button', { class: 'icon-btn', title, html: icons[icon], onclick });
  const btn = (cls, title) => h('button', { class: `icon-btn ${cls}`, title });
  const time = () => h('span', { class: 'time' }, '0:00');
  const t = { shuffle: btn('', 'Shuffle'), prev: btn('', 'Previous'), play: btn('play', 'Play'), next: btn('', 'Next'), repeat: btn('', 'Repeat') };
  const pos = time(), dur = time();
  const seek = h('input', { class: 'range seek', type: 'range', min: 0, max: 1000, value: 0, step: 1, 'aria-label': 'Position' });
  ui = {
    backdrops: [0, 1].map(() => h('canvas', { class: 'now-bg', width: 48, height: 48 })),
    art: h('div', { class: 'now-art' }),
    title: h('h1', { class: 'now-title' }),
    artist: h('button', { class: 'now-link' }),
    album: h('button', { class: 'now-link' }),
    quality: h('div', { class: 'now-quality' }),
    lyrics: h('div', { class: 'now-lyrics' }),
    lyricsBtn: iconBtn('lyrics', 'Lyrics', () => {
      wantLyrics = !wantLyrics;
      localStorage.setItem('froggy.nowLyrics', wantLyrics ? 'on' : 'off');
      layout();
    }),
    full: iconBtn('fullscreen', 'Full screen (F11)', () => setFullscreen(!fullscreen)),
    next: h('div', { class: 'now-next' }),
  };
  screen = h('section', { id: 'now', class: 'now themed', 'aria-label': 'Now playing', hidden: true },
    ui.backdrops,
    h('div', { class: 'now-shade' }),
    h('header', { class: 'now-top' },
      iconBtn('down', 'Close (Esc)', closeNow),
      h('span', { class: 'now-spacer' }),
      iconBtn('effects', 'Speed, pitch and reverb', toggleEffects),
      ui.lyricsBtn, ui.full),
    h('div', { class: 'now-main' },
      h('div', { class: 'now-player' },
        ui.art,
        h('div', { class: 'now-info' },
          ui.title,
          h('div', { class: 'now-sub' }, ui.artist, h('span', {}, '—'), ui.album),
          ui.quality,
          h('div', { class: 'seek-row' }, pos, seek, dur),
          h('div', { class: 'transport' }, t.shuffle, t.prev, t.play, t.next, t.repeat))),
      ui.lyrics),
    ui.next);
  document.body.append(screen);

  const paintTransport = bindTransport(t);
  const paintSeek = bindSeek(seek, pos, dur);
  ui.paint = (s) => { paintTransport(s); paintSeek(s); };
  lyrics = lyricsPanel(ui.lyrics, { active: isNowOpen, onResult: (found) => { hasLyrics = found; layout(); } });

  on('player', (s) => { if (isNowOpen()) ui.paint(s); });
  on('current', () => { if (isNowOpen()) paintTrack(); });
  on('quality', () => { if (isNowOpen()) paintQuality(); });
  on('queue', () => { if (isNowOpen()) paintNext(); });
  let lastIndex = null;
  on('player', (s) => { if (s.index !== lastIndex) { lastIndex = s.index; if (isNowOpen()) paintNext(); } });
  screen.addEventListener('pointermove', wake);
  screen.addEventListener('pointerdown', wake);
}

/** Two columns while there are lyrics to show, otherwise centred. */
function layout() {
  screen.classList.toggle('with-lyrics', wantLyrics && hasLyrics);
  ui.lyricsBtn.classList.toggle('active', wantLyrics);
  ui.lyricsBtn.title = !hasLyrics ? 'No lyrics for this song' : wantLyrics ? 'Hide lyrics' : 'Show lyrics';
}

function paintQuality() {
  ui.quality.replaceChildren(...qualityParts(store.quality).map((p) => h('span', {}, p)));
}

function paintNext() {
  const next = store.queue[store.player.index + 1] || (store.player.repeat === 'all' ? store.queue[0] : null);
  ui.next.textContent = next && store.player.index >= 0 ? `Up next: ${next.title} · ${people(next.artist)}` : '';
}

async function paintTrack() {
  const t = store.current;
  if (!t) { closeNow(); return; }
  paintQuality();
  paintNext();
  if (t.id === shownId) return;
  shownId = t.id;
  ui.title.textContent = t.title;
  ui.artist.textContent = people(t.artist);
  ui.album.textContent = t.album;
  const go = () => { closeNow(); navigate({ name: 'album', id: t.albumId }); };
  ui.artist.onclick = go;
  ui.album.onclick = go;
  ui.art.classList.toggle('frog', !t.coverPath);
  if (t.coverPath) setCover(ui.art, t.coverPath, t.album);
  else {
    ui.art.classList.remove('cover-ph');
    ui.art.replaceChildren(h('img', { src: 'img/froggy.svg', alt: '', draggable: 'false' }));
  }
  ui.art.getAnimations().forEach((a) => a.cancel());
  ui.art.animate([{ opacity: 0.2, transform: 'scale(.97)' }, { opacity: 1, transform: 'none' }], { duration: 260, easing: 'ease-out' });

  const p = await palette(t.coverPath);
  if (shownId !== t.id) return;
  colour(p);
}

function colour(p) {
  const { mix, readable, variables } = window.Look;
  // Always dark behind the text, tinted by the cover.
  const bg = mix(p?.base || FALLBACK, '#000000', 0.78);
  const accent = readable(p?.accent || (p ? '#ffffff' : '#7ccf5f'), bg, '#ffffff', 5);
  for (const [k, v] of Object.entries(variables(bg, accent).vars)) screen.style.setProperty(k, v);
  // A tiny picture stretched over the window is already a soft blur, at no cost.
  const back = ui.backdrops[1 - front];
  const ctx = back.getContext('2d');
  ctx.filter = 'blur(3px) saturate(1.5)';
  if (p) ctx.drawImage(p.image, -6, -6, 60, 60);
  else {
    const g = ctx.createRadialGradient(14, 8, 2, 24, 24, 40);
    g.addColorStop(0, '#4f9a5a');
    g.addColorStop(1, '#12271c');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 48, 48);
  }
  back.classList.add('on');
  ui.backdrops[front].classList.remove('on');
  front = 1 - front;
}

export function openNow() {
  if (!store.current || isNowOpen()) return;
  if (!screen) build();
  screen.hidden = false;
  document.querySelector('.app').inert = true;
  screen.animate([{ opacity: 0, transform: 'translateY(24px)' }, { opacity: 1, transform: 'none' }], { duration: 200, easing: 'cubic-bezier(.2,.8,.2,1)' });
  ui.paint(store.player);
  layout();
  paintTrack();
  lyrics.load();
  wake();
}

export function closeNow() {
  if (!isNowOpen()) return;
  if (fullscreen) setFullscreen(false);
  clearTimeout(idleTimer);
  document.querySelector('.app').inert = false;
  const a = screen.animate([{ opacity: 1 }, { opacity: 0, transform: 'translateY(24px)' }], { duration: 150, easing: 'ease-in' });
  a.onfinish = () => { screen.hidden = true; };
}

export const toggleNow = () => (isNowOpen() ? closeNow() : openNow());

export async function setFullscreen(on) {
  try {
    await win().setFullscreen(on);
    fullscreen = on;
    ui.full.innerHTML = icons[on ? 'windowed' : 'fullscreen'];
    wake();
  } catch (e) { toast(e); }
}
export const toggleFullscreen = () => { if (isNowOpen()) setFullscreen(!fullscreen); };

/** In full screen the buttons and the pointer fade away until the mouse moves. */
function wake() {
  screen.classList.remove('resting');
  clearTimeout(idleTimer);
  if (fullscreen) idleTimer = setTimeout(() => { if ($('effects').hidden) screen.classList.add('resting'); }, 3000);
}

export function initNowScreen() {
  $('np-open').onclick = openNow;
}
