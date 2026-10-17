// Live-preview / commit helpers for editing objects from the properties panel.
// While a value is being dragged we call `previewPattern(update)`; on release we commit one
// `update_object` (wrapped in a labelled batch) so undo history stays clean.

import { useCallback } from 'react';
import type { Affine, KObject, ObjectId } from '@kasnak/engine-api';
import { useController } from '../../app/context';

export type Mutator = (o: KObject) => KObject;

export function useObjectEdit(ids: ObjectId[]) {
  const c = useController();
  const key = ids.join(',');
  const preview = useCallback(
    (mut: Mutator) => c.previewBuild((d) => c.buildUpdate(d, ids, mut, '')),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [c, key],
  );
  const commit = useCallback(
    (mut: Mutator, label: string) => c.updateObjects(ids, mut, label, { endPreview: true }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [c, key],
  );
  const cancel = useCallback(() => c.cancelPreview(), [c]);
  /** Transform previews also move the selection outline. */
  const previewTransform = useCallback(
    (m: Affine, mut: Mutator) => {
      c.store.setState({ dragTransform: m });
      preview(mut);
    },
    [c, preview],
  );
  const commitTransform = useCallback(
    async (mut: Mutator, label: string) => {
      await commit(mut, label);
      await c.settled();
      c.store.setState({ dragTransform: null });
    },
    [c, commit],
  );
  return { preview, commit, cancel, previewTransform, commitTransform };
}
