// Flat / realistic stitch view switch in the canvas corner (PLAN §9.1, UX F33). Desktop only:
// the web edition has no realistic view.

import { useTranslation } from 'react-i18next';
import { useApp, useController } from '../app/context';
import { Segmented } from '../components/common/controls';

export function ViewModeSwitch() {
  const { t } = useTranslation();
  const c = useController();
  const mode = useApp((s) => s.renderMode);
  const simulator = useApp((s) => s.simulator.open);
  if (!c.engine.features.realisticRender || simulator) return null;
  return (
    <div className="k-view-switch" onPointerDown={(e) => e.stopPropagation()}>
      <Segmented<'flat' | 'realistic'>
        ariaLabel={t('view.mode')}
        value={mode}
        options={[
          { value: 'flat', label: t('view.flatShort') },
          { value: 'realistic', label: t('view.realisticShort') },
        ]}
        onChange={(m) => c.setRenderMode(m)}
      />
    </div>
  );
}
