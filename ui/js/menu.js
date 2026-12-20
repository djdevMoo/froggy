import { api, h, info, toast } from './api.js';
import { applyQueueInfo } from './queue.js';
import { navigate } from './router.js';

let open = null;
export function closeMenu() {
  open?.remove();
  open = null;
}

/** Right-click menu for a track. */
export function trackMenu(e, track, play) {
  closeMenu();
  const queue = async (first) => {
    applyQueueInfo(await api.enqueue([track.id], first));
    info(first ? `"${track.title}" plays next` : `Queued "${track.title}"`);
  };
  const item = (label, run) =>
    h('button', { class: 'menu-item', onclick: () => { closeMenu(); Promise.resolve(run()).catch(toast); } }, label);
  open = h('div', { class: 'menu' },
    item('Play', play),
    item('Add to queue', () => queue(false)),
    item('Play next', () => queue(true)),
    item('Go to album', () => navigate({ name: 'album', id: track.albumId })),
    item('Show in folder', () => api.showInFolder(track.path)),
  );
  document.body.append(open);
  const { width, height } = open.getBoundingClientRect();
  open.style.left = `${Math.min(e.clientX, innerWidth - width - 8)}px`;
  open.style.top = `${Math.min(e.clientY, innerHeight - height - 8)}px`;
}

window.addEventListener('pointerdown', (e) => { if (open && !open.contains(e.target)) closeMenu(); });
window.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeMenu(); });
window.addEventListener('blur', closeMenu);
