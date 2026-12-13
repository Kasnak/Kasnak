// "Why?" on validation warnings (HL-02): a plain-language explanation per warning code (what
// happens at the machine, what usually causes it), next to the existing one-click fixes (CV-22);
// "Ask the assistant" hands the warning to the AI assistant when one is configured.

import type { Warning } from '@kasnak/engine-api';
import { warningText } from '../app/labels';
import type { Controller } from '../store/controller';

/** Warning codes with their own explanation (`prod.why.<code>.why` / `.cause`). */
export const WHY_CODES = [
  'hoop_too_small',
  'outside_hoop',
  'unknown_machine',
  'unknown_fabric',
  'unknown_hoop',
  'object_failed',
  'thread_out_of_range',
  'empty_object',
  'tiny_object',
  'text_too_small',
  'satin_too_wide',
  'stitch_too_short',
  'stitch_too_long',
  'density_too_high',
  'too_dense',
  'too_many_color_changes',
  'too_many_trims',
  'imported_scaled',
  'backdrop_missing',
  // ui-decor (K5, SP-02): free-standing lace checks
  'lace_island',
  'lace_one_direction',
  // ui-fn (arrange/digitize): the other engine codes (machine profile, hoopings, web limits)
  'invalid_machine',
  'hooping_invalid',
  'hooping_layer_order',
  'hooping_split',
  'hooping_uncovered',
  'hooping_empty',
  'hooping_no_marks',
  'hooping_marks_on_design',
  'web_object_limit',
  'web_stitch_limit',
  // wave Z (D-66): the new checks
  'satin_too_narrow',
  'fill_too_small',
  'fill_too_narrow',
  'letters_too_small',
  'near_hoop_edge',
  'jump_not_trimmed',
  'piece_too_short',
  'needle_pile',
  'gap_too_narrow',
  // D-93: spots over the thread-layer cap
  'thread_stack',
  // D-94: lettering below its font's range, stacked fills sewing the same way
  'text_below_font_range',
  'fills_same_direction',
] as const;

export type WhyCode = (typeof WHY_CODES)[number];

/** i18n keys of the explanation of `code` (a generic text for codes added later). */
export function whyKeys(code: string): { why: string; cause: string } {
  const known = (WHY_CODES as readonly string[]).includes(code);
  return known ? { why: `prod.why.${code}.why`, cause: `prod.why.${code}.cause` } : { why: 'prod.why.generic.why', cause: 'prod.why.generic.cause' };
}

/** The assistant is configured (desktop AI with a chosen provider). */
export function assistantAvailable(c: Controller): boolean {
  const s = c.store.getState();
  return !!c.engine.ai && !!s.aiProviderId && s.aiProviders.some((p) => p.id === s.aiProviderId);
}

/** Open the assistant and ask it about `w` (the object it concerns is selected first). */
export async function askAssistant(c: Controller, w: Warning): Promise<void> {
  if (w.object) c.select([w.object], { exact: true });
  c.store.setState({ aiOpen: true });
  const lang = c.store.getState().language;
  const text = warningText(c.t, lang, w);
  await c.sendAi(c.t('prod.why.askPrompt', { warning: text, code: w.code }));
}
