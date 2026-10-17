import { useMemo } from 'react';
import { useController } from './context';
import { createActions, type Action } from './actions';

/** The action registry for this app instance (stable). */
export function useActions(): Action[] {
  const c = useController();
  return useMemo(() => createActions(c), [c]);
}
