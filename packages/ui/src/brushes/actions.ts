// Registry actions of the brushes (command palette, rebindable shortcuts, tool bar tooltips).
// Hidden when the engine has no geometry operations (as the knife).

import { Eraser, Link, Paintbrush, Waves, type LucideIcon } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import type { ToolId } from '../store/store';

export const BRUSH_ICONS = { fillBrush: Paintbrush, smoothBrush: Waves, pathEraser: Eraser, joinBrush: Link } satisfies Partial<Record<ToolId, LucideIcon>>;

const KEYS: Record<keyof typeof BRUSH_ICONS, string> = { fillBrush: 'b', smoothBrush: 'shift+s', pathEraser: 'x', joinBrush: 'shift+j' };

export function createBrushActions(c: Controller): Action[] {
  return (Object.keys(BRUSH_ICONS) as (keyof typeof BRUSH_ICONS)[]).map((id) => ({
    id: `tool.${id}`,
    group: 'tools',
    label: `tools.${id}`,
    icon: BRUSH_ICONS[id],
    keys: [KEYS[id]],
    available: !!c.engine.geometry,
    run: () => c.setTool(id),
  }));
}
