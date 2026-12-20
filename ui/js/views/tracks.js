import { api, h } from '../api.js';
import { emptyLibrary } from './albums.js';
import { trackList } from './tracklist.js';

export async function tracksView() {
  const tracks = await api.tracks();
  if (!tracks.length) return emptyLibrary();
  const list = trackList(tracks, { sortable: true });
  const el = h('div', {},
    h('div', { class: 'view-head' },
      h('h1', {}, 'Tracks'),
      h('span', { class: 'sub' }, `${tracks.length} tracks`)),
    list,
  );
  el.mount = list.mount;
  el.unmount = list.unmount;
  el.keydown = list.keydown;
  return el;
}
