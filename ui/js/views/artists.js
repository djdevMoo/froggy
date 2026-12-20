import { api, h, setCover } from '../api.js';
import { navigate } from '../router.js';
import { albumTile, emptyLibrary } from './albums.js';

export function artistTile(a) {
  const art = h('div', { class: 'art' });
  setCover(art, a.coverPath, a.name);
  const n = (count, word) => `${count} ${word}${count === 1 ? '' : 's'}`;
  return h('button', { class: 'tile round', onclick: () => navigate({ name: 'artist', id: a.id }) },
    art,
    h('div', { class: 't1', title: a.name }, a.name),
    h('div', { class: 't2' }, `${n(a.albumCount, 'album')} · ${n(a.trackCount, 'track')}`),
  );
}

export async function artistsView() {
  const artists = await api.artists();
  if (!artists.length) return emptyLibrary();
  return h('div', {},
    h('div', { class: 'view-head' }, h('h1', {}, 'Artists'), h('span', { class: 'sub' }, `${artists.length} artists`)),
    h('div', { class: 'grid' }, artists.map(artistTile)),
  );
}

export async function artistView({ id }) {
  const [artists, albums] = await Promise.all([api.artists(), api.albums(id)]);
  const artist = artists.find((a) => a.id === id);
  return h('div', {},
    h('button', { class: 'back', onclick: () => history.back() }, '← Back'),
    h('div', { class: 'view-head' },
      h('h1', {}, artist ? artist.name : 'Artist'),
      h('span', { class: 'sub' }, `${albums.length} album${albums.length === 1 ? '' : 's'}`)),
    h('div', { class: 'grid' }, albums.map(albumTile)),
  );
}
