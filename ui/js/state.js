// Tiny shared store with change subscriptions.
const listeners = new Map();

export const store = {
  player: { paused: true, idle: true, position: 0, duration: 0, volume: 80, index: -1, speed: 1, shuffle: false, repeat: 'off' },
  queue: [],
  queued: [], // per queue entry: added by hand
  quality: null, // format and bitrate of the current file
  library: null, // folders and counts
  current: null, // track object currently playing
  view: { name: 'albums' },
  drawer: null, // 'queue' | 'lyrics' | null
  effects: null, // { effects, remembered }
};

export function on(key, fn) {
  if (!listeners.has(key)) listeners.set(key, new Set());
  listeners.get(key).add(fn);
  return () => listeners.get(key).delete(fn);
}

export function set(key, value) {
  store[key] = value;
  for (const fn of listeners.get(key) || []) fn(value);
}
