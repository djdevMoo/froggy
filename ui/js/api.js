// Thin wrapper over the Tauri globals (app.withGlobalTauri = true).
const T = window.__TAURI__;

export const invoke = (cmd, args) => T.core.invoke(cmd, args);
export const listen = (event, cb) => T.event.listen(event, (e) => cb(e.payload));

export const coverUrl = (path) => (path ? T.core.convertFileSrc(path) : null);

export const api = {
  libraryInfo: () => invoke('library_info'),
  pickFolder: () => invoke('pick_and_add_folder'),
  addFolder: (path) => invoke('add_folder', { path }),
  removeFolder: (id) => invoke('remove_folder', { id }),
  rescan: () => invoke('rescan'),
  albums: (artistId = null) => invoke('list_albums', { artistId }),
  album: (id) => invoke('get_album', { id }),
  artists: () => invoke('list_artists'),
  tracks: () => invoke('list_tracks'),
  search: (query) => invoke('search', { query }),
  albumTracks: (albumId) => invoke('album_tracks', { albumId }),

  playTracks: (trackIds, startIndex = 0) => invoke('play_tracks', { trackIds, startIndex }),
  /** Plays after the current song; `first` also skips songs queued earlier. */
  enqueue: (trackIds, first = false) => invoke('enqueue', { trackIds, first }),
  moveInQueue: (from, to) => invoke('move_in_queue', { from, to }),
  setShuffle: (on) => invoke('set_shuffle', { on }),
  setRepeat: (repeat) => invoke('set_repeat', { repeat }),
  removeFromQueue: (index) => invoke('remove_from_queue', { index }),
  clearQueue: () => invoke('clear_queue'),
  queue: () => invoke('get_queue'),
  playIndex: (index) => invoke('play_index', { index }),
  togglePause: () => invoke('toggle_pause'),
  next: () => invoke('next_track'),
  previous: () => invoke('previous_track'),
  seek: (seconds) => invoke('seek', { seconds }),
  setVolume: (volume) => invoke('set_volume', { volume }),
  playerState: () => invoke('player_state'),

  effects: () => invoke('get_effects'),
  setEffects: (effects) => invoke('set_effects', { effects }),
  previewEffects: (effects) => invoke('preview_effects', { effects }),
  rememberEffects: (on) => invoke('remember_effects', { on }),
  rooms: () => invoke('list_rooms'),
  openRoomsFolder: () => invoke('open_rooms_folder'),
  presets: () => invoke('list_presets'),
  savePreset: (name) => invoke('save_preset', { name }),
  deletePreset: (name) => invoke('delete_preset', { name }),
  /** Opens the save dialog. Only ever called from the Export button. */
  exportCurrent: () => invoke('export_current'),
  cancelExport: () => invoke('cancel_export'),
  showInFolder: (path) => invoke('show_in_folder', { path }),
  openLyricsFolder: () => invoke('open_lyrics_folder'),
  quality: (trackId) => invoke('track_quality', { trackId }),
  lyrics: (trackId) => invoke('get_lyrics', { trackId }),

  settings: () => invoke('get_settings'),
  setReplaygain: (mode) => invoke('set_replaygain', { mode }),
  setEqualizer: (equalizer) => invoke('set_equalizer', { equalizer }),
  setLyricsOnline: (on) => invoke('set_lyrics_online', { on }),
  lastfmConnect: (apiKey, secret) => invoke('lastfm_connect', { apiKey, secret }),
  lastfmFinish: () => invoke('lastfm_finish'),
  lastfmEnable: (on) => invoke('lastfm_enable', { on }),
  lastfmDisconnect: () => invoke('lastfm_disconnect'),
};

export function fmtTime(sec) {
  if (!isFinite(sec) || sec < 0) sec = 0;
  sec = Math.floor(sec);
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = String(sec % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

/** "A; B" as tagged -> "A, B" as read. */
export const people = (artist) => (artist || '').replace(/\s*;\s*/g, ', ');

export function initials(text) {
  return (text || '?')
    .replace(/[^\p{L}\p{N} ]/gu, '')
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0].toUpperCase())
    .join('') || '♪';
}

/** Fills `el` with a cover image, or a placeholder with initials. */
export function setCover(el, path, label) {
  el.textContent = '';
  const url = coverUrl(path);
  if (url) {
    el.classList.remove('cover-ph');
    const img = document.createElement('img');
    img.loading = 'lazy';
    img.decoding = 'async';
    img.alt = '';
    img.src = url;
    img.onerror = () => { img.remove(); el.classList.add('cover-ph'); el.textContent = initials(label); };
    el.appendChild(img);
  } else {
    el.classList.add('cover-ph');
    el.textContent = initials(label);
  }
}

export function h(tag, attrs = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'html') el.innerHTML = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children.flat()) {
    if (c == null || c === false) continue;
    el.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return el;
}

let toastTimer;
/** Neutral notice (errors use toast). */
export const info = (msg, action) => toast(msg, 'info', action);

export function toast(msg, kind = 'error', action = null) {
  const el = document.getElementById('toast');
  el.textContent = String(msg);
  if (action) el.append(h('button', { class: 'toast-action', onclick: () => { el.hidden = true; action.run(); } }, action.label));
  el.classList.toggle('info', kind === 'info');
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.hidden = true), action ? 9000 : 4500);
}

/**
 * Wraps an async call for sliders: at most one runs at a time, and when it
 * finishes only the newest waiting value is sent.
 */
export function latest(fn) {
  let busy = false;
  let waiting = null;
  return async function send(value) {
    if (busy) { waiting = { value }; return; }
    busy = true;
    try { await fn(value); } catch (e) { toast(e); }
    busy = false;
    if (waiting) { const { value: v } = waiting; waiting = null; send(v); }
  };
}
