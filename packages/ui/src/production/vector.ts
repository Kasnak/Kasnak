// Vector export (OU-11 outlines / stitch lines, AP-05 appliqué cut pieces): SVG or DXF from the
// engine (`exportVector`, optional, feature-detected), mirrored for cutting from the back of the
// fabric when asked. The dialog shows a live SVG preview of exactly what will be written.

import type { Design, VectorExportOptions } from '@kasnak/engine-api';
import { errorMessage, safeFileStem } from '../lib/format';
import type { Controller } from '../store/controller';
import { suggestedStem } from '../store/store';
import { recordExport, savedToast } from './exports';

export function vectorAvailable(c: Controller): boolean {
  return typeof c.engine.exportVector === 'function';
}

export function hasApplique(d: Design | null | undefined): boolean {
  return !!d?.objects.some((o) => o.stitch.type === 'applique');
}

export function vectorFileName(c: Controller, o: VectorExportOptions): string {
  const stem = safeFileStem(suggestedStem(c.store.getState(), c.t('app.untitled')), 'design');
  const suffix = c.t(`prod.vector.fileSuffix.${o.content}`);
  return `${stem}-${suffix}${o.mirror ? `-${c.t('prod.vector.mirroredSuffix')}` : ''}.${o.format}`;
}

/** Bytes of a vector export (null when the engine has none or refuses; the caller shows why). */
export async function vectorBytes(c: Controller, o: VectorExportOptions): Promise<Uint8Array> {
  const fn = c.engine.exportVector;
  if (!fn) throw new Error(c.t('prod.vector.unavailable'));
  return c.run(() => fn.call(c.engine, o));
}

export async function exportVectorFile(c: Controller, o: VectorExportOptions): Promise<boolean> {
  try {
    const data = await vectorBytes(c, o);
    const name = vectorFileName(c, o);
    const saved = await c.root.host.saveFile({
      title: c.t('prod.vector.title'),
      defaultName: name,
      filters: [{ name: o.format.toUpperCase(), extensions: [o.format] }],
      data,
    });
    if (!saved) return false;
    recordExport(c, { name: saved.name, path: saved.path, kind: 'vector', format: o.format });
    savedToast(c, saved.name, saved.path);
    return true;
  } catch (e) {
    c.toast('error', c.t('errors.export', { message: errorMessage(e) }));
    return false;
  }
}
