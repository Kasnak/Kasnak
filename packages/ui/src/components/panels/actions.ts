// ui-panels (K1/K2) command palette actions: length units (CV-07), "After this object" (SQ-06),
// remove hidden stitching (EF-20), skip hidden edge runs and clear angle lines (IN-09) for the
// selection.

import { Eraser, Layers, Ruler, Scissors, Sparkles } from 'lucide-react';
import { hasOlderDefaults, updateToCurrentDefaults } from './DefaultsNotice';
import type { Connector } from '@kasnak/engine-api';
import type { Action } from '../../app/actions';
import { cmdLabel } from '../../app/labels';
import type { Controller } from '../../store/controller';
import type { AppState } from '../../store/store';
import type { LengthUnit } from '../../lib/units';
import { setLengthUnit } from '../common/useLengthUnit';
import { angleLinesOf, connectorOf, defaultsVersionOf, removeOverlapsOf, skipHiddenEdgeRunOf } from './legacy';
import { takesHiddenEdgeRun, takesOverlapRemoval } from './K2Params';

const selected = (s: AppState) => {
  if (!s.design || !s.selection.length) return [];
  const ids = new Set(s.selection);
  return s.design.objects.filter((o) => ids.has(o.id));
};

export function createPanelActions(c: Controller): Action[] {
  const unit = (id: string, u: LengthUnit, label: string): Action => ({
    id,
    group: 'view',
    label,
    icon: Ruler,
    enabled: (s) => s.lengthUnit !== u,
    run: () => setLengthUnit(c, u),
  });
  const connector = (k: Connector): Action => ({
    id: `edit.connector.${k}`,
    group: 'edit',
    label: `connector.actions.${k}`,
    icon: k === 'trim' ? Scissors : undefined,
    enabled: (s) => selected(s).some((o) => connectorOf(o) !== k),
    run: () => {
      const ids = c.store.getState().selection;
      void c.updateObjects(ids, (o) => (connectorOf(o) === k ? o : { ...o, connector: k }), cmdLabel('cmd.connector'));
    },
  });
  return [
    unit('view.units.mm', 'mm', 'unitsPref.actionMm'),
    unit('view.units.cm', 'cm', 'unitsPref.actionCm'),
    unit('view.units.in', 'in', 'unitsPref.actionIn'),
    unit('view.units.inFrac', 'in-frac', 'unitsPref.actionInFrac'),
    {
      id: 'edit.updateDefaults',
      group: 'edit',
      label: 'defaultsUpdate.action',
      icon: Sparkles,
      enabled: hasOlderDefaults,
      run: () => void updateToCurrentDefaults(c),
    },
    connector('auto'),
    connector('trim'),
    connector('travel'),
    connector('stop'),
    {
      id: 'edit.removeHiddenStitching',
      group: 'edit',
      label: 'overlaps.action',
      icon: Layers,
      enabled: (s) => selected(s).some(takesOverlapRemoval),
      run: () => {
        const objs = selected(c.store.getState()).filter(takesOverlapRemoval);
        const v = defaultsVersionOf(c.store.getState());
        const on = objs.some((o) => !removeOverlapsOf(o, v));
        void c.updateObjects(
          objs.map((o) => o.id),
          (o) => (removeOverlapsOf(o, v) === on ? o : { ...o, remove_overlaps: on }),
          cmdLabel('cmd.removeOverlaps'),
        );
      },
    },
    {
      id: 'edit.skipHiddenEdgeRun',
      group: 'edit',
      label: 'edgeRun.action',
      icon: Layers,
      enabled: (s) => selected(s).some(takesHiddenEdgeRun),
      run: () => {
        const objs = selected(c.store.getState()).filter(takesHiddenEdgeRun);
        const v = defaultsVersionOf(c.store.getState());
        const on = objs.some((o) => !skipHiddenEdgeRunOf(o, v));
        void c.updateObjects(
          objs.map((o) => o.id),
          (o) => (skipHiddenEdgeRunOf(o, v) === on ? o : { ...o, skip_hidden_edge_run: on }),
          cmdLabel('cmd.skipHiddenEdgeRun'),
        );
      },
    },
    {
      id: 'edit.clearAngleLines',
      group: 'edit',
      label: 'angleLines.clear',
      icon: Eraser,
      enabled: (s) => selected(s).some((o) => angleLinesOf(o).length > 0),
      run: () => {
        const ids = c.store.getState().selection;
        void c.updateObjects(
          ids,
          (o) => {
            if (!o.angle_lines) return o;
            const n = { ...o };
            delete n.angle_lines;
            return n;
          },
          cmdLabel('cmd.clearAngleLines'),
        );
      },
    },
  ];
}
