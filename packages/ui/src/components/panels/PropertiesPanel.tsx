// Right panel: design settings (nothing selected), one object, or a multi-selection.
//
// ui-fixes (owner report 2026-10-26): one scroll container for all three views. It used to live
// inside each view, so every switch between them (e.g. an action that changed the selection from
// one object to several) mounted a new container scrolled to the top. Now the container stays,
// the scroll position of each view kind (design / object / multi) is remembered and restored on a
// switch, and the same object keeps its position across commits.

import { useEffect, useLayoutEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { useApp, useAppShallow, useController } from '../../app/context';
import { DesignPanel } from './DesignPanel';
import { MultiPanel, ObjectPanel } from './ObjectPanel';
import { loadLengthUnit } from '../common/useLengthUnit';
import { loadHoopPrefs } from '../../lib/userHoops';
import { loadUserFabrics } from '../../lib/userFabrics';
import { loadUserMachines } from '../../lib/userMachines';

type ViewKind = 'design' | 'object' | 'multi';

export function PropertiesPanel() {
  const { t } = useTranslation();
  const c = useController();
  const objects = useAppShallow((s) => {
    if (!s.design || s.selection.length === 0) return [];
    const set = new Set(s.selection);
    return s.design.objects.filter((o) => set.has(o.id));
  });
  const ready = useApp((s) => s.ready);
  const collapsed = useApp((s) => s.propsCollapsed);
  // The panel is always mounted: load the user's units, hoops and fabrics once (ui-panels K1/K2).
  useEffect(() => {
    loadLengthUnit(c);
    loadHoopPrefs(c);
    loadUserFabrics(c);
    loadUserMachines(c);
  }, [c]);
  const kind: ViewKind = objects.length === 0 ? 'design' : objects.length === 1 ? 'object' : 'multi';
  const scrollRef = useRef<HTMLDivElement>(null);
  const saved = useRef<Record<ViewKind, number>>({ design: 0, object: 0, multi: 0 });
  const shown = useRef<ViewKind>(kind);
  // Restore the remembered position of a view kind when the panel switches to it (before paint).
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el || shown.current === kind) return;
    shown.current = kind;
    el.scrollTop = saved.current[kind];
  }, [kind]);
  // A hidden panel (display: none) loses its scroll offset: put it back when shown again.
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el && !collapsed) el.scrollTop = saved.current[shown.current];
  }, [collapsed]);
  return (
    <section className="k-properties" aria-label={t('props.title')} hidden={collapsed || undefined}>
      {ready && (
        <div
          ref={scrollRef}
          className="k-panel-scroll"
          onScroll={(e) => {
            saved.current[shown.current] = e.currentTarget.scrollTop;
          }}
        >
          {kind === 'design' ? <DesignPanel /> : kind === 'object' ? <ObjectPanel key={objects[0].id} obj={objects[0]} /> : <MultiPanel objects={objects} />}
        </div>
      )}
    </section>
  );
}
