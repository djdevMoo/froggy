const svg = (body) => `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">${body}</svg>`;

const line = (body) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
const loop = '<path d="M17 3.5 19.5 6 17 8.5M4.5 11V9a3 3 0 0 1 3-3h12M7 20.5 4.5 18 7 15.5M19.5 13v2a3 3 0 0 1-3 3h-12"/>';

export const icons = {
  shuffle: line('<path d="M3 7h3c5 0 6 10 11 10h4M3 17h3c1.7 0 3-1.2 4-2.8M13 9.800C14 8.200 15.300 7 17 7h4M18.500 4.500 21 7l-2.500 2.500M18.500 14.500 21 17l-2.500 2.500"/>'),
  refresh: line('<path d="M19.500 10A8 8 0 0 0 5 7.700L3.500 9.500M3.500 4.500v5h5M4.500 14A8 8 0 0 0 19 16.300l1.500-1.800M20.500 19.500v-5h-5"/>'),
  down: line('<path d="m6 9.500 6 6 6-6"/>'),
  fullscreen: line('<path d="M9 4H4v5M15 4h5v5M9 20H4v-5M15 20h5v-5"/>'),
  windowed: line('<path d="M4 9h5V4M20 9h-5V4M4 15h5v5M20 15h-5v5"/>'),
  repeat: line(loop),
  repeatOne: line(`${loop}<path d="m11 10.700 1.300-.9v4.700"/>`),
  effects: line('<path d="M6 4v7M6 15v5M12 4v3M12 11v9M18 4v9M18 17v3M4 13h4M10 9h4M16 15h4"/>'),
  lyrics: line('<path d="M4 6h10M4 11h7M4 16h5M19 5v10.500M19 5l2.500 1.500"/><circle cx="16.700" cy="15.500" r="2.300"/>'),
  play: svg('<path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.4-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5Z"/>'),
  pause: svg('<rect x="6.5" y="5" width="4" height="14" rx="1.2"/><rect x="13.5" y="5" width="4" height="14" rx="1.2"/>'),
  prev: svg('<path d="M6 5.5a1 1 0 0 1 2 0v13a1 1 0 0 1-2 0v-13Zm3.6 7.36 8.9 5.56a1 1 0 0 0 1.5-.85V6.43a1 1 0 0 0-1.5-.85l-8.9 5.56a1 1 0 0 0 0 1.72Z"/>'),
  next: svg('<path d="M18 5.5a1 1 0 0 0-2 0v13a1 1 0 0 0 2 0v-13Zm-3.6 7.36-8.9 5.56A1 1 0 0 1 4 17.57V6.43a1 1 0 0 1 1.5-.85l8.9 5.56a1 1 0 0 1 0 1.72Z"/>'),
  volume: svg('<path d="M4 9.5h3l4.3-3.6a.6.6 0 0 1 1 .46v11.28a.6.6 0 0 1-1 .46L7 14.5H4a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1Z"/><path d="M15.5 8.5a5 5 0 0 1 0 7M18 6a8.5 8.5 0 0 1 0 12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>'),
  mute: svg('<path d="M4 9.5h3l4.3-3.6a.6.6 0 0 1 1 .46v11.28a.6.6 0 0 1-1 .46L7 14.5H4a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1Z"/><path d="m16 9.5 5 5m0-5-5 5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>'),
  queue: svg('<path d="M4 6h12M4 11h12M4 16h7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><path d="M15 14.2v5.6a.5.5 0 0 0 .76.43l4.5-2.8a.5.5 0 0 0 0-.86l-4.5-2.8a.5.5 0 0 0-.76.43Z"/>'),
};
