import { api, listen, toast } from './api.js';
import { store, set, on } from './state.js';
import { register, navigate, currentView } from './router.js';
import { albumsView, albumView } from './views/albums.js';
import { artistsView, artistView } from './views/artists.js';
import { tracksView } from './views/tracks.js';
import { searchView } from './views/search.js';
import { settingsView } from './views/settings.js';
import { initNowPlaying } from './nowplaying.js';
import { initNowScreen, isNowOpen, closeNow, toggleNow, toggleFullscreen } from './nowscreen.js';
import { initQueue, applyQueueInfo } from './queue.js';
import { initEffects } from './effects.js';
import { initLyrics } from './lyrics.js';
import { initLibrary } from './library.js';
import { initSecrets } from './secrets/hooks.js';

register('albums', albumsView);
register('album', albumView);
register('artists', artistsView);
register('artist', artistView);
register('tracks', tracksView);
register('search', searchView);
register('settings', settingsView);

const $ = (id) => document.getElementById(id);

function initSearch() {
  const box = $('search');
  let typing;
  box.addEventListener('input', () => {
    clearTimeout(typing);
    typing = setTimeout(() => {
      const q = box.value.trim();
      const searching = store.view.name === 'search';
      if (q) navigate({ name: 'search', q }, { replace: searching });
      else if (searching) navigate({ name: 'albums' }, { replace: true });
    }, 150);
  });
  // Leaving the results empties the box; going Back to them fills it again.
  on('view', (v) => {
    if (document.activeElement !== box) box.value = v.name === 'search' ? v.q : '';
  });
}

function onKey(e) {
  const search = $('search');
  if (e.key === 'F11') { e.preventDefault(); toggleFullscreen(); return; }
  if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); closeNow(); search.focus(); search.select(); return; }
  if (e.target === search && e.key === 'Escape') { search.value = ''; search.dispatchEvent(new Event('input')); search.blur(); return; }
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  if (e.target.matches('input, select, textarea')) return;
  // The sound panel sits on top and takes Escape first.
  if (e.key === 'Escape' && $('effects').hidden) { closeNow(); return; }
  if (e.target.matches('button') && (e.key === 'Enter' || e.code === 'Space')) return;
  if (!isNowOpen() && currentView()?.keydown?.(e)) { e.preventDefault(); return; }
  if (e.code === 'Space') { e.preventDefault(); api.togglePause().catch(toast); }
  else if (e.key.toLowerCase() === 'n' && !e.repeat) toggleNow();
  else if (e.key === 'ArrowRight') { e.preventDefault(); api.seek(store.player.position + 5).catch(toast); }
  else if (e.key === 'ArrowLeft') { e.preventDefault(); api.seek(Math.max(0, store.player.position - 5)).catch(toast); }
}

async function init() {
  initNowPlaying();
  initQueue();
  initEffects();
  initLyrics();
  initSearch();
  initNowScreen();
  initSecrets();

  for (const b of document.querySelectorAll('.nav-item')) {
    b.onclick = () => navigate({ name: b.dataset.view });
  }
  // Before the effects panel's own listener hides it on Escape.
  window.addEventListener('keydown', onKey, true);
  // Buttons should not keep focus (Space would re-trigger them).
  document.addEventListener('mouseup', (e) => e.target.closest('button, input[type=range]')?.blur());

  await listen('player://state', (s) => set('player', s));
  await listen('player://track-changed', ({ index, track }) => {
    set('player', { ...store.player, index });
    set('current', track);
  });
  await listen('player://error', (msg) => toast(msg));

  const info = await initLibrary();
  if (!info.engineError) applyQueueInfo(await api.queue());
  navigate({ name: 'albums' }, { replace: true });
}

init().catch((e) => toast(e));
