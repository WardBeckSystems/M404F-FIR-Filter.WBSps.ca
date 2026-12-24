/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The M404F FIR (Finite Impulse Response) Filter's face (M404F.ts). It stands in PROCESSING → FILTERS, rack 5 (user, 2026-12-13: "this should
 * be in the filters"); the XTM (Ward-Beck XTM console) shell's src/views/filters-view.ts assembles the rack.
 *
 * Why its own repository: every module its own repository, face and DSP (Digital Signal Processing) together (user,
 * 2026-12-13: "each deserves its own repository").
 */

import { importFile } from './M404F';

export { makeFirFilterFace, importFile } from './M404F';

/** True once the IMPORT keys are listened to. */
let wired = false;
/**
 * Listens to every IMPORT key of the page (one listener). Why: the faces are drawn again often; one delegated
 * listener needs no wiring per face.
 */
export function wireImport(): void {
  if (wired) return;
  wired = true;
  document.addEventListener('click', (clickEvent) => {
    const importKey = (clickEvent.target as HTMLElement).closest<HTMLElement>('[data-fir-import]');
    if (importKey) importFile(importKey.dataset.firImport!);
  });
}
