// Actions of the ui-shell features (registered in app/actions.ts): history panel, display filters,
// density map, garment underlay, context help (F1), shortcut editor, UI scale and touch mode. Every
// one is in the command palette, can get a custom shortcut (CU-03) and be pinned (CU-05).

import { CircleHelp, Eye, Flame, History as HistoryIcon, Keyboard, Shirt, Spline, ZoomIn, ZoomOut, Hand, Crosshair, Waypoints, ScissorsLineDashed, Brush } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import { TOOL_ICONS } from '../app/actions';
import type { ToolId } from '../store/store';
import { topicFor } from './help';
import { openHelp, setDisplay, setGarment, setHistoryOpen, setTouchMode, setUiScale } from './install';
import { UI_SCALE_MAX, UI_SCALE_MIN, UI_SCALE_STEPS, type DisplayFilters } from './prefs';

/** Next / previous UI scale step. */
export function stepScale(cur: number, dir: 1 | -1): number {
  const steps = [...UI_SCALE_STEPS];
  if (dir > 0) return steps.find((v) => v > cur + 1e-6) ?? UI_SCALE_MAX;
  return [...steps].reverse().find((v) => v < cur - 1e-6) ?? UI_SCALE_MIN;
}

/** The help topic for what the user is working with now (focused panel, hovered panel, else the tool). */
export function currentHelpTopic(c: Controller): string {
  const s = c.store.getState();
  const focused = typeof document !== 'undefined' ? document.activeElement : null;
  const hovered = typeof document !== 'undefined' ? [...document.querySelectorAll(':hover')].pop() ?? null : null;
  const inBody = (el: Element | null) => !!el && el !== document.body && !el.classList.contains('k-canvas');
  const el = inBody(focused) ? focused : hovered;
  const byLabel = (label: string): string | null => {
    for (const id of Object.keys(TOOL_ICONS) as ToolId[]) if (c.t(`tools.${id}`) === label) return id;
    return null;
  };
  return topicFor(el, s, byLabel);
}

export function createShellActions(c: Controller): Action[] {
  const filter = (key: keyof DisplayFilters, label: string, icon: Action['icon'], extra: Partial<Action> = {}): Action => ({
    id: `view.show.${key}`,
    group: 'view',
    label,
    icon,
    run: () => setDisplay(c, { [key]: !c.store.getState().display[key] } as Partial<DisplayFilters>),
    ...extra,
  });
  return [
    {
      id: 'view.history',
      group: 'view',
      label: 'shell.actions.history',
      icon: HistoryIcon,
      keys: ['mod+shift+h'],
      run: () => setHistoryOpen(c, !c.store.getState().historyOpen),
    },
    filter('stitches', 'shell.actions.stitches', Brush),
    filter('outlines', 'shell.actions.outlines', Waypoints),
    filter('needlePoints', 'shell.actions.needlePoints', Crosshair),
    filter('markers', 'shell.actions.markers', ScissorsLineDashed),
    filter('threadLook', 'shell.actions.threadLook', Spline),
    filter('density', 'shell.actions.density', Flame, { available: typeof c.engine.densityGrid === 'function' }),
    {
      id: 'view.garment',
      group: 'view',
      label: 'shell.actions.garment',
      icon: Shirt,
      run: () => setGarment(c, { on: !c.store.getState().garment.on }),
    },
    {
      id: 'help.context',
      group: 'help',
      label: 'shell.actions.help',
      icon: CircleHelp,
      keys: ['f1'],
      run: () => {
        const s = c.store.getState();
        openHelp(c, s.helpTopic ? null : currentHelpTopic(c));
      },
    },
    {
      id: 'help.customiseKeys',
      group: 'help',
      label: 'shell.actions.customiseKeys',
      icon: Keyboard,
      run: () => c.openDialog({ kind: 'shortcuts', edit: true }),
    },
    { id: 'view.uiLarger', group: 'view', label: 'shell.actions.larger', icon: ZoomIn, run: () => setUiScale(c, stepScale(c.store.getState().uiScale, 1)) },
    { id: 'view.uiSmaller', group: 'view', label: 'shell.actions.smaller', icon: ZoomOut, run: () => setUiScale(c, stepScale(c.store.getState().uiScale, -1)) },
    { id: 'view.touch', group: 'view', label: 'shell.actions.touch', icon: Hand, run: () => setTouchMode(c, !c.store.getState().touchMode) },
    { id: 'view.showFilters', group: 'view', label: 'shell.actions.show', icon: Eye, run: () => c.store.setState({ showOpen: true }) },
  ];
}
