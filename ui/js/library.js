// Scanning: the refresh button beside the logo and the progress line.
import { api, listen, toast } from './api.js';
import { icons } from './icons.js';
import { refresh } from './router.js';
import { store, set } from './state.js';

const $ = (id) => document.getElementById(id);

export async function refreshLibrary() {
  const info = await api.libraryInfo();
  set('library', info);
  $('lib-stats').textContent = info.tracks
    ? `${info.tracks.toLocaleString()} tracks · ${info.albums.toLocaleString()} albums`
    : '';
  $('rescan').hidden = !info.folders.length;
  if (info.engineError) toast(`Audio engine unavailable: ${info.engineError}`);
  return info;
}

export async function addFolder() {
  try {
    if (await api.pickFolder()) { await refreshLibrary(); refresh(); }
  } catch (e) { toast(e); }
}

function showScan(p) {
  $('rescan').classList.add('busy');
  $('rescan').title = 'Looking for new music…';
  $('scan-status').hidden = !p.total; // nothing new: the spinning arrows are enough
  $('scan-status').querySelector('.scan-label').textContent = `Adding music… ${p.done.toLocaleString()} / ${p.total.toLocaleString()}`;
  $('scan-status').querySelector('.scan-fill').style.width = p.total ? `${(p.done / p.total) * 100}%` : '0';
}

function hideScan() {
  $('rescan').classList.remove('busy');
  $('rescan').title = 'Look for new music';
  $('scan-status').hidden = true;
}

export async function initLibrary() {
  $('rescan').innerHTML = icons.refresh;
  hideScan();
  $('rescan').onclick = () => {
    if ($('rescan').classList.contains('busy')) return;
    showScan({ done: 0, total: 0 });
    api.rescan().catch((e) => { hideScan(); toast(e); });
  };
  let lastRefresh = 0;
  await listen('library://scan-progress', (p) => {
    showScan(p);
    // Refresh the grid now and then so albums appear while scanning.
    if (p.done > 0 && Date.now() - lastRefresh > 2500 && store.view.name !== 'settings') { lastRefresh = Date.now(); refresh(); }
  });
  await listen('library://scan-done', async (s) => {
    hideScan();
    await refreshLibrary();
    if (s.addedOrUpdated || s.removed || store.view.name === 'settings') refresh();
    if (s.failed) toast(`Scan finished. ${s.failed} file(s) could not be read.`);
  });
  await listen('library://scan-error', (e) => { hideScan(); toast(`Scan failed: ${e}`); });
  await listen('library://changed', async () => { await refreshLibrary(); refresh(); });
  const info = await refreshLibrary();
  if (info.scanning) showScan({ done: 0, total: 0 });
  return info;
}
