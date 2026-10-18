// Context help (HL-05): F1 opens a help card for what the user is working with — the panel that
// has the keyboard focus (or is under the pointer), else the active tool. Topics are `tool.<id>` or
// `panel.<id>`; texts live in `shell.help.topics.<id>` (EN + TR). Tools without their own text
// (added later) fall back to their status-bar hint, so F1 always answers something useful.

import type { TFunction } from 'i18next';
import type { Action } from '../app/actions';
import type { AppState } from '../store/store';

export type HelpTopic = `tool.${string}` | `panel.${string}`;

/** Panel → help topic, by the panel's root class (closest ancestor of the focused element). */
const PANEL_CLASSES: [string, string][] = [
  ['.k-history', 'history'],
  ['.k-sim-panel', 'simulator'],
  ['.k-sequence', 'sequence'],
  ['.k-ai-panel', 'ai'],
  ['.k-right', 'props'],
];

/** The topic for the element that has focus (or is hovered) and the current state. */
export function topicFor(el: Element | null, s: Pick<AppState, 'tool' | 'selection'>, toolByLabel?: (label: string) => string | null): HelpTopic {
  const toolBtn = el?.closest?.('[data-tool]');
  const toolId = toolBtn?.getAttribute('data-tool');
  if (toolId) return `tool.${toolId}`;
  // A focused tool-bar button: its accessible name is the tool's name.
  const btn = el?.closest?.('.k-tool-btn');
  const byLabel = btn && toolByLabel ? toolByLabel(btn.getAttribute('aria-label') ?? '') : null;
  if (byLabel) return `tool.${byLabel}`;
  for (const [sel, id] of PANEL_CLASSES) {
    if (el?.closest?.(sel)) {
      if (id === 'props') return s.selection.length ? 'panel.object' : 'panel.design';
      return `panel.${id}`;
    }
  }
  return `tool.${s.tool}`;
}

export interface HelpContent {
  kind: 'tool' | 'panel';
  id: string;
  title: string;
  what: string;
  steps: string[];
  /** [label, formatted keys] */
  keys: { label: string; combos: string[] }[];
}

const exists = (t: TFunction, key: string) => t(key, { defaultValue: '\u0000' }) !== '\u0000';

/** Everything the help card shows for `topic`, in the current language. */
export function helpContent(t: TFunction, topic: HelpTopic, actions: readonly Action[]): HelpContent {
  const [kind, id] = topic.split('.', 2) as ['tool' | 'panel', string];
  const base = `shell.help.topics.${id}`;
  const title = kind === 'tool' ? t(`tools.${id}`, { defaultValue: id }) : panelTitle(t, id);
  let what = exists(t, `${base}.what`) ? t(`${base}.what`) : '';
  let steps = exists(t, `${base}.how`) ? t(`${base}.how`).split('\n').filter(Boolean) : [];
  if (!what && kind === 'tool' && exists(t, `hints.${id}`)) {
    // A newer tool without its own help text: its hint is the best short guide.
    steps = t(`hints.${id}`).split(' · ').filter(Boolean);
    what = title;
  }
  const keys: HelpContent['keys'] = [];
  const related = kind === 'tool' ? actions.filter((a) => a.id === `tool.${id}`) : actions.filter((a) => PANEL_ACTIONS[id]?.includes(a.id));
  for (const a of related) if (a.keys?.length) keys.push({ label: t(a.label), combos: a.keys });
  if (kind === 'tool') {
    const help = actions.find((a) => a.id === 'help.context');
    if (help?.keys?.length) keys.push({ label: t('shell.actions.help'), combos: help.keys });
  }
  return { kind, id, title, what, steps, keys };
}

/** Actions shown with a panel's help. */
const PANEL_ACTIONS: Record<string, string[]> = {
  history: ['edit.undo', 'edit.redo', 'view.history'],
  simulator: ['view.simulator'],
  sequence: ['edit.autoSequence', 'view.sequence'],
  ai: ['view.ai'],
  object: ['edit.duplicate', 'edit.delete', 'edit.reshape', 'view.zoomSelection'],
  design: ['file.export', 'view.productPreview'],
  canvas: ['view.fit', 'view.zoom100', 'view.zoomIn', 'view.zoomOut', 'view.grid'],
};

function panelTitle(t: TFunction, id: string): string {
  switch (id) {
    case 'history':
      return t('shell.history.title');
    case 'simulator':
      return t('sim.title', { defaultValue: 'Simulator' });
    case 'sequence':
      return t('sequence.title');
    case 'ai':
      return t('ai.title');
    case 'object':
    case 'design':
      return t('props.title');
    default:
      return t('shell.help.title');
  }
}
