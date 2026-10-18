// Right panel: design settings (nothing selected), one object, or a multi-selection.

import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { useApp, useAppShallow, useController } from '../../app/context';
import { DesignPanel } from './DesignPanel';
import { MultiPanel, ObjectPanel } from './ObjectPanel';
import { loadLengthUnit } from '../common/useLengthUnit';
import { loadHoopPrefs } from '../../lib/userHoops';
import { loadUserFabrics } from '../../lib/userFabrics';
import { loadUserMachines } from '../../lib/userMachines';

export function PropertiesPanel() {
  const { t } = useTranslation();
  const c = useController();
  const objects = useAppShallow((s) => {
    if (!s.design || s.selection.length === 0) return [];
    const set = new Set(s.selection);
    return s.design.objects.filter((o) => set.has(o.id));
  });
  const ready = useApp((s) => s.ready);
  // The panel is always mounted: load the user's units, hoops and fabrics once (ui-panels K1/K2).
  useEffect(() => {
    loadLengthUnit(c);
    loadHoopPrefs(c);
    loadUserFabrics(c);
    loadUserMachines(c);
  }, [c]);
  return (
    <section className="k-properties" aria-label={t('props.title')}>
      {!ready ? null : objects.length === 0 ? (
        <DesignPanel />
      ) : objects.length === 1 ? (
        <ObjectPanel key={objects[0].id} obj={objects[0]} />
      ) : (
        <MultiPanel objects={objects} />
      )}
    </section>
  );
}
