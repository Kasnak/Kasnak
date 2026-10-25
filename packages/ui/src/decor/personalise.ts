// File ▸ "Personalise names…" (LT-23): hands the current design, saved as .kas bytes like the
// autosave does, to the host's personalisation mode (`HostApi.openPersonalise`, web); the editor
// keeps its document. Offered only when the host has the call.

import { errorMessage } from '../lib/format';
import type { Controller } from '../store/controller';
import { documentName } from '../store/store';

export function personaliseAvailable(c: Controller): boolean {
  return typeof c.root.host.openPersonalise === 'function';
}

export async function openPersonalise(c: Controller): Promise<boolean> {
  const host = c.root.host;
  const open = host.openPersonalise;
  if (!open) return false;
  try {
    const bytes = await c.run(() => c.engine.saveKas());
    await open.call(host, bytes, documentName(c.store.getState(), c.t('app.untitled')));
    return true;
  } catch (e) {
    c.toast('error', c.t('decor.personalise.failed', { message: errorMessage(e) }));
    return false;
  }
}
