// Registry actions of the shaping builders (menus, command palette, rebindable shortcuts): the
// shape builder tool, Round corners…, Transform again (Ctrl+Shift+D: Ctrl+D is Duplicate) and
// putting the rotation centre back in the middle.

import { Blend, Crosshair, Repeat2, SquareRoundCorner } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import { canRoundCorners, openRoundCorners } from './RoundCornersPanel';
import { canTransformAgain, pivotOf, setPivot, transformAgain } from './transform';

/** Toolbar icon of the shape builder (app/actions.ts TOOL_ICONS). */
export const SHAPE_BUILDER_ICON = Blend;

export function createBuilderActions(c: Controller): Action[] {
  const geo = !!c.engine.geometry;
  return [
    { id: 'tool.shapeBuilder', group: 'tools', label: 'tools.shapeBuilder', icon: SHAPE_BUILDER_ICON, keys: ['w'], available: geo, run: () => c.setTool('shapeBuilder') },
    { id: 'shape.roundCorners', group: 'shape', label: 'builders.actions.roundCorners', icon: SquareRoundCorner, enabled: canRoundCorners, run: () => openRoundCorners(c) },
    { id: 'edit.transformAgain', group: 'edit', label: 'builders.actions.transformAgain', icon: Repeat2, keys: ['mod+shift+d'], enabled: canTransformAgain(c), run: () => void transformAgain(c) },
    { id: 'edit.resetRotationCentre', group: 'edit', label: 'builders.actions.resetPivot', icon: Crosshair, enabled: (s) => !!pivotOf(c, s), run: () => setPivot(c, null) },
  ];
}
