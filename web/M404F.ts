/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the M404F FIR (Finite Impulse Response) Filter (DSP (Digital Signal Processing) audit 2026-12-13,
 * issue #143; was FIR), one module wide:
 *
 *   red screen   what runs (LP / HP and its taps, or the import's name) over the latency it adds, milliseconds
 *   TYPE         LP · HP (the designer: linear phase, windowed sinc) · `IMP` (the imported coefficients)
 *   `FREQ`       the designer's cut-off frequency (−6 decibels), 10 hertz … 22 kilohertz
 *   TAPS         15 … 16383 (odd)               β   the Kaiser window: 0 (sharp, ripple) … 14 (deep stop band)
 *   GAIN         −24 … +24 decibels
 *   IMPORT       the white key: coefficients from a file (text: a number a line or a row; WAV (Waveform Audio File
 *                Format): its first channel)
 *   FIR          the bottom row, as on the M466L / M466C / M466D: the name letter over letter, the red key, a wire
 *                and the lamp (lit: filtering); out: straight through, no latency
 *
 * The DSP is this repository's rust/ (wbs-fir-filter), the insert "M404F" in Ward-Beck-Plugin-Core/inserts, run by the
 * Audio Tap (/api/racks). Why a separate file: each module face has its own file. Used by: index.ts.
 */

import type { InsertFace, Panel, Setting } from '../../src/modules/insert-rack';
import { racks } from '../../src/audio/engine/racks';
import { dotName } from '../../src/views/xtm/lib/dot-name';
import { inRowHeight } from '../../src/modules/insert-kit';

/** One module width and its centre, millimetres. */
const WIDTH = 55.49, CENTRE = WIDTH / 2;
/** The left and right columns. */
const LEFT = 15, RIGHT = 41;
/** The panel's top and bottom, millimetres, and the height of its IN row (the kit's, as on the M466 parts). */
const PANEL_EDGES = { top: 196, bottom: 20 }, FOOT = inRowHeight(PANEL_EDGES);
/** The key and the lamp of the bottom row: where the M466L / M466C / M466D have them (Compressor.WBSps.ca M466parts.ts). */
const KEY = 16.5, LAMP = 39;

/** The M404F panel. Why: the faces are data (src/modules/insert-face.ts). */
const PANEL: Panel = {
  width: WIDTH, ...PANEL_EDGES,
  items: [
    { kind: 'html', key: 'screen', at: [CENTRE, 181], width: 48 },
    { kind: 'knob', key: 'type', label: 'TYPE', values: ['lp', 'hp', 'import'], at: [LEFT, 154], diameter: 11, minimum: 0, maximum: 2, step: 1, ticks: 3, arc: [-60, 60],
      fmt: (position) => ['LOW PASS', 'HIGH PASS', 'IMPORTED'][Math.round(position)] ?? '', scale: [[0, 'LP'], [1, 'HP'], [2, 'IMP']], small: true },
    { kind: 'text', at: [LEFT, 144], text: 'TYPE' },
    { kind: 'knob', key: 'beta', label: 'β (Kaiser window)', at: [RIGHT, 154], diameter: 11, flute: true, minimum: 0, maximum: 14, step: 0.1, ticks: 5,
      scale: [[0, '0'], [7, '7'], [14, '14']], small: true },
    { kind: 'text', at: [RIGHT, 144], text: 'β' },
    { kind: 'knob', key: 'hz', label: 'FREQ', at: [CENTRE, 124], diameter: 18, barrel: true, minimum: 10, maximum: 22000, log: true, unit: 'Hz', ticks: 8,
      scale: [[10, '10'], [100, '100'], [1000, '1k'], [10000, '10k'], [22000, '22k']] },
    { kind: 'text', at: [CENTRE, 104], text: 'FREQ Hz' },
    { kind: 'knob', key: 'taps', label: 'TAPS', at: [LEFT, 89], diameter: 11, minimum: 15, maximum: 16383, log: true, step: 2, ticks: 5,
      scale: [[15, '15'], [255, '255'], [16383, '16k']], small: true },
    { kind: 'text', at: [LEFT, 75.5], text: 'TAPS' },
    { kind: 'knob', key: 'gain_db', label: 'GAIN', at: [RIGHT, 89], diameter: 11, cap: 'red', minimum: -24, maximum: 24, step: 0.5, unit: 'dB', ticks: 5,
      scale: [[-24, '-24'], [0, '0'], [24, '+24']], small: true },
    { kind: 'text', at: [RIGHT, 75.5], text: 'GAIN dB' },
    { kind: 'html', key: 'import', at: [CENTRE, 56], width: 16 },
    // The IN key as the M466's (user, 2026-12-13: "the in should be like the m466 and say FIR and have the bottom to
    // the right at the bottom"): FIR letter over letter, the red key, a wire to the lamp at the right, on the kit's row.
    { kind: 'text', at: [8, FOOT], text: 'FIR', size: 2.3, down: true },
    { kind: 'wire', from: [KEY, FOOT], to: [LAMP, FOOT] },
    { kind: 'push', key: 'insert', label: 'FIR (in / out; lit: filtering)', at: [KEY, FOOT], diameter: 8.8, colour: 'red' },
    { kind: 'led', label: 'FIR', at: [LAMP, FOOT], colour: 'red', meter: 'lamp', when: ['insert'] },
  ],
};

/** Gives the base64 of a file's bytes. Why: a WAV goes to the Tap inside JSON (JavaScript Object Notation). */
function base64(contents: ArrayBuffer): string {
  const bytes = new Uint8Array(contents);
  let text = '';
  for (let start = 0; start < bytes.length; start += 0x8000) text += String.fromCharCode(...bytes.subarray(start, start + 0x8000));
  return btoa(text);
}

/** Opens a file picker for module `id` and sends the file's coefficients (text or WAV). Why: the IMPORT key. */
export function importFile(id: string): void {
  const pick = document.createElement('input');
  pick.type = 'file';
  pick.accept = '.txt,.csv,.dat,.wav,text/plain,audio/wav';
  pick.onchange = async () => {
    const file = pick.files?.[0];
    if (!file) return;
    const wav = /\.wav$/i.test(file.name) || file.type.includes('wav');
    const name = file.name.replace(/\.[^.]+$/, '').toUpperCase().slice(0, 16);
    const why = racks.set(id, wav ? { wav: base64(await file.arrayBuffer()), name, type: 'import' } : { coefs: await file.text(), name, type: 'import' });
    if (why) console.warn(`M404F ${id}: ${why}`);
  };
  pick.click();
}

/** Makes an M404F face with id `id`. Why: the FIR rack puts several. */
export function makeFirFilterFace(id: string): InsertFace {
  return {
    id, label: 'FIR FILTER', groups: [], panel: PANEL,
    html: (settings: Record<string, Setting>) => {
      const type = String(settings.type ?? 'lp');
      const what = type === 'import' ? String(settings.name || 'IMPORT') : `${type.toUpperCase()} ${settings.running ?? settings.taps ?? ''}`;
      const latency = `LAT ${(+(settings.latency_ms ?? 0)).toFixed(2)}`;
      return {
        screen: `<div class="fir-screen" title="latency ${settings.latency_ms ?? 0} ms (one block), the filter's own delay ${settings.delay_ms ?? 0} ms">${dotName(what, 10, 'fir-dm')}${dotName(latency, 10, 'fir-dm')}</div>`,
        import: `<button type="button" class="fir-import" data-fir-import="${id}" title="IMPORT: coefficients from a file (text or WAV, at most 16384)">IMPORT</button>`,
      };
    },
  };
}
