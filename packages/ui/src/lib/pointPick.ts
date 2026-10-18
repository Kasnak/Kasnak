// "Pick on canvas" for the design start / end point (SQ-11).
//
// Contract with the canvas (ui-canvas): while the store field `pointPick` is non-null the canvas
// shows a crosshair and the hint `t(pointPick.hint)`; a primary click calls
// `finishPointPick(controller, worldPointMm)`, Esc (or switching tools) calls
// `cancelPointPick(controller)`. The panel starts the pick with `startPointPick` and also offers
// Cancel, so the flow works even before the canvas side lands.

import type { Point } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { cmdLabel } from '../app/labels';

export type PointPickTarget = 'start' | 'end';

export interface PointPick {
  /** Which design anchor the click sets. */
  target: PointPickTarget;
  /** i18n key of the hint to show while picking. */
  hint: string;
}

export function startPointPick(c: Controller, target: PointPickTarget): void {
  c.store.setState({ pointPick: { target, hint: target === 'start' ? 'designPoints.pickStartHint' : 'designPoints.pickEndHint' } });
}

export function cancelPointPick(c: Controller): void {
  if (c.store.getState().pointPick) c.store.setState({ pointPick: null });
}

/** Set the picked anchor to `p` (design mm, rounded to 0.01 mm). One undo step. */
export async function finishPointPick(c: Controller, p: Point): Promise<boolean> {
  const pick = c.store.getState().pointPick;
  if (!pick) return false;
  c.store.setState({ pointPick: null });
  if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) return false;
  const at = { x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 };
  return c.setSettings({ [pick.target]: { type: 'point', at } }, cmdLabel(pick.target === 'start' ? 'cmd.designStart' : 'cmd.designEnd'));
}
