// Floating bar at the top of the canvas: what the active tool does + its options.

import { useTranslation } from 'react-i18next';
import { useApp, useAppStore } from '../app/context';
import { NumberInput } from '../components/common/NumberInput';

export function ToolOptionsBar({ hint }: { hint: string }) {
  const { t } = useTranslation();
  const store = useAppStore();
  const tool = useApp((s) => s.tool);
  const sides = useApp((s) => s.polygonSides);
  const points = useApp((s) => s.starPoints);
  const simulator = useApp((s) => s.simulator.open);
  const empty = useApp((s) => (s.design?.objects.length ?? 0) === 0);
  if (simulator || (tool === 'select' && empty)) return null;
  return (
    <div className="k-tool-options" onPointerDown={(e) => e.stopPropagation()}>
      <span className="k-tool-hint">{hint}</span>
      {tool === 'polygon' && (
        <label className="k-inline-field">
          {t('tools.sides')}
          <NumberInput
            value={sides}
            min={3}
            max={24}
            step={1}
            decimals={0}
            onCommit={(v) => store.setState({ polygonSides: Math.round(v) })}
            ariaLabel={t('tools.sides')}
          />
        </label>
      )}
      {tool === 'star' && (
        <label className="k-inline-field">
          {t('tools.points')}
          <NumberInput
            value={points}
            min={3}
            max={24}
            step={1}
            decimals={0}
            onCommit={(v) => store.setState({ starPoints: Math.round(v) })}
            ariaLabel={t('tools.points')}
          />
        </label>
      )}
    </div>
  );
}
