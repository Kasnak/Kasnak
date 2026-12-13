// Canvas comments in the action registry (menus, command palette, "?" list, rebindable keys):
// the Comment tool (Shift+N, "note") and showing / hiding the pins.

import { MapPinPlus, MessageSquare } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import { commentsStore } from './state';

export function createCommentActions(c: Controller): Action[] {
  return [
    { id: 'tool.comment', group: 'tools', label: 'tools.comment', icon: MapPinPlus, keys: ['shift+n'], run: () => c.setTool('comment') },
    {
      id: 'view.comments',
      group: 'view',
      label: 'comments.actions.show',
      icon: MessageSquare,
      enabled: (s) => (s.design?.comments?.length ?? 0) > 0,
      run: () => commentsStore(c).setState((s) => ({ show: !s.show })),
    },
  ];
}
