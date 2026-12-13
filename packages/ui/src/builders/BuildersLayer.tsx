// Canvas overlay of the shaping builders: the rotation-centre target of the selection (Select).
// The shape builder's regions are tool marks (tools/marks.ts); the corner handles are part of
// the Reshape overlay.

import { memo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Point } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { pivotRadiusPx, pivotTarget, selectionKey, useTransformState } from './transform';

export const BuildersLayer = memo(function BuildersLayer({ toScreen }: { toScreen: (p: Point) => Point }) {
  const { t } = useTranslation();
  const c = useController();
  const tool = useApp((s) => s.tool);
  const selection = useApp((s) => s.selection);
  const bounds = useApp((s) => s.bounds);
  const dragTransform = useApp((s) => s.dragTransform);
  const touchMode = useApp((s) => s.touchMode);
  const sim = useApp((s) => s.simulator.open);
  const movable = useApp((s) => !!s.design?.objects.some((o) => !o.locked && s.selection.includes(o.id)));
  useApp((s) => s.view);
  const pivot = useTransformState(c, (s) => s.pivot);
  const shown = useTransformState(c, (s) => s.shown);
  if (tool !== 'select' || !movable || sim) return null;
  const key = selectionKey(selection);
  const pt = pivotTarget({ selection, bounds, dragTransform }, pivot && pivot.key === key ? pivot.p : null, shown === key, toScreen);
  if (!pt) return null;
  const r = pivotRadiusPx({ touchMode }) - 2;
  const { x, y } = pt.screen;
  return (
    <g className={`k-pivot${pt.moved ? ' moved' : ''}`}>
      <title>{t('builders.pivot')}</title>
      <circle className="k-pivot-ring" cx={x} cy={y} r={r} />
      <path className="k-pivot-cross" d={`M${x - r - 3} ${y}H${x - 2}M${x + 2} ${y}H${x + r + 3}M${x} ${y - r - 3}V${y - 2}M${x} ${y + 2}V${y + r + 3}`} />
    </g>
  );
});
