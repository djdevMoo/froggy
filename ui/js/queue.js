import { api, h, people, setCover, toast } from './api.js';
import { store, on, set } from './state.js';

const $ = (id) => document.getElementById(id);

export function initQueue() {
  $('btn-queue').onclick = () => toggleDrawer('queue');
  on('drawer', paint);
  $('queue-clear').onclick = async () => {
    try { applyQueueInfo(await api.clearQueue()); } catch (e) { toast(e); }
  };
  on('queue', paint);
  on('player', (() => {
    let lastIndex = null;
    return (s) => { if (s.index !== lastIndex) { lastIndex = s.index; paint(); } };
  })());
}

/** The queue and the lyrics share the right side; one is open at a time. */
export function toggleDrawer(name) {
  const open = store.drawer === name ? null : name;
  for (const d of ['queue', 'lyrics']) {
    $(d).hidden = d !== open;
    $(`btn-${d}`).classList.toggle('active', d === open);
  }
  set('drawer', open);
}

export function applyQueueInfo(info) {
  store.queued = info.queued;
  set('queue', info.tracks);
  set('player', info.state);
  const t = info.state.index >= 0 ? info.tracks[info.state.index] : null;
  // Right after starting, the reply can still say "idle"; the track-changed
  // event is what announces the song then.
  if (t && !info.state.idle) set('current', t);
  else if (!info.tracks.length) set('current', null);
}

// Very long queues show a window around the current track.
const BEFORE = 50;
const AFTER = 300;
let dragFrom = null;

function paint() {
  if (dragFrom !== null) return; // the dragged row must stay in place
  const list = $('queue-list');
  if ($('queue').hidden) return;
  list.textContent = '';
  if (!store.queue.length) {
    list.append(h('div', { class: 'queue-empty' }, 'The queue is empty. Play an album or right-click a track to add it.'));
    return;
  }
  const cur = store.player.index;
  const from = Math.max(0, cur - BEFORE);
  const to = Math.min(store.queue.length, Math.max(0, cur) + AFTER);
  if (from) list.append(h('div', { class: 'queue-empty' }, `${from.toLocaleString()} earlier`));
  store.queue.slice(from, to).forEach((t, k) => {
    const i = from + k;
    const art = h('div', { class: 'qart' });
    setCover(art, t.coverPath, t.album);
    list.append(h('li', {
      class: i === cur ? 'current' : i < cur ? 'past' : '',
      ondblclick: () => api.playIndex(i).catch(toast),
      title: 'Double-click to play, drag to reorder',
      draggable: 'true',
      ondragstart: (e) => { dragFrom = i; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', t.title); },
      ondragover: (e) => {
        if (dragFrom === null) return;
        e.preventDefault();
        mark(e.currentTarget, below(e));
      },
      ondragleave: (e) => e.currentTarget.classList.remove('drop-above', 'drop-below'),
      ondrop: (e) => {
        e.preventDefault();
        if (dragFrom === null) return;
        const src = dragFrom;
        let dst = i + (below(e) ? 1 : 0);
        if (dst > src) dst -= 1; // counted after the row is taken out
        dragFrom = null;
        if (dst === src) paint();
        else api.moveInQueue(src, dst).then(applyQueueInfo).catch((err) => { toast(err); paint(); });
      },
      ondragend: () => { if (dragFrom !== null) { dragFrom = null; paint(); } },
    },
      art,
      h('div', { style: 'min-width:0' }, h('div', { class: 'q1' }, t.title), h('div', { class: 'q2' }, i > cur && store.queued[i] && h('span', { class: 'q-tag' }, 'Queued'), people(t.artist))),
      h('button', {
        class: 'qx',
        title: 'Remove from queue',
        onclick: async (e) => {
          e.stopPropagation();
          try { applyQueueInfo(await api.removeFromQueue(i)); } catch (err) { toast(err); }
        },
      }, '✕'),
    ));
  });
  if (to < store.queue.length) list.append(h('div', { class: 'queue-empty' }, `${(store.queue.length - to).toLocaleString()} more`));
  list.querySelector('.current')?.scrollIntoView({ block: 'nearest' });
}

const below = (e) => {
  const r = e.currentTarget.getBoundingClientRect();
  return e.clientY > r.top + r.height / 2;
};

function mark(li, isBelow) {
  li.classList.toggle('drop-above', !isBelow);
  li.classList.toggle('drop-below', isBelow);
}
