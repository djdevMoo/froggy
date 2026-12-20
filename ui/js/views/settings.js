import { api, h, info, latest, toast } from '../api.js';
import { addFolder } from '../library.js';
import { paintRange } from '../nowplaying.js';
import { refresh } from '../router.js';

const BANDS = ['31', '62', '125', '250', '500', '1k', '2k', '4k', '8k', '16k'];
const EQ_PRESETS = {
  Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  Bass: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0],
  Vocal: [-3, -2, -1, 1, 3, 4, 3, 2, 0, -1],
  Treble: [0, 0, 0, 0, 0, 1, 2, 4, 5, 6],
  Loudness: [5, 4, 1, 0, -1, 0, 0, 1, 4, 5],
};

const attempt = (fn) => async (...a) => { try { return await fn(...a); } catch (e) { toast(e); } };

function card(title, text, ...body) {
  return h('section', { class: 'card' }, h('h2', {}, title), text && h('p', { class: 'card-text' }, text), body.flat());
}

function toggle(label, checked, onchange) {
  const input = h('input', { type: 'checkbox' });
  input.checked = checked;
  input.onchange = attempt(() => onchange(input.checked));
  const el = h('label', { class: 'check' }, input, label);
  el.input = input;
  return el;
}

function equalizer(eq) {
  const save = latest(api.setEqualizer);
  const push = () => save({ enabled: eq.enabled, gains: [...eq.gains] });
  const power = toggle('On', eq.enabled, (on) => { eq.enabled = on; push(); });
  const turnOn = () => { eq.enabled = true; power.input.checked = true; };
  const bands = BANDS.map((name, i) => {
    const out = h('span', { class: 'eq-db' });
    const input = h('input', { type: 'range', class: 'range eq-range', min: -12, max: 12, step: 0.5, 'aria-label': `${name} Hz` });
    const el = h('div', { class: 'eq-band' }, out, input, h('span', { class: 'eq-hz' }, name));
    el.update = () => {
      input.value = eq.gains[i];
      out.textContent = `${eq.gains[i] > 0 ? '+' : ''}${eq.gains[i]}`;
      paintRange(input);
    };
    const write = (v) => { eq.gains[i] = v; turnOn(); el.update(); push(); };
    input.addEventListener('input', () => write(Number(input.value)));
    el.addEventListener('dblclick', () => write(0));
    el.update();
    return el;
  });
  const presets = Object.entries(EQ_PRESETS).map(([name, gains]) => h('span', { class: 'chip' }, h('button', {
    onclick: () => { eq.gains = [...gains]; turnOn(); bands.forEach((b) => b.update()); push(); },
  }, name)));
  return [h('div', { class: 'eq-top' }, power, h('div', { class: 'chips' }, presets)), h('div', { class: 'eq' }, bands)];
}

function lastfm(acc) {
  if (acc.username) {
    return [
      h('p', {}, `Connected as ${acc.username}.`),
      toggle('Scrobble what I play', acc.enabled, api.lastfmEnable),
      h('button', { class: 'btn', onclick: attempt(async () => { await api.lastfmDisconnect(); refresh(); }) }, 'Disconnect'),
    ];
  }
  const key = h('input', { type: 'text', class: 'text-input', placeholder: 'API key', value: acc.apiKey, spellcheck: 'false' });
  const secret = h('input', { type: 'password', class: 'text-input', placeholder: acc.hasSecret ? 'Shared secret (saved)' : 'Shared secret' });
  return [
    h('div', { class: 'form-row' }, key, secret,
      h('button', { class: 'btn', onclick: attempt(async () => { await api.lastfmConnect(key.value, secret.value); refresh(); }) }, 'Connect')),
    acc.waiting && h('div', { class: 'form-row' },
      h('span', {}, 'Approve the app in your browser, then:'),
      h('button', { class: 'btn primary', onclick: attempt(async () => { await api.lastfmFinish(); info('Last.fm connected'); refresh(); }) }, 'Finish')),
  ];
}

function folders(lib) {
  return [
    h('ul', { class: 'folder-list' }, lib.folders.map((f) => h('li', {},
      h('span', {}, f.path),
      h('button', {
        class: 'text-btn',
        title: 'Takes its songs out of the library. Your files stay where they are.',
        onclick: attempt(() => api.removeFolder(f.id)),
      }, 'Remove')))),
    h('button', { class: 'btn', onclick: addFolder }, 'Add folder'),
  ];
}

function appearance() {
  const { Look } = window;
  const el = h('div', { class: 'card-body' });
  const pick = (label, key, options) => h('div', { class: 'option' }, h('span', {}, label),
    h('div', { class: 'segmented' }, options.map(([value, text]) =>
      h('button', { class: `seg${Look.get()[key] === value ? ' on' : ''}`, onclick: () => { Look.set({ [key]: value }); draw(); } }, text))));
  const colour = (label, key) => {
    const input = h('input', { type: 'color', class: 'swatch', value: Look.colours()[key], 'aria-label': label });
    input.addEventListener('input', () => Look.set({ [key]: input.value }));
    return h('div', { class: 'option' }, h('span', {}, label), input);
  };
  function draw() {
    const look = Look.get();
    el.replaceChildren(
      h('div', { class: 'themes' }, Look.THEMES.map((t) => {
        const on = look.theme === t.id;
        const ink = Look.variables(t.bg, t.accent).vars['--text'];
        const b = h('button', { class: `theme${on ? ' on' : ''}`, 'aria-pressed': String(on), onclick: () => { Look.set({ theme: t.id, accent: null, bg: null }); draw(); } }, h('i', {}), t.name);
        b.style.cssText = `background:${t.bg};color:${ink}`;
        b.firstChild.style.background = t.accent;
        return b;
      })),
      colour('Accent colour', 'accent'),
      colour('Background', 'bg'),
      pick('Cover size', 'covers', [['small', 'Small'], ['medium', 'Medium'], ['large', 'Large']]),
      pick('Corners', 'corners', [['sharp', 'Sharp'], ['soft', 'Soft'], ['round', 'Round']]),
      toggle('Match the accent to the album that is playing', look.albumColours, (on) => Look.set({ albumColours: on })),
      h('button', { class: 'text-btn', onclick: () => { Look.reset(); draw(); } }, 'Back to the Froggy look'),
    );
  }
  draw();
  return el;
}

export async function settingsView() {
  const [s, lib] = await Promise.all([api.settings(), api.libraryInfo()]);
  const gain = h('select', { class: 'select', 'aria-label': 'Volume levelling' },
    [['off', 'Off'], ['track', 'Per song'], ['album', 'Per album']].map(([v, l]) => h('option', { value: v }, l)));
  gain.value = s.replaygain;
  gain.onchange = attempt(() => api.setReplaygain(gain.value));
  const keys = [['Space', 'Play or pause'], ['← →', 'Back or forward 5 seconds'], ['↑ ↓ Enter', 'Choose and play a track'], ['N', 'Open or close now playing'], ['F11', 'Full screen, in now playing'], ['Ctrl+F', 'Search']];
  const version = await window.__TAURI__.app.getVersion();
  const leaf = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 12 19.500 5.500A10 10 0 1 0 22 12Z" fill="currentColor"/></svg>';
  const foot = h('footer', { class: 'colophon' },
    h('div', { class: 'colophon-line' }, `Froggy ${version}`,
      h('button', { class: 'leaf', tabindex: -1, html: leaf })));
  return h('div', { class: 'settings' },
    h('div', { class: 'view-head' }, h('h1', {}, 'Settings')),
    card('Music folders', null, folders(lib)),
    card('Look', null, appearance()),
    card('Equaliser', null, equalizer(s.equalizer)),
    card('Volume levelling', 'Evens out loud and quiet music using the ReplayGain values in your files. Files without them play unchanged.', gain),
    card('Lyrics', 'Lyrics come from .lrc files next to your songs and from tags. If there are none, Froggy can look them up on lrclib.net, which sends it the song’s title, artist, album and length. Downloaded lyrics are kept in Froggy’s own folder, not with your music.',
      toggle('Look up missing lyrics online', s.lyricsOnline, api.setLyricsOnline),
      h('button', { class: 'text-btn', onclick: attempt(api.openLyricsFolder) }, 'Open lyrics folder')),
    card('Last.fm', 'Keeps a history of what you play. Create a free API account at last.fm/api/account/create and paste its key and secret here. They are stored only on this computer.', lastfm(s.lastfm)),
    card('Keyboard', null, h('dl', { class: 'keys' }, keys.flatMap(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]))),
    foot,
  );
}
