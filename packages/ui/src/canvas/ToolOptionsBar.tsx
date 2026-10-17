// Floating bar at the top of the canvas: what the active tool does + its options.

import { useTranslation } from 'react-i18next';
import { Sticker } from 'lucide-react';
import { useApp, useAppStore, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { NumberInput } from '../components/common/NumberInput';
import { Segmented } from '../components/common/controls';
import { switchStitch } from '../lib/objects';
import { isClosedPath } from '../lib/bezier';
import type { Tool } from '../tools';

export function ToolOptionsBar({ tool: toolImpl }: { tool: Tool }) {
  const { t } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const tool = useApp((s) => s.tool);
  const sides = useApp((s) => s.polygonSides);
  const points = useApp((s) => s.starPoints);
  const tolerance = useApp((s) => s.regionTolerance);
  const simulator = useApp((s) => s.simulator.open);
  const empty = useApp((s) => (s.design?.objects.length ?? 0) === 0);
  const hasSelection = useApp((s) => s.selection.length > 0);
  const handleMode = useApp((s) => s.handleMode);
  // Hints may depend on the selection and the tool's progress: re-render when they change.
  useApp((s) => s.selection);
  useApp((s) => s.toolPreview);
  const closedSelection = useApp((s) => {
    if (s.selection.length !== 1 || !s.design) return null;
    const o = s.design.objects.find((x) => x.id === s.selection[0]);
    return o && o.shape.type === 'path' && isClosedPath(o.shape.path) && o.stitch.type !== 'applique' && !o.locked ? o.id : null;
  });
  if (simulator || (tool === 'select' && empty)) return null;
  return (
    <div className="k-tool-options" onPointerDown={(e) => e.stopPropagation()}>
      <span className="k-tool-hint">{t(toolImpl.hint())}</span>
      {tool === 'select' && hasSelection && (
        <Segmented<'scale' | 'skew'>
          ariaLabel={t('tools.handles')}
          value={handleMode}
          options={[
            { value: 'scale', label: t('tools.handlesScale') },
            { value: 'skew', label: t('tools.handlesSkew'), description: t('tools.handlesSkewHint') },
          ]}
          onChange={(m) => store.setState({ handleMode: m })}
        />
      )}
      {tool === 'applique' && closedSelection && (
        <button
          type="button"
          className="k-btn small"
          onClick={() => {
            void c.updateObjects([closedSelection], (o) => switchStitch(o, 'applique'), cmdLabel('cmd.makeApplique')).then(() => c.setTool('select'));
          }}
        >
          <Sticker size={14} aria-hidden /> {t('tools.useSelected')}
        </button>
      )}
      {tool === 'region' && (
        <label className="k-inline-field" title={t('tools.toleranceHint')}>
          {t('tools.tolerance')}
          <NumberInput
            value={tolerance}
            min={2}
            max={60}
            step={1}
            decimals={0}
            onCommit={(v) => store.setState({ regionTolerance: Math.round(v) })}
            ariaLabel={t('tools.tolerance')}
          />
          <input
            type="range"
            className="k-slider k-inline-slider"
            aria-label={t('tools.tolerance')}
            min={2}
            max={60}
            step={1}
            value={tolerance}
            onChange={(e) => store.setState({ regionTolerance: Number(e.target.value) })}
          />
        </label>
      )}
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
