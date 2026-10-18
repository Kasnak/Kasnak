// User templates (LB-11, ui-library K3): "Save as template" stores the current design (.kas bytes
// plus a small picture) in the host setting `ui.templates`, so it works on desktop and web alike
// and travels with "Export my Kasnak library" (LB-09). The welcome / new-design flow shows them
// next to the three starter templates; a template opens as a new, unsaved design in a tab.

import { newId } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { documentName } from '../store/store';
import { errorMessage, safeFileStem } from '../lib/format';
import { fromBase64, toBase64 } from './model';
import { libraryStore, loadSettingSafe, saveSettingSafe } from './state';

export const TEMPLATES_SETTING = 'ui.templates';
export const MAX_TEMPLATES = 60;
/** Largest design kept as a template (.kas bytes). */
export const MAX_TEMPLATE_BYTES = 6 * 1024 * 1024;

export interface UserTemplate {
  id: string;
  name: string;
  /** RFC 3339. */
  created: string;
  /** The design as .kas bytes, base64. */
  kas: string;
  /** Small PNG picture (data URL), or null. */
  preview: string | null;
  width_mm: number | null;
  height_mm: number | null;
  colors: number | null;
}

export function sanitizeTemplate(v: unknown): UserTemplate | null {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
  const o = v as Record<string, unknown>;
  if (typeof o.id !== 'string' || !/^[\w-]{1,64}$/.test(o.id)) return null;
  if (typeof o.kas !== 'string' || !o.kas || o.kas.length > (MAX_TEMPLATE_BYTES * 4) / 3 + 8 || !/^[A-Za-z0-9+/=]+$/.test(o.kas)) return null;
  const name = typeof o.name === 'string' ? o.name.trim().slice(0, 80) : '';
  const num = (x: unknown) => (typeof x === 'number' && Number.isFinite(x) && x >= 0 ? x : null);
  const preview = typeof o.preview === 'string' && /^data:image\/(png|jpeg);base64,[A-Za-z0-9+/=]+$/.test(o.preview) && o.preview.length < 2_000_000 ? o.preview : null;
  return {
    id: o.id,
    name: name || 'Template',
    created: typeof o.created === 'string' && o.created.length <= 40 ? o.created : new Date(0).toISOString(),
    kas: o.kas,
    preview,
    width_mm: num(o.width_mm),
    height_mm: num(o.height_mm),
    colors: num(o.colors),
  };
}

export function sanitizeTemplates(v: unknown): UserTemplate[] {
  if (!Array.isArray(v)) return [];
  const seen = new Set<string>();
  const out: UserTemplate[] = [];
  for (const x of v) {
    const t = sanitizeTemplate(x);
    if (t && !seen.has(t.id)) {
      seen.add(t.id);
      out.push(t);
    }
  }
  return out.slice(0, MAX_TEMPLATES);
}

const loaded = new WeakSet<Controller>();

/** Read the saved templates once per app. */
export async function loadTemplates(c: Controller): Promise<void> {
  if (loaded.has(c)) return;
  loaded.add(c);
  const v = await loadSettingSafe<unknown>(c, TEMPLATES_SETTING);
  if (v !== null) libraryStore(c).setState({ templates: sanitizeTemplates(v) });
}

export function setTemplates(c: Controller, list: UserTemplate[]): void {
  const next = sanitizeTemplates(list);
  libraryStore(c).setState({ templates: next });
  void saveSettingSafe(c, TEMPLATES_SETTING, next);
}

/** The template with this name (case-insensitive), if any — saving again replaces it. */
export function templateNamed(list: readonly UserTemplate[], name: string): UserTemplate | undefined {
  const n = name.trim().toLocaleLowerCase();
  return list.find((t) => t.name.toLocaleLowerCase() === n);
}

/** Small picture of the current design (data URL) for the template card. */
export async function designPreview(c: Controller, px = 200): Promise<string | null> {
  try {
    const png = await c.run(() => c.engine.renderPng({ width_px: px, height_px: px, background: null, realistic: false, show_jumps: false, padding_px: 6 }));
    return png.length ? `data:image/png;base64,${toBase64(png)}` : null;
  } catch {
    return null;
  }
}

/** LB-11: save the current design as a template (a template of the same name is replaced). */
export async function saveAsTemplate(c: Controller, name: string, preview: string | null): Promise<boolean> {
  const n = name.trim().slice(0, 80);
  if (!n) return false;
  try {
    const kas = await c.run(() => c.engine.saveKas());
    if (kas.length > MAX_TEMPLATE_BYTES) {
      c.toast('error', c.t('library.templates.tooBig'));
      return false;
    }
    const s = c.store.getState();
    await loadTemplates(c);
    const list = libraryStore(c).getState().templates;
    const old = templateNamed(list, n);
    const tpl: UserTemplate = {
      id: old?.id ?? newId(),
      name: n,
      created: new Date().toISOString(),
      kas: toBase64(kas),
      preview,
      width_mm: s.stats?.width_mm ?? null,
      height_mm: s.stats?.height_mm ?? null,
      colors: s.stats?.distinct_threads ?? null,
    };
    const rest = list.filter((t) => t.id !== tpl.id);
    if (!old && rest.length >= MAX_TEMPLATES) {
      c.toast('error', c.t('library.templates.full', { max: MAX_TEMPLATES }));
      return false;
    }
    setTemplates(c, [tpl, ...rest]);
    c.toast('success', c.t(old ? 'library.templates.replaced' : 'library.templates.saved', { name: n }));
    return true;
  } catch (e) {
    c.toast('error', c.t('errors.save', { message: errorMessage(e) }));
    return false;
  }
}

/** Remove a template; the toast offers Undo. */
export function removeTemplate(c: Controller, id: string): void {
  const list = libraryStore(c).getState().templates;
  const i = list.findIndex((t) => t.id === id);
  if (i < 0) return;
  const removed = list[i];
  setTemplates(
    c,
    list.filter((t) => t.id !== id),
  );
  c.toast('info', c.t('library.templates.removed', { name: removed.name }), {
    label: c.t('library.undo'),
    run: () => {
      const now = libraryStore(c).getState().templates;
      if (now.some((t) => t.id === removed.id)) return;
      const next = now.slice();
      next.splice(Math.min(i, next.length), 0, removed);
      setTemplates(c, next);
    },
  });
}

/** A new design from a template: a tab (or the untouched empty one) with the template's content. */
export async function newFromTemplate(c: Controller, tpl: UserTemplate): Promise<void> {
  let bytes: Uint8Array;
  try {
    bytes = fromBase64(tpl.kas);
  } catch {
    c.toast('error', c.t('library.templates.broken', { name: tpl.name }));
    return;
  }
  c.closeDialog();
  await c.openPicked(`${safeFileStem(tpl.name, 'Template')}.kas`, bytes, null);
}

/** Suggested template name: the document's name. */
export function suggestedTemplateName(c: Controller): string {
  return documentName(c.store.getState(), c.t('app.untitled'));
}
