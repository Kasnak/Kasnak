// wave Z (D-66): registry actions (menus, command palette, shortcuts): go through the issues; make
// the design quicker to sew and test swatches (Arrange menu; only when the engine offers them).

import { ListChecks } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import { simplifyAction } from '../simplify/SimplifyPanel';
import { swatchAction } from '../swatches/SwatchPanel';
import { splitIssues, startSteps } from './issues';

export function createIssueActions(c: Controller): Action[] {
  return [
    {
      id: 'view.issues',
      group: 'view',
      label: 'issues.actions.step',
      icon: ListChecks,
      enabled: (s) => splitIssues(s).visible.length > 0,
      run: () => startSteps(c),
    },
    simplifyAction(c),
    swatchAction(c),
  ];
}
