// "Ask AI to improve" after auto-digitizing (AD-10, desktop): the source picture and the new
// regions go to a vision model (`engine.ai.suggestRegions`); its proposal (stitch types, angles,
// order) appears in the assistant panel with Preview / Apply / Discard like any assistant
// proposal — the preview starts at once, Apply is one undo step.

import type { ObjectId } from '@kasnak/engine-api';
import { errorMessage } from '../lib/format';
import type { Controller } from '../store/controller';

export function aiImproveAvailable(c: Controller): boolean {
  const s = c.store.getState();
  return typeof c.engine.ai?.suggestRegions === 'function' && !!s.aiProviderId && s.aiProviders.some((p) => p.id === s.aiProviderId);
}

/** Controller hook after a successful auto-digitize: remember it and offer the AI improvement. */
export function afterAutoDigitize(c: Controller, image: Uint8Array, ids: ObjectId[]): void {
  const s = c.store.getState();
  c.store.setState({ production: { ...s.production, lastDigitize: { image, ids, revision: s.doc.revision } } });
  if (ids.length && aiImproveAvailable(c)) {
    c.toast('info', c.t('prod.aiImprove.offer'), { label: c.t('prod.aiImprove.action'), run: () => void askAiImprove(c) });
  }
}

/** Is there an auto-digitize result whose regions still exist? */
export function canImproveLast(c: Controller): boolean {
  const s = c.store.getState();
  const last = s.production.lastDigitize;
  if (!last || !aiImproveAvailable(c)) return false;
  const ids = new Set(s.design?.objects.map((o) => o.id) ?? []);
  return last.ids.some((id) => ids.has(id));
}

/** Ask the vision model about the last digitized regions; the proposal is previewed on the canvas. */
export async function askAiImprove(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const ai = c.engine.ai;
  const last = s.production.lastDigitize;
  const providerId = s.aiProviderId;
  if (!ai?.suggestRegions || !last || !providerId) return false;
  const present = new Set(s.design?.objects.map((o) => o.id) ?? []);
  const ids = last.ids.filter((id) => present.has(id));
  if (!ids.length) {
    c.toast('info', c.t('prod.aiImprove.gone'));
    return false;
  }
  if (!(await c.aiConsent(providerId))) return false;
  c.store.setState({ aiOpen: true, aiBusy: true });
  const revision = c.store.getState().doc.revision;
  try {
    const turn = await ai.suggestRegions(providerId, last.image, ids);
    const id = c.addAiTurn(c.t('prod.aiImprove.request', { count: ids.length }), turn, revision);
    if (turn.proposal && id !== null) c.previewAi(id);
    return !!turn.proposal;
  } catch (e) {
    c.addAiError(c.t('prod.aiImprove.request', { count: ids.length }), errorMessage(e));
    return false;
  } finally {
    c.store.setState({ aiBusy: false });
  }
}
