import { api, fmtTime, h, setCover, toast } from '../api.js';
import { icons } from '../icons.js';
import { addFolder } from '../library.js';
import { navigate } from '../router.js';
import { trackList } from './tracklist.js';
import { applyQueueInfo } from '../queue.js';

export function albumTile(a) {
  const art = h('div', { class: 'art' });
  setCover(art, a.coverPath, a.title);
  const fab = h('span', {
    class: 'play-fab',
    title: 'Play album',
    html: icons.play,
    onclick: async (e) => {
      e.stopPropagation();
      try {
        const tracks = await api.albumTracks(a.id);
        applyQueueInfo(await api.playTracks(tracks.map((t) => t.id), 0));
      } catch (err) { toast(err); }
    },
  });
  art.append(fab);
  return h('button', { class: 'tile', onclick: () => navigate({ name: 'album', id: a.id }) },
    art,
    h('div', { class: 't1', title: a.title }, a.title),
    h('div', { class: 't2' }, a.year ? `${a.artist} · ${a.year}` : a.artist),
  );
}

export function emptyLibrary() {
  return h('div', { class: 'empty' },
    h('img', { src: 'img/froggy.svg', alt: '', width: 120, height: 120 }),
    h('h2', {}, 'Welcome to Froggy'),
    h('p', {}, 'Choose the folder your music is in. You can add more folders later in Settings.'),
    h('button', { class: 'btn primary', onclick: addFolder }, 'Choose music folder'),
  );
}

export async function albumsView() {
  const albums = await api.albums();
  if (!albums.length) return emptyLibrary();
  return h('div', {},
    h('div', { class: 'view-head' }, h('h1', {}, 'Albums'), h('span', { class: 'sub' }, `${albums.length} albums`)),
    h('div', { class: 'grid' }, albums.map(albumTile)),
  );
}

export async function albumView({ id }) {
  const [album, tracks] = await Promise.all([api.album(id), api.albumTracks(id)]);
  if (!album) return h('div', { class: 'empty' }, h('h2', {}, 'Album not found'));
  const art = h('div', { class: 'art' });
  setCover(art, album.coverPath, album.title);
  const list = trackList(tracks, { albumMode: true });
  const total = tracks.reduce((s, t) => s + t.durationMs, 0) / 1000;
  const el = h('div', {},
    h('button', { class: 'back', onclick: () => history.back() }, '← Back'),
    h('div', { class: 'album-hero' },
      art,
      h('div', {},
        h('div', { class: 'kicker' }, 'Album'),
        h('h1', {}, album.title),
        h('div', { class: 'meta' },
          h('a', { href: '#', style: 'color:inherit', onclick: (e) => { e.preventDefault(); navigate({ name: 'artist', id: album.artistId }); } }, album.artist),
          album.year ? ` · ${album.year}` : '',
          ` · ${tracks.length} tracks · ${fmtTime(total)}`),
        h('div', { class: 'hero-actions' },
          h('button', { class: 'btn primary', onclick: () => list.playAll() }, 'Play'),
          h('button', { class: 'btn', onclick: () => list.addAll() }, 'Add to queue'),
        ),
      ),
    ),
    list,
  );
  el.mount = list.mount;
  el.unmount = list.unmount;
  el.keydown = list.keydown;
  return el;
}
