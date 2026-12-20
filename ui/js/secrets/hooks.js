// The only part of the secrets the app knows about. It listens for a few odd
// clicks and loads the rest of this folder when one happens. To remove every
// secret, delete the folder and the lines that import this file.

const frogs = () => import('./frogs.js');
const FROG_TALK = ['ribbit', 'croak', 'froggy'];

export function initSecrets() {
  // Fetched on press, so the first ribbit is ready by the time of the click.
  document.getElementById('logo').addEventListener('pointerdown', frogs, { once: true });
  let taps = 0;
  document.addEventListener('click', async (e) => {
    const on = (selector) => e.target.closest?.(selector);
    let el;
    if ((el = on('#logo'))) (await frogs()).pokeLogo(el);
    else if (on('#lib-stats')) {
      taps = e.detail > 1 ? taps + 1 : 1;
      if (taps === 3) (await frogs()).releaseFly(document.getElementById('logo'));
    } else if ((el = on('.now-art.frog'))) (await frogs()).dance(el);
    else if ((el = on('.leaf'))) (await import('./names.js')).fireflies(el.closest('.colophon'));
  });
}

/** What to show for a search in frog language, or null for any other word. */
export async function frogTalk(q) {
  return FROG_TALK.includes(q.trim().toLowerCase()) ? (await frogs()).choir() : null;
}
