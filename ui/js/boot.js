// Themes. A plain script in <head>, so the colours are there before the first
// paint. Everything else in the app derives from --bg, --text and --accent.
(() => {
  const KEY = 'froggy.look';
  const THEMES = [
    { id: 'froggy', name: 'Froggy', bg: '#0d1410', accent: '#7ccf5f' },
    { id: 'lagoon', name: 'Lagoon', bg: '#0b1317', accent: '#3fc7c0' },
    { id: 'midnight', name: 'Midnight', bg: '#0d1018', accent: '#7aa7ff' },
    { id: 'dusk', name: 'Dusk', bg: '#130f1a', accent: '#b493ff' },
    { id: 'lotus', name: 'Lotus', bg: '#170f14', accent: '#f58fb6' },
    { id: 'campfire', name: 'Campfire', bg: '#0e0f11', accent: '#e8a36b' },
    { id: 'moonlight', name: 'Moonlight', bg: '#101112', accent: '#e4e6e8' },
    { id: 'lilypad', name: 'Lily pad', bg: '#f2f6ec', accent: '#3d8b37' },
  ];
  const HIDDEN = [{ id: 'golden', name: 'Golden Frog', bg: '#15110a', accent: '#f2c14e' }];
  for (const t of HIDDEN) if (localStorage.getItem(`froggy.theme.${t.id}`)) THEMES.push(t);
  const DEFAULTS = { theme: 'froggy', accent: null, bg: null, covers: 'medium', corners: 'soft', albumColours: false };
  const COVERS = { small: '132px', medium: '168px', large: '224px' };
  const CORNERS = { sharp: '2px', soft: '10px', round: '20px' };

  const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const hex = (c) => '#' + c.map((v) => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, '0')).join('');
  const mix = (a, b, t) => { const x = rgb(a), y = rgb(b); return hex(x.map((v, i) => v + (y[i] - v) * t)); };
  const lum = (h) => {
    const [r, g, b] = rgb(h).map((v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contrast = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  /** Nudges a colour towards `to` until it is readable on `bg`. */
  const readable = (colour, bg, to, ratio = 4.5) => {
    for (let t = 0; t <= 1; t += 0.05) { const c = mix(colour, to, t); if (contrast(c, bg) >= ratio) return c; }
    return to;
  };
  const isHex = (v) => /^#[0-9a-f]{6}$/i.test(v || '');

  function load() {
    try { return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY)) }; } catch { return { ...DEFAULTS }; }
  }

  /** CSS variables for a background and accent; also used for album colours. */
  function variables(bg, accent) {
    const dark = contrast(bg, '#ffffff') >= contrast(bg, '#000000');
    const text = dark ? mix('#ffffff', bg, 0.07) : mix('#000000', bg, 0.1);
    return {
      dark,
      vars: {
        '--bg': bg,
        '--text': text,
        '--accent': accent,
        '--accent-text': readable(accent, bg, text),
        '--accent-ink': contrast(accent, '#0c140f') >= contrast(accent, '#ffffff') ? '#0c140f' : '#ffffff',
        '--shadow': dark ? 'rgb(0 0 0 / .45)' : 'rgb(30 45 30 / .18)',
      },
    };
  }

  let look = load();
  let albumAccent = null;
  let shown = null;

  function current() {
    const t = THEMES.find((x) => x.id === look.theme) || THEMES[0];
    return { bg: isHex(look.bg) ? look.bg : t.bg, accent: isHex(look.accent) ? look.accent : t.accent };
  }

  function apply() {
    const { bg, accent } = current();
    const { dark, vars } = variables(bg, (look.albumColours && albumAccent) || accent);
    const root = document.documentElement;
    for (const [k, v] of Object.entries(vars)) root.style.setProperty(k, v);
    root.style.setProperty('--tile', COVERS[look.covers] || COVERS.medium);
    root.style.setProperty('--radius', CORNERS[look.corners] || CORNERS.soft);
    root.style.colorScheme = dark ? 'dark' : 'light';
    if (shown !== dark) {
      shown = dark;
      window.__TAURI__?.window.getCurrentWindow().setTheme(dark ? 'dark' : 'light').catch(() => {});
    }
  }

  window.Look = {
    THEMES,
    get: () => ({ ...look }),
    colours: current,
    set(patch) {
      look = { ...look, ...patch };
      try { localStorage.setItem(KEY, JSON.stringify(look)); } catch { /* keeps working, just not saved */ }
      apply();
    },
    /** Adds a theme that has to be found first. */
    unlock(id) {
      const t = HIDDEN.find((x) => x.id === id);
      if (!t || THEMES.includes(t)) return;
      localStorage.setItem(`froggy.theme.${id}`, '1');
      THEMES.push(t);
    },
    reset() { this.set({ ...DEFAULTS }); },
    setAlbumAccent(accent) { albumAccent = accent; if (look.albumColours) apply(); },
    variables, mix, contrast, readable,
  };
  apply();
})();
