// ui-lettering (K4) document commands: each is one labelled undo step (or one engine change).

import type { Envelope, Format, KObject, NamedFile, Roster, TextSpec } from '@kasnak/engine-api';
import { FORMATS } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { selectedObjects } from '../store/store';
import { cmdLabel } from '../app/labels';
import { errorMessage, safeFileStem } from '../lib/format';
import { documentName } from '../store/store';
import { roundEnvelope } from './envelope';
import { resetOverrides } from './glyphs';
import { createZip, uniqueNames } from './zip';
import { LETTERING_SETTINGS } from './state';

// ----- selection helpers -------------------------------------------------------------------------

export function selectedTexts(s: AppState): KObject[] {
  return selectedObjects(s).filter((o) => o.shape.type === 'text');
}

/** The one selected, unlocked text object (letters tool, character picker). */
export function singleText(s: AppState): KObject | null {
  if (s.selection.length !== 1) return null;
  const o = s.design?.objects.find((x) => x.id === s.selection[0]);
  return o && o.shape.type === 'text' && !o.locked ? o : null;
}

/** The one selected, unlocked object (envelope tool). */
export function singleObject(s: AppState): KObject | null {
  if (s.selection.length !== 1) return null;
  const o = s.design?.objects.find((x) => x.id === s.selection[0]);
  return o && !o.locked ? o : null;
}

/** Text spec mutator for `updateObjects` (non-text objects are left as they are). */
export function withSpec(mut: (spec: TextSpec) => TextSpec): (o: KObject) => KObject {
  return (o) => (o.shape.type === 'text' ? { ...o, shape: { ...mut(o.shape), type: 'text' } } : o);
}

// ----- guides (OS-13) ----------------------------------------------------------------------------

export function canToggleGuide(s: AppState): boolean {
  return selectedObjects(s).some((o) => !o.locked);
}

/** Make the selection guides (shown and printed, never stitched) — or stitched again when all are guides. */
export function toggleGuide(c: Controller): Promise<boolean> {
  const sel = selectedObjects(c.store.getState()).filter((o) => !o.locked);
  if (!sel.length) return Promise.resolve(false);
  const makeGuide = !sel.every((o) => o.guide);
  return c.updateObjects(
    sel.map((o) => o.id),
    (o) => {
      const n = { ...o };
      if (makeGuide) n.guide = true;
      else delete n.guide;
      return n;
    },
    cmdLabel(makeGuide ? 'lettering.cmd.makeGuide' : 'lettering.cmd.makeStitched'),
  );
}

// ----- envelopes (LT-11, AR-21) --------------------------------------------------------------------

export function setEnvelope(c: Controller, ids: string[], env: Envelope | null, label = 'lettering.cmd.envelope'): Promise<boolean> {
  return c.updateObjects(
    ids,
    (o) => {
      const n = { ...o };
      if (env) n.envelope = roundEnvelope(env);
      else delete n.envelope;
      return n;
    },
    cmdLabel(env ? label : 'lettering.cmd.removeEnvelope'),
    { endPreview: true },
  );
}

// ----- letters (LT-10) --------------------------------------------------------------------------------

export function resetLetters(c: Controller, id: string, indices: number[] | null): Promise<boolean> {
  return c.updateObjects([id], withSpec((s) => resetOverrides(s, indices)), cmdLabel(indices === null ? 'lettering.cmd.resetAllLetters' : 'lettering.cmd.resetLetter'), { endPreview: true });
}

// ----- convert to objects (LT-18, AR-14 for text) ------------------------------------------------------

export function canConvertText(c: Controller, s: AppState): boolean {
  return typeof c.engine.textToObjects === 'function' && selectedTexts(s).some((o) => !o.locked);
}

/** Replace the selected texts by their letters as ordinary objects (one engine change each); the new objects are selected. */
export async function convertTextToObjects(c: Controller): Promise<boolean> {
  const e = c.engine;
  if (!e.textToObjects) return false;
  const texts = selectedTexts(c.store.getState()).filter((o) => !o.locked);
  if (!texts.length) return false;
  const before = new Set(c.store.getState().design?.objects.map((o) => o.id) ?? []);
  let ok = true;
  for (const t of texts) ok = (await c.applyEngineChange((eng) => eng.textToObjects!(t.id))) && ok;
  await c.settled();
  const fresh = (c.store.getState().design?.objects ?? []).filter((o) => !before.has(o.id)).map((o) => o.id);
  if (fresh.length) c.select(fresh, { exact: true });
  if (ok) c.toast('success', c.t('lettering.convert.done', { count: fresh.length }));
  return ok;
}

// ----- personalisation (LT-22) -------------------------------------------------------------------------

export function setPlaceholder(c: Controller, id: string, column: string | null): Promise<boolean> {
  return c.updateObjects(
    [id],
    withSpec((s) => {
      const n = { ...s };
      if (column && column.trim()) n.placeholder = column.trim();
      else delete n.placeholder;
      return n;
    }),
    cmdLabel(column ? 'lettering.cmd.placeholder' : 'lettering.cmd.noPlaceholder'),
  );
}

/** Store the roster (one undo step). */
export function saveRoster(c: Controller, roster: Roster | null, label = 'lettering.cmd.roster'): Promise<boolean> {
  return c.exec((d) => {
    const cur = d.roster ?? null;
    if (JSON.stringify(cur) === JSON.stringify(roster)) return null;
    return c.batch([{ type: 'set_roster', roster }], cmdLabel(label));
  });
}

/**
 * ui-fn (arrange/digitize): the engine's roster export refusals (crates/kasnak-engine/src/roster.rs,
 * English only) in the interface language; other messages are shown as they are.
 */
export const ROSTER_REFUSALS: [RegExp, 'noRows' | 'noPlaceholder' | 'noStitches'][] = [
  [/has no roster rows to export/, 'noRows'],
  [/no text object is a placeholder for a roster column/, 'noPlaceholder'],
  [/the roster rows have no stitches/, 'noStitches'],
];

export function rosterRefusal(c: Pick<Controller, 't'>, message: string): string {
  const hit = ROSTER_REFUSALS.find(([re]) => re.test(message));
  return hit ? c.t(`lettering.roster.refusals.${hit[1]}`) : message;
}

/** Write the roster's machine files: into a folder (desktop), one file, or one ZIP download. */
export async function exportRoster(c: Controller, format: Format, combined: boolean): Promise<boolean> {
  const e = c.engine;
  if (!e.exportRoster) return false;
  const s = c.store.getState();
  const colorway = s.productionDoc.colorway;
  let files: NamedFile[];
  try {
    files = await e.exportRoster(format, colorway === null ? { combined } : { combined, colorway });
  } catch (err) {
    c.toast('error', c.t('lettering.roster.exportFailed', { message: rosterRefusal(c, errorMessage(err)) }));
    return false;
  }
  c.store.setState({ lettering: { ...c.store.getState().lettering, rosterExport: { format, combined } } });
  void c.root.host.saveSetting(LETTERING_SETTINGS.rosterExport, { format, combined }).catch(() => undefined);
  if (!files.length) {
    c.toast('info', c.t('lettering.roster.nothing'));
    return false;
  }
  const host = c.root.host;
  const ext = FORMATS.find((f) => f.id === format)?.id ?? format;
  try {
    if (files.length > 1 && host.pickFolder && host.writeFile) {
      const folder = await host.pickFolder({ title: c.t('lettering.roster.pickFolder') });
      if (!folder) return false;
      const sep = folder.includes('\\') ? '\\' : '/';
      const names = uniqueNames(files.map((f) => f.name));
      for (let i = 0; i < files.length; i++) await host.writeFile(`${folder.replace(/[\\/]+$/, '')}${sep}${names[i]}`, files[i].bytes);
      c.toast('success', c.t('lettering.roster.written', { count: files.length, folder }), host.revealPath ? { label: c.t('lettering.roster.showFolder'), run: () => void host.revealPath!(folder) } : undefined);
      return true;
    }
    if (files.length === 1) {
      const saved = await host.saveFile({ title: c.t('lettering.roster.export'), defaultName: files[0].name, filters: [{ name: ext.toUpperCase(), extensions: [ext] }], data: files[0].bytes });
      if (saved) c.toast('success', c.t('lettering.roster.saved', { name: saved.name }));
      return !!saved;
    }
    const stem = safeFileStem(documentName(s, c.t('app.untitled')), 'names');
    const zip = createZip(files);
    const saved = await host.saveFile({ title: c.t('lettering.roster.export'), defaultName: `${stem} ${c.t('lettering.roster.zipSuffix')}.zip`, filters: [{ name: 'ZIP', extensions: ['zip'] }], data: zip });
    if (saved) c.toast('success', c.t('lettering.roster.zipped', { count: files.length, name: saved.name }));
    return !!saved;
  } catch (err) {
    c.toast('error', c.t('lettering.roster.exportFailed', { message: errorMessage(err) }));
    return false;
  }
}
