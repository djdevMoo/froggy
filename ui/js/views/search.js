import { api, h } from '../api.js';
import { frogTalk } from '../secrets/hooks.js';
import { albumTile } from './albums.js';
import { artistTile } from './artists.js';
import { trackList } from './tracklist.js';

export async function searchView({ q }) {
  const r = await api.search(q);
  if (!r.artists.length && !r.albums.length && !r.tracks.length) {
    return (await frogTalk(q)) || h('div', { class: 'empty' }, h('h2', {}, 'Nothing found'), h('p', {}, `No song, artist or album matches “${q}”.`));
  }
  const list = r.tracks.length ? trackList(r.tracks) : null;
  const section = (title, body) => [h('h2', { class: 'section' }, title), body];
  const el = h('div', {},
    h('div', { class: 'view-head' }, h('h1', {}, 'Results'), h('span', { class: 'sub' }, `for “${q}”`)),
    r.artists.length ? section('Artists', h('div', { class: 'grid small' }, r.artists.map(artistTile))) : null,
    r.albums.length ? section('Albums', h('div', { class: 'grid small' }, r.albums.map(albumTile))) : null,
    list && section(r.tracks.length === 300 ? 'Tracks (first 300)' : 'Tracks', list),
  );
  el.mount = list?.mount;
  el.unmount = list?.unmount;
  el.keydown = list?.keydown;
  return el;
}
