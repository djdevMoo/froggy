// The bar at the bottom, plus the pieces it shares with the now playing screen.
import { api, fmtTime, latest, people, setCover, toast } from './api.js';
import { icons } from './icons.js';
import { palette } from './palette.js';
import { applyQueueInfo } from './queue.js';
import { store, on, set } from './state.js';

const $ = (id) => document.getElementById(id);

/** Swaps a button's icon only when it changes: replacing it on every position
 *  update would swallow clicks that are in progress. */
export function setIcon(b, name) {
  if (b.dataset.icon === name) return;
  b.dataset.icon = name;
  b.innerHTML = icons[name];
}

export function paintRange(el) {
  const p = ((el.value - el.min) / (el.max - el.min)) * 100;
  el.style.setProperty('--p', `${p}%`);
}

/** ["FLAC", "16-bit", "44.1 kHz", "987 kbps"] */
export function qualityParts(q) {
  if (!q) return [];
  return [
    q.format,
    q.bitDepth && `${q.bitDepth}-bit`,
    q.sampleRate && `${Number((q.sampleRate / 1000).toFixed(1))} kHz`,
    q.bitrate && `${q.bitrate.toLocaleString()} kbps`,
  ].filter(Boolean);
}

/** Wires previous, play, next, shuffle and repeat buttons. Returns a painter. */
export function bindTransport(b) {
  const safe = (fn) => () => fn().catch(toast);
  setIcon(b.prev, 'prev');
  setIcon(b.next, 'next');
  b.play.onclick = safe(api.togglePause);
  b.prev.onclick = safe(api.previous);
  b.next.onclick = safe(api.next);
  b.shuffle.onclick = safe(async () => applyQueueInfo(await api.setShuffle(!store.player.shuffle)));
  b.repeat.onclick = safe(async () => {
    const repeat = { off: 'all', all: 'one', one: 'off' }[store.player.repeat];
    await api.setRepeat(repeat);
    set('player', { ...store.player, repeat });
  });
  return (s) => {
    const stopped = s.paused || s.idle;
    setIcon(b.play, stopped ? 'play' : 'pause');
    b.play.title = stopped ? 'Play (Space)' : 'Pause (Space)';
    setIcon(b.shuffle, 'shuffle');
    b.shuffle.classList.toggle('active', s.shuffle);
    setIcon(b.repeat, s.repeat === 'one' ? 'repeatOne' : 'repeat');
    b.repeat.classList.toggle('active', s.repeat !== 'off');
    b.repeat.title = { off: 'Repeat: off', all: 'Repeat: all', one: 'Repeat: this song' }[s.repeat];
  };
}

/** Seek slider: previews while dragging, jumps on release. Returns a painter. */
export function bindSeek(seek, pos, dur) {
  let dragging = false;
  const target = () => (seek.value / 1000) * store.player.duration;
  seek.addEventListener('input', () => {
    dragging = true;
    pos.textContent = fmtTime(target());
    paintRange(seek);
  });
  seek.addEventListener('change', () => {
    api.seek(target()).catch(toast).finally(() => setTimeout(() => (dragging = false), 150));
  });
  return (s) => {
    if (!dragging) {
      seek.value = s.duration > 0 ? Math.round((s.position / s.duration) * 1000) : 0;
      pos.textContent = fmtTime(s.idle ? 0 : s.position);
      paintRange(seek);
    }
    dur.textContent = fmtTime(s.idle ? 0 : s.duration);
  };
}

export function initNowPlaying() {
  setIcon($('btn-queue'), 'queue');
  const paintTransport = bindTransport({
    prev: $('btn-prev'), play: $('btn-play'), next: $('btn-next'), shuffle: $('btn-shuffle'), repeat: $('btn-repeat'),
  });
  const paintSeek = bindSeek($('seek'), $('t-pos'), $('t-dur'));

  // Volume
  const vol = $('volume');
  let lastVol = 80;
  let volDragging = false;
  const sendVolume = latest(api.setVolume);
  vol.addEventListener('pointerdown', () => (volDragging = true));
  window.addEventListener('pointerup', () => setTimeout(() => (volDragging = false), 200));
  vol.addEventListener('input', () => {
    paintRange(vol);
    sendVolume(Number(vol.value));
  });
  $('btn-mute').onclick = () => {
    if (Number(vol.value) > 0) { lastVol = Number(vol.value); vol.value = 0; }
    else vol.value = lastVol || 80;
    paintRange(vol);
    api.setVolume(Number(vol.value)).catch(toast);
  };

  const paint = (s) => {
    paintTransport(s);
    paintSeek(s);
    if (!volDragging) {
      vol.value = Math.round(s.volume);
      paintRange(vol);
    }
    setIcon($('btn-mute'), s.volume <= 0 ? 'mute' : 'volume');
  };
  on('player', paint);
  paint(store.player);

  on('quality', (q) => { $('np-quality').textContent = qualityParts(q).join(' · '); });

  let shownId = null;
  on('current', (t) => {
    if ((t?.id ?? null) === shownId) return;
    shownId = t?.id ?? null;
    $('np-title').textContent = t ? t.title : 'Nothing playing';
    $('np-artist').textContent = t ? `${people(t.artist)} — ${t.album}` : '';
    $('np-open').disabled = !t;
    setCover($('np-cover'), t?.coverPath, t?.album || '');
    document.title = t ? `${t.title} · ${people(t.artist)}` : 'Froggy';
    const still = () => shownId === (t?.id ?? null);
    set('quality', null);
    if (t) api.quality(t.id).then((q) => { if (still()) set('quality', q); }, () => {});
    palette(t?.coverPath).then((p) => { if (still()) window.Look.setAlbumAccent(p?.accent || null); });
  });
}
