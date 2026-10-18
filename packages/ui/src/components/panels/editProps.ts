// Props shared by the object panel sections: the edited object(s) and the live-preview / commit
// callbacks from `useObjectEdit`. `objs` is the whole multi-selection (SE-14); `obj` its first
// object (or the only one).

import type { KObject } from '@kasnak/engine-api';
import type { Mutator } from './useObjectEdit';

export interface EditProps {
  obj: KObject;
  /** All edited objects (multi-selection); default `[obj]`. */
  objs?: KObject[];
  preview: (m: Mutator) => void;
  commit: (m: Mutator, label: string) => void;
  cancel: () => void;
}

export function editList(p: EditProps): KObject[] {
  return p.objs && p.objs.length ? p.objs : [p.obj];
}
