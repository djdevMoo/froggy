import { api, h, toast } from './api.js';
import { icons } from './icons.js';
import { toggleDrawer } from './queue.js';
import { store, on } from './state.js';

const $ = (id) => document.getElementById(id);

/**
 * Shows the current song's lyrics in `body` and follows along while `active()`
 * is true. `onResult(found)` hears whether there are any.
 */
export function lyricsPanel(body, { active, source = null, onResult = () => {} }) {
  let lyrics = null;
  let loadedFor = null; // track id the panel shows
  let line = -1;

  async function load(force = false) {
    if (!active()) return;
    const id = store.current?.id ?? null;
    if (!force && id === loadedFor && id !== null) return;
    loadedFor = id;
    lyrics = null;
    line = -1;
    const note = (t) => body.replaceChildren(h('p', { class: 'queue-empty' }, t));
    if (source) source.textContent = '';
    if (id === null) { note('Play a song to see its lyrics.'); onResult(false); return; }
    note('Looking for lyrics…');
    let found = null;
    try { found = await api.lyrics(id); } catch (e) { toast(e); }
    if (loadedFor !== id) return; // another song started meanwhile
    onResult(!!found);
    if (!found) {
      note('No lyrics found. Put a .lrc file next to the song, or turn on online lyrics in Settings.');
      return;
    }
    lyrics = found;
    if (source) source.textContent = { file: 'from file', tags: 'from tags' }[found.source] || `from ${found.source}`;
    body.replaceChildren(...found.lines.map((l) => h('p', {
      class: `lyric${found.synced ? ' synced' : ''}`,
      onclick: found.synced ? () => api.seek(l.time).catch(toast) : null,
    }, l.text || '\u00a0')));
    body.scrollTop = 0;
    follow(store.player);
  }

  /** Highlights and centres the line being sung. */
  function follow(s) {
    if (!lyrics?.synced || !active()) return;
    let i = -1;
    while (i + 1 < lyrics.lines.length && lyrics.lines[i + 1].time <= s.position + 0.15) i++;
    if (i === line) return;
    const rows = body.children;
    rows[line]?.classList.remove('sung');
    line = i;
    const row = rows[i];
    if (!row) return;
    row.classList.add('sung');
    body.scrollTo({ top: row.offsetTop - body.offsetTop - (body.clientHeight - row.clientHeight) / 2, behavior: 'smooth' });
  }

  on('current', () => load());
  on('player', follow);
  return { load };
}

export function initLyrics() {
  $('btn-lyrics').innerHTML = icons.lyrics;
  $('btn-lyrics').onclick = () => toggleDrawer('lyrics');
  const panel = lyricsPanel($('lyrics-body'), { active: () => store.drawer === 'lyrics', source: $('lyrics-source') });
  on('drawer', (d) => { if (d === 'lyrics') panel.load(true); });
}
