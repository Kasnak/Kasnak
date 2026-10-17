// Right panel: design settings (nothing selected), one object, or a multi-selection.

import { useTranslation } from 'react-i18next';
import { useApp, useAppShallow } from '../../app/context';
import { DesignPanel } from './DesignPanel';
import { MultiPanel, ObjectPanel } from './ObjectPanel';

export function PropertiesPanel() {
  const { t } = useTranslation();
  const objects = useAppShallow((s) => {
    if (!s.design || s.selection.length === 0) return [];
    const set = new Set(s.selection);
    return s.design.objects.filter((o) => set.has(o.id));
  });
  const ready = useApp((s) => s.ready);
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
