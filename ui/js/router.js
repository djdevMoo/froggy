// In-app navigation with browser history (so Back works) and view lifecycle.
import { toast } from './api.js';
import { store, set } from './state.js';

const routes = {};
let currentEl = null;
let renderSeq = 0;

export function register(name, fn) {
  routes[name] = fn;
}

export function navigate(view, { replace = false } = {}) {
  if (replace) history.replaceState(view, '');
  else history.pushState(view, '');
  render(view);
}

export async function render(view = store.view) {
  const seq = ++renderSeq;
  const root = document.getElementById('view');
  const scrollTop = view === store.view && currentEl ? root.scrollTop : 0; // keep scroll on refresh
  set('view', view);
  for (const b of document.querySelectorAll('.nav-item')) {
    const top = { album: 'albums', artist: 'artists' }[view.name] || view.name;
    b.classList.toggle('active', b.dataset.view === top);
  }
  let el;
  try {
    el = await routes[view.name](view);
  } catch (e) {
    toast(e);
    return;
  }
  if (seq !== renderSeq) return; // a newer navigation won
  currentEl?.unmount?.();
  root.textContent = '';
  root.append(el);
  root.scrollTop = scrollTop;
  currentEl = el;
  el.mount?.();
}

/** Re-render the current view in place (e.g. after a scan). */
export const refresh = () => render(store.view);

export const currentView = () => currentEl;

window.addEventListener('popstate', (e) => render(e.state || { name: 'albums' }));
