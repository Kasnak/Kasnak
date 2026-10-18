// Click-to-digitize mode for the "Digitize region" tool (IN-20): Fill · Satin · Centre run ·
// Outline run, remembered per user (imagePrefs.region_mode). Shown in the tool options chip.

import { useTranslation } from 'react-i18next';
import type { RegionMode } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { Segmented } from '../components/common/controls';
import { REGION_MODES, setImagePrefs } from './imageTrack';

export function RegionModeChip() {
  const { t } = useTranslation();
  const c = useController();
  const mode = useApp((s) => s.imagePrefs.region_mode);
  return (
    <span className="k-inline-field k-region-mode">
      {t('shell.image.mode')}
      <Segmented<RegionMode>
        ariaLabel={t('shell.image.mode')}
        value={mode}
        options={REGION_MODES.map((m) => ({ value: m, label: t(`shell.image.modes.${m}`), description: t(`shell.image.modeHints.${m}`) }))}
        onChange={(v) => setImagePrefs(c, { region_mode: v })}
      />
    </span>
  );
}
