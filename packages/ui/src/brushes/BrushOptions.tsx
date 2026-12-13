// Options of the brushes in the tool options bar (non-modal, over the canvas): brush size (all four)
// and the smooth brush's strength. The fill brush also shows the "New fills" picker (ToolOptionsBar).

import { useTranslation } from 'react-i18next';
import { useApp, useController } from '../app/context';
import { NumberInput } from '../components/common/NumberInput';
import { brushStore, clampStrength, SIZE_MAX, SIZE_MIN, STRENGTH_MAX, useBrush } from './state';
import { setBrushSize } from './tools';

export function BrushOptions() {
  const { t } = useTranslation();
  const c = useController();
  const tool = useApp((s) => s.tool);
  const size = useBrush((s) => s.size);
  const strength = useBrush((s) => s.strength);
  const setStrength = (v: number) => brushStore(c).setState({ strength: clampStrength(v) });
  return (
    <>
      <label className="k-inline-field" title={t('brushes.sizeHint')}>
        {t('brushes.size')}
        <NumberInput value={size} min={SIZE_MIN} max={SIZE_MAX} step={0.5} decimals={1} unit={t('units.mm')} ariaLabel={t('brushes.size')} onCommit={(v) => setBrushSize(c, v)} />
        <input
          type="range"
          className="k-slider k-inline-slider"
          aria-label={t('brushes.size')}
          min={SIZE_MIN}
          max={SIZE_MAX}
          step={0.5}
          value={size}
          onChange={(e) => setBrushSize(c, Number(e.target.value))}
        />
      </label>
      {tool === 'smoothBrush' && (
        <label className="k-inline-field" title={t('brushes.strengthHint')}>
          {t('brushes.strength')}
          <NumberInput value={strength} min={1} max={STRENGTH_MAX} step={1} decimals={0} ariaLabel={t('brushes.strength')} onCommit={setStrength} />
          <input
            type="range"
            className="k-slider k-inline-slider"
            aria-label={t('brushes.strength')}
            min={1}
            max={STRENGTH_MAX}
            step={1}
            value={strength}
            onChange={(e) => setStrength(Number(e.target.value))}
          />
        </label>
      )}
    </>
  );
}
