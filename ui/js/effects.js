import { api, h, info, latest, listen, toast } from './api.js';
import { icons } from './icons.js';
import { paintRange } from './nowplaying.js';
import { store, on, set } from './state.js';

const $ = (id) => document.getElementById(id);
const NORMAL = { speed: 1, pitchMode: 'tape', pitchSemitones: 0, reverb: null };
const BUILTIN = [
  { name: 'Normal', effects: NORMAL },
  { name: 'Slowed + Reverb', effects: { ...NORMAL, speed: 0.85, reverb: { room: 'hall', wet: 0.35, decay: 1 } } },
  { name: 'Nightcore', effects: { ...NORMAL, speed: 1.25 } },
  { name: 'Daycore', effects: { ...NORMAL, speed: 0.75, reverb: { room: 'plate', wet: 0.45, decay: 1 } } },
];

const near = (a, b) => Math.abs(a - b) < 0.005;
function same(a, b) {
  return near(a.speed, b.speed) && a.pitchMode === b.pitchMode && near(a.pitchSemitones, b.pitchSemitones)
    && !a.reverb === !b.reverb
    && (!a.reverb || (a.reverb.room === b.reverb.room && near(a.reverb.wet, b.reverb.wet) && near(a.reverb.decay, b.reverb.decay)));
}

let fx = NORMAL; // what the panel shows
let lastReverb = { room: 'hall', wet: 0.35, decay: 1 };
let presets = [];
let controls = {};

const send = latest(async ({ effects, live }) => {
  if (live) return api.previewEffects(effects);
  // Keep showing the newest slider position, not the one just confirmed.
  set('effects', { ...(await api.setEffects(effects)), effects: fx });
});

/** `live` is for slider drags: heard at once, settled and saved on release. */
function change(patch, live = false) {
  fx = { ...fx, ...patch };
  if (fx.reverb) lastReverb = fx.reverb;
  show();
  send({ effects: fx, live });
}

function slider(label, opts, read, write, format) {
  const out = h('span', { class: 'fx-value' });
  const input = h('input', { class: 'range', type: 'range', 'aria-label': label, min: opts.min, max: opts.max, step: opts.step });
  input.addEventListener('input', () => write(Number(input.value), true));
  input.addEventListener('change', () => write(Number(input.value)));
  const el = h('div', { class: 'fx-row', ondblclick: () => write(opts.default), title: 'Double-click to reset' },
    h('span', { class: 'fx-label' }, label), input, out);
  el.update = () => {
    const v = read();
    input.value = v;
    out.textContent = format(v);
    paintRange(input);
  };
  return el;
}

function segmented(options, read, write) {
  const buttons = options.map(([value, label, title]) =>
    h('button', { class: 'seg', title, onclick: () => write(value) }, label));
  const el = h('div', { class: 'segmented' }, buttons);
  el.update = () => buttons.forEach((b, i) => b.classList.toggle('on', options[i][0] === read()));
  return el;
}

function fillRooms(rooms) {
  controls.room.replaceChildren(h('option', { value: '' }, 'No reverb'), ...rooms.map((r) => h('option', { value: r.id }, r.name)));
}

function build(rooms) {
  const setReverb = (patch, live) => change({ reverb: { ...(fx.reverb || lastReverb), ...patch } }, live);
  const reverb = () => fx.reverb || lastReverb;
  const percent = (v) => `${Math.round(v * 100)}%`;
  controls = {
    speed: slider('Speed', { min: 0.5, max: 2, step: 0.01, default: 1 },
      () => fx.speed, (speed, live) => change({ speed }, live), (v) => `${v.toFixed(2)}×`),
    mode: segmented([
      ['tape', 'Tape', 'Pitch follows speed, like a record'],
      ['locked', 'Keep pitch', 'Speed changes, pitch stays'],
    ], () => fx.pitchMode, (pitchMode) => change({ pitchMode })),
    pitch: slider('Pitch', { min: -12, max: 12, step: 0.5, default: 0 },
      () => fx.pitchSemitones, (pitchSemitones, live) => change({ pitchSemitones }, live), (v) => `${v > 0 ? '+' : ''}${v} st`),
    wet: slider('Amount', { min: 0, max: 1, step: 0.01, default: 0.35 }, () => reverb().wet, (wet, live) => setReverb({ wet }, live), percent),
    decay: slider('Size', { min: 0.2, max: 1, step: 0.05, default: 1 }, () => reverb().decay, (decay, live) => setReverb({ decay }, live), percent),
  };

  const room = h('select', { class: 'select', 'aria-label': 'Room' });
  room.onchange = () => (room.value ? setReverb({ room: room.value }) : change({ reverb: null }));
  room.update = () => {
    room.value = fx.reverb?.room || '';
    for (const c of [controls.wet, controls.decay]) c.classList.toggle('off', !fx.reverb);
    // The size of a recorded room is fixed.
    controls.decay.hidden = !!fx.reverb?.room.startsWith('custom:');
  };
  controls.room = room;
  fillRooms(rooms);

  const chips = h('div', { class: 'chips' });
  chips.update = () => {
    chips.replaceChildren(...[...BUILTIN, ...presets].map((p) =>
      h('span', { class: `chip${same(p.effects, fx) ? ' on' : ''}` },
        h('button', { onclick: () => change(p.effects) }, p.name),
        presets.includes(p) && h('button', {
          class: 'chip-x',
          title: 'Delete preset',
          onclick: async () => { try { presets = await api.deletePreset(p.name); show(); } catch (e) { toast(e); } },
        }, '✕'))));
  };
  controls.chips = chips;

  const name = h('input', { type: 'text', class: 'text-input', placeholder: 'Save as preset…', maxlength: 40, 'aria-label': 'Preset name' });
  const save = async () => {
    try { presets = await api.savePreset(name.value); name.value = ''; show(); } catch (e) { toast(e); }
  };
  name.addEventListener('keydown', (e) => { if (e.key === 'Enter') save(); });

  const remember = h('input', { type: 'checkbox' });
  controls.remember = h('label', { class: 'check' }, remember, 'Remember for this song');
  controls.remember.update = () => {
    remember.checked = !!store.effects?.remembered;
    remember.disabled = !store.current;
  };
  remember.onchange = async () => {
    try { set('effects', await api.rememberEffects(remember.checked)); } catch (e) { toast(e); controls.remember.update(); }
  };

  // Exporting starts with this button and nowhere else.
  const exportBtn = h('button', { class: 'btn', title: 'Save this song with its effects as a FLAC or MP3 file' }, 'Export…');
  let exporting = false;
  exportBtn.onclick = async () => {
    if (exporting) { api.cancelExport().catch(toast); return; }
    exportBtn.disabled = true;
    exporting = true; // a short export may finish before the call returns
    try {
      if (!(await api.exportCurrent())) exporting = false;
    } catch (e) { exporting = false; toast(e); }
    exportBtn.disabled = !store.current;
  };
  listen('export://progress', (f) => { if (exporting) exportBtn.textContent = `Cancel ${Math.round(f * 100)}%`; });
  listen('export://done', ({ path, error }) => {
    exporting = false;
    exportBtn.textContent = 'Export…';
    if (error) toast(error);
    else if (path) info(`Saved ${path.split('\\').pop()}`, { label: 'Show in folder', run: () => api.showInFolder(path).catch(toast) });
  });
  exportBtn.update = () => { if (!exporting) exportBtn.disabled = !store.current; };
  controls.exportBtn = exportBtn;

  $('effects').replaceChildren(
    chips,
    h('div', { class: 'fx-block' }, controls.speed, controls.mode, controls.pitch),
    h('div', { class: 'fx-block' },
      h('div', { class: 'fx-row' }, h('span', { class: 'fx-label' }, 'Reverb'), room,
        h('button', { class: 'text-btn', title: 'Opens a folder: .wav impulse responses in it become rooms', onclick: () => api.openRoomsFolder().catch(toast) }, 'Add…')),
      controls.wet, controls.decay),
    h('div', { class: 'fx-foot' },
      h('div', { class: 'fx-save' }, name, h('button', { class: 'text-btn', onclick: save }, 'Save')),
      controls.remember, exportBtn),
  );
}

function show() {
  for (const c of Object.values(controls)) c.update();
  // Lit while the sound is changed, so a forgotten effect is easy to spot.
  $('btn-effects').classList.toggle('active', !same(fx, NORMAL) || !$('effects').hidden);
}

export async function toggleEffects() {
  const panel = $('effects');
  panel.hidden = !panel.hidden;
  show();
  if (panel.hidden) return;
  // Files added to the rooms folder show up the next time the panel opens.
  try { fillRooms(await api.rooms()); show(); } catch (e) { toast(e); }
}

export async function initEffects() {
  const panel = $('effects');
  $('btn-effects').innerHTML = icons.effects;
  $('btn-effects').onclick = toggleEffects;
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !panel.hidden) { panel.hidden = true; show(); }
  });
  try {
    presets = await api.presets();
    build(await api.rooms());
    on('effects', (i) => { fx = i.effects; if (fx.reverb) lastReverb = fx.reverb; show(); });
    on('current', show);
    await listen('player://effects', (i) => set('effects', i));
    set('effects', await api.effects());
  } catch (e) { toast(e); }
}
