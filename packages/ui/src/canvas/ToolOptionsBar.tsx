// The active tool's options as a compact chip in a bottom corner of the canvas (it moves to the
// other corner when the selection is there). The tool's hint goes to the status bar (UX F5).

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useStore } from 'zustand';
import { Check, Eraser, Sticker, X } from 'lucide-react';
import { useApp, useAppStore, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { NumberInput } from '../components/common/NumberInput';
import { Segmented } from '../components/common/controls';
import { switchStitch } from '../lib/objects';
import { isClosedPath } from '../lib/bezier';
import type { Tool } from '../tools';
import { NewStitchChip } from '../components/panels/NewStitchPickers';
import { TraceOptions } from '../tools/TraceOptions';
import { ReshapeOptions } from '../tools/ReshapeOptions';
import { KnifeOverlapField, ManualTripleChip, RectRadiusField, SnapChip, SNAP_TOOLS } from '../tools/K1Options';
import { OutlineControls } from '../components/dialogs/OutlineControls';
import { Switch } from '../components/common/controls';
import { selectionBox } from '../tools/handles';
import { worldToScreen } from '../lib/view';
import { RegionModeChip } from '../shell/RegionModeChip'; // ui-shell (IN-20)
import { EnvelopeChip, LettersChip } from '../lettering/LetteringChip'; // ui-lettering (K4)
import { DECOR_TOOLS, DecorToolChip } from '../decor/DecorToolChip'; // ui-decor (K5)
import { TransformBar } from './TransformBar'; // ui-fixes (owner report 2026-10-26)
import { BrushOptions } from '../brushes/BrushOptions';
import { BRUSH_TOOLS } from '../brushes/tools';
import { removeAreas } from '../builders/shapeBuilderTool';
import { FINISH_TOOLS } from '../store/controller';
import { coarsePointer } from '../app/device';

export function ToolOptionsBar({ tool: toolImpl }: { tool: Tool }) {
  const { t } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const tool = useApp((s) => s.tool);
  const sides = useApp((s) => s.polygonSides);
  const points = useApp((s) => s.starPoints);
  const tolerance = useApp((s) => s.regionTolerance);
  const nextPointKind = useApp((s) => s.nextPointKind);
  const regionOutlines = useApp((s) => s.digitizePrefs.outlines);
  const simulator = useApp((s) => s.simulator.open);
  const empty = useApp((s) => (s.design?.objects.length ?? 0) === 0);
  const hasSelection = useApp((s) => s.selection.length > 0);
  const handleMode = useApp((s) => s.handleMode);
  // Hints may depend on the selection and the tool's progress: re-render when they change.
  useApp((s) => s.selection);
  const drawing = useApp((s) => s.toolPreview !== null);
  const touchMode = useApp((s) => s.touchMode) || coarsePointer(); // a finger needs the buttons also without large targets
  const finish = touchMode && drawing && FINISH_TOOLS.has(tool);
  const removing = useStore(removeAreas, (s) => s.on);
  const closedSelection = useApp((s) => {
    if (s.selection.length !== 1 || !s.design) return null;
    const o = s.design.objects.find((x) => x.id === s.selection[0]);
    return o && o.shape.type === 'path' && isClosedPath(o.shape.path) && o.stitch.type !== 'applique' && !o.locked ? o.id : null;
  });
  // A design start / end pick (SQ-11, lib/pointPick.ts) shows its own hint.
  const pointPick = useApp((s) => s.pointPick);
  const hint = simulator ? null : pointPick ? pointPick.hint : toolImpl.hint();
  useEffect(() => {
    if (store.getState().toolHint !== hint) store.setState({ toolHint: hint });
  }, [hint, store]);
  useEffect(() => () => store.setState({ toolHint: null }), [store]);

  // Which corner: away from the selection box.
  const ref = useRef<HTMLDivElement>(null);
  const [right, setRight] = useState(false);
  const box = useApp((s) => {
    const b = selectionBox(s);
    if (!b) return null;
    const a = worldToScreen(s.view, s.viewport, b.min);
    const z = worldToScreen(s.view, s.viewport, b.max);
    return `${Math.round(a.x)},${Math.round(a.y)},${Math.round(z.x)},${Math.round(z.y)}`;
  });
  useLayoutEffect(() => {
    const el = ref.current;
    const parent = el?.parentElement;
    if (!el || !parent || !box) {
      setRight(false);
      return;
    }
    const [x0, y0, x1, y1] = box.split(',').map(Number);
    const p = parent.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    const w = r.width || 200;
    const h = r.height || 36;
    // left chip rect in canvas coordinates (as positioned by CSS: bottom-left)
    const left = { x0: 28, y0: p.height - 12 - h, x1: 28 + w, y1: p.height - 12 };
    const hits = x0 < left.x1 + 8 && x1 > left.x0 - 8 && y0 < left.y1 + 8 && y1 > left.y0 - 8;
    setRight(hits);
  }, [box, tool]);

  const showSkew = tool === 'select' && hasSelection;
  // Which "new stitch" pickers a drawing tool uses (closed shapes → fills, open paths → lines).
  const fillsPicker = ['rect', 'ellipse', 'polygon', 'star', 'closedShape', 'line', 'pen', 'freehand', 'fillBrush'].includes(tool);
  const linesPicker = ['openShape', 'line', 'pen', 'freehand'].includes(tool);
  // Line / satin line place points too, but Alt there only places freely and they don't snap to image edges.
  const lineTool = tool === 'line' || tool === 'satin';
  const pointTool = tool === 'closedShape' || tool === 'openShape' || lineTool;
  const hasOptions =
    finish || (touchMode && tool === 'shapeBuilder') || showSkew || (tool === 'applique' && !!closedSelection) || tool === 'polygon' || tool === 'star' || tool === 'region' || tool === 'nodes' || fillsPicker || linesPicker || SNAP_TOOLS.has(tool) || tool === 'letters' || tool === 'envelope' || DECOR_TOOLS.has(tool) || BRUSH_TOOLS.has(tool); // ui-lettering (K4), ui-decor (K5)
  if (simulator || (tool === 'select' && empty) || !hasOptions) return null;
  return (
    <div ref={ref} className={`k-tool-options${right ? ' right' : ''}`}>
      {/* no keyboard for Enter and Esc (D-121); first, because a phone scrolls the rest of this bar */}
      {finish && (
        <>
          <button type="button" className="k-btn small primary" onClick={() => toolImpl.key?.(new KeyboardEvent('keydown', { key: 'Enter' }))}>
            <Check size={14} aria-hidden /> {t('nodes.done')}
          </button>
          <button type="button" className="k-btn small" onClick={() => toolImpl.cancel()}>
            <X size={14} aria-hidden /> {t('common.cancel')}
          </button>
        </>
      )}
      {/* Alt+drag for those with a keyboard */}
      {touchMode && tool === 'shapeBuilder' && (
        <button type="button" className={`k-chip${removing ? ' on' : ''}`} aria-pressed={removing} onClick={() => removeAreas.setState({ on: !removing })}>
          <Eraser size={14} aria-hidden /> {t('builders.cmd.remove')}
        </button>
      )}
      {showSkew && (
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
      {/* ui-shell (IN-20): what a click makes — fill, satin, centre run, outline run */}
      {tool === 'region' && <RegionModeChip />}
      {tool === 'region' && (
        <span className="k-inline-field">
          {t('digitize.outlines')}
          <Switch checked={regionOutlines} label={t('digitize.outlines')} onChange={(v) => c.setDigitizePrefs({ outlines: v })} />
          {regionOutlines && <OutlineControls inline />}
        </span>
      )}
      {pointTool && (
        <Segmented<'corner' | 'curve'>
          ariaLabel={t('tools.nextPoint')}
          value={nextPointKind}
          options={[
            { value: 'corner', label: t('tools.pointCorner') },
            { value: 'curve', label: t('tools.pointCurve'), description: lineTool ? undefined : t('tools.pointCurveHint') },
          ]}
          onChange={(k) => store.setState({ nextPointKind: k })}
        />
      )}
      {pointTool && <TraceOptions lineTool={lineTool} />}
      {tool === 'rect' && <RectRadiusField />}
      {tool === 'manual' && <ManualTripleChip />}
      {tool === 'knife' && <KnifeOverlapField />}
      {SNAP_TOOLS.has(tool) && <SnapChip />}
      {/* ui-fixes (owner report 2026-10-26): position, size, rotation, flips (was the panel's Transform section) */}
      {showSkew && <TransformBar />}
      {tool === 'nodes' && <ReshapeOptions />}
      {/* ui-lettering (K4): selected letters (LT-10), envelope presets (LT-11) */}
      {tool === 'letters' && <LettersChip />}
      {tool === 'envelope' && <EnvelopeChip />}
      {/* ui-decor (K5): guide curves, split lines, stamp */}
      {DECOR_TOOLS.has(tool) && <DecorToolChip />}
      {BRUSH_TOOLS.has(tool) && <BrushOptions />}
      {(fillsPicker || linesPicker) && <NewStitchChip fills={fillsPicker} lines={linesPicker} />}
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
