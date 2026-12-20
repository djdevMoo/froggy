import { api, fmtTime, h, info, people, toast } from '../api.js';
import { trackMenu } from '../menu.js';
import { store, on } from '../state.js';
import { applyQueueInfo } from '../queue.js';

const ROW_H = 40;

/**
 * Renders a list of tracks. Double-click (or Enter) plays the list from that
 * track; right-click opens a menu. Long lists are virtualised.
 * opts.albumMode hides the album column and shows track numbers.
 */
export function trackList(tracks, opts = {}) {
  const { albumMode = false, sortable = false } = opts;
  let rows = tracks.slice();
  let sortKey = null;
  let sortDir = 1;
  let selected = -1;

  const root = h('div', { class: 'tracks', role: 'grid' });
  const head = h('div', { class: `track-row track-head${albumMode ? ' album-mode' : ''}` });
  const body = h('div', { class: 'vlist' });
  const inner = h('div', { class: 'vlist-inner' });
  body.append(inner);
  root.append(head, body);

  const cols = albumMode
    ? [['#', 'num'], ['Title', 'title'], ['Artist', 'artist'], ['', 'codec'], ['Time', 'durationMs']]
    : [['#', null], ['Title', 'title'], ['Artist', 'artist'], ['Album', 'album'], ['', 'codec'], ['Time', 'durationMs']];

  function renderHead() {
    head.textContent = '';
    for (const [label, key] of cols) {
      if (sortable && key && key !== 'num' && key !== 'codec') {
        const b = h('button', { class: sortKey === key ? 'sorted' : '', onclick: () => sortBy(key) },
          label + (sortKey === key ? (sortDir > 0 ? ' ↑' : ' ↓') : ''));
        if (key === 'durationMs') b.style.textAlign = 'right';
        head.append(b);
      } else {
        head.append(h('span', { class: key === 'num' || label === '#' ? 'num' : key === 'durationMs' ? 'dur' : '' }, label));
      }
    }
  }

  function sortBy(key) {
    if (sortKey === key) sortDir = -sortDir;
    else { sortKey = key; sortDir = 1; }
    const get = (t) => (typeof t[key] === 'string' ? t[key].toLocaleLowerCase() : t[key] ?? 0);
    rows.sort((a, b) => (get(a) < get(b) ? -sortDir : get(a) > get(b) ? sortDir : 0));
    renderHead();
    paint(true);
  }

  async function play(i) {
    try {
      applyQueueInfo(await api.playTracks(rows.map((t) => t.id), i));
    } catch (e) { toast(e); }
  }

  // Rows are not rebuilt here: that would break a double-click in progress.
  function select(i) {
    selected = i;
    for (const r of inner.children) r.classList.toggle('selected', Number(r.dataset.i) === i);
  }

  /** Keyboard selection: also scrolls the row into view. */
  function step(i) {
    selected = i;
    const view = document.getElementById('view');
    const top = body.getBoundingClientRect().top - view.getBoundingClientRect().top + i * ROW_H;
    if (top < 40) view.scrollTop += top - 40;
    else if (top + ROW_H > view.clientHeight) view.scrollTop += top + ROW_H - view.clientHeight;
    paint(true);
  }

  function row(t, i) {
    const playing = store.current && store.current.id === t.id;
    const r = h('div', {
      class: `track-row${albumMode ? ' album-mode' : ''}${playing ? ' playing' : ''}${i === selected ? ' selected' : ''}`,
      role: 'row',
      'data-i': i,
      ondblclick: () => play(i),
      onclick: () => select(i),
      oncontextmenu: (e) => { e.preventDefault(); select(i); trackMenu(e, t, () => play(i)); },
    });
    r.style.position = 'absolute';
    r.style.top = `${i * ROW_H}px`;
    r.style.left = 0;
    r.style.right = 0;
    r.append(h('span', { class: 'num' }, albumMode ? (t.trackNo ?? '') : i + 1));
    r.append(h('span', { class: 'title' }, t.title));
    r.append(h('span', {}, people(t.artist)));
    if (!albumMode) r.append(h('span', {}, t.album));
    r.append(h('span', { class: 'codec' }, t.codec));
    r.append(h('span', { class: 'dur' }, fmtTime(t.durationMs / 1000)));
    return r;
  }

  let lastRange = '';
  function paint(force = false) {
    body.style.height = `${rows.length * ROW_H}px`;
    const scroller = root.closest('.view') || document.getElementById('view');
    const top = body.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
    const from = Math.max(0, Math.floor(-top / ROW_H) - 10);
    const to = Math.min(rows.length, Math.ceil((scroller.clientHeight - top) / ROW_H) + 10);
    const key = `${from}-${to}`;
    if (!force && key === lastRange) return;
    lastRange = key;
    inner.textContent = '';
    const frag = document.createDocumentFragment();
    for (let i = from; i < to; i++) frag.append(row(rows[i], i));
    inner.append(frag);
  }

  renderHead();
  const onScroll = () => paint();
  const off = on('current', () => paint(true));

  root.mount = () => {
    const scroller = document.getElementById('view');
    scroller.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll);
    paint(true);
  };
  root.unmount = () => {
    document.getElementById('view').removeEventListener('scroll', onScroll);
    window.removeEventListener('resize', onScroll);
    off();
  };
  root.playAll = () => play(0);
  root.addAll = async () => {
    try {
      applyQueueInfo(await api.enqueue(rows.map((t) => t.id)));
      info(`Queued ${rows.length} ${rows.length === 1 ? 'song' : 'songs'}`);
    } catch (e) { toast(e); }
  };
  root.keydown = (e) => {
    if (!rows.length) return false;
    if (e.key === 'ArrowDown') { step(Math.min(rows.length - 1, selected + 1)); return true; }
    if (e.key === 'ArrowUp') { step(Math.max(0, selected - 1)); return true; }
    if (e.key === 'Enter' && selected >= 0) { play(selected); return true; }
    return false;
  };
  return root;
}
