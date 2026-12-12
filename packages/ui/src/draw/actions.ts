// Registry actions of the precise drawing features (View menu, command palette, rebindable
// shortcuts): smart guides on / off (CV-06) and the pen group's point tools (IN-17).

import { DiamondMinus, DiamondPlus, Ruler, Spline } from 'lucide-react';
import type { Action } from '../app/actions';
import { setSnapPrefs } from '../tools/snap';
import type { Controller } from '../store/controller';
import { choosePenTool } from './penMode';

export function createDrawActions(c: Controller): Action[] {
  return [
    {
      id: 'view.smartGuides',
      group: 'view',
      label: 'draw.actions.smartGuides',
      icon: Ruler,
      keys: ['mod+u'],
      run: () => setSnapPrefs(c, { smart: !c.store.getState().snapPrefs.smart }),
    },
    { id: 'tool.addPoint', group: 'tools', label: 'draw.actions.addPoint', icon: DiamondPlus, keys: ['shift+i'], run: () => choosePenTool(c, 'add') },
    { id: 'tool.deletePoint', group: 'tools', label: 'draw.actions.deletePoint', icon: DiamondMinus, keys: ['shift+d'], run: () => choosePenTool(c, 'delete') },
    { id: 'tool.convertPoint', group: 'tools', label: 'draw.actions.convertPoint', icon: Spline, keys: ['shift+v'], run: () => choosePenTool(c, 'convert') },
  ];
}
