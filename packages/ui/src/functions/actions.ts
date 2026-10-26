// ui-fixes (owner report 2026-10-26): registry actions of the panel layout (View menu, command
// palette, rebindable shortcuts): hide / show the properties panel and the function panel.

import { PanelRight, PanelLeftDashed } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import { functionPanelStore, toggleFunctionPanel } from './functionPanel';
import { togglePropsPanel } from './PropsToggle';

export function createFunctionActions(c: Controller): Action[] {
  return [
    { id: 'view.toggleProperties', group: 'view', label: 'layout.actions.toggleProps', icon: PanelRight, keys: ['shift+p'], run: () => togglePropsPanel(c) },
    {
      id: 'view.toggleFunctionPanel',
      group: 'view',
      label: 'layout.actions.toggleFn',
      icon: PanelLeftDashed,
      keys: ['shift+y'],
      enabled: () => !!functionPanelStore(c).getState().current,
      run: () => toggleFunctionPanel(c),
    },
  ];
}
