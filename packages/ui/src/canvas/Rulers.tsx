// Top and left rulers in the user's length unit (origin = hoop centre). Guides (CV-05) are marked
// on them; dragging out of a ruler makes a guide (handled by CanvasView / tools/guides.ts). The
// corner square holds a gear: a non-modal popover with the ruler settings (unit, rulers, grid).

import { memo, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Settings } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { SwitchRow } from '../components/common/controls';
import { UnitsPicker } from '../components/panels/UnitsPicker';
import { GridFields } from '../components/dialogs/SimpleDialogs';
import { gridSteps, visibleRect } from '../lib/view';
import { formatLength, isInch, niceLengthStep } from '../lib/units';
import { useLengthUnit } from '../components/common/useLengthUnit';

export const RULER_SIZE = 20;

/** Minor / major tick spacing (mm) at a zoom (px per mm) for a unit. */
export function rulerSteps(zoom: number, unit: ReturnType<typeof useLengthUnit>): { minor: number; major: number } {
  if (!isInch(unit)) return gridSteps(zoom, 8);
  const minor = niceLengthStep(8 / zoom, unit);
  let major = niceLengthStep(50 / zoom, unit);
  if (Math.abs(major / minor - Math.round(major / minor)) > 1e-6) major = minor * Math.ceil(major / minor);
  return { minor, major: Math.max(major, minor) };
}

export const Rulers = memo(function Rulers() {
  const { i18n } = useTranslation();
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const guides = useApp((s) => s.design?.guides);
  const unit = useLengthUnit();
  const { zoom } = view;
  const { minor, major } = rulerSteps(zoom, unit);
  const labelStep = major * (major * zoom < 50 ? 2 : 1);
  const vis = visibleRect(view, viewport);
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  const label = (v: number) => formatLength(v, unit, { locale: i18n.language, decimals: 2, denominator: 64 });

  const ticks = (from: number, to: number) => {
    const out: { v: number; major: boolean; label: boolean }[] = [];
    const start = Math.floor(from / minor) * minor;
    for (let k = 0; ; k++) {
      const v = start + k * minor;
      if (v > to) break;
      const isMajor = Math.abs(v / major - Math.round(v / major)) < 1e-6;
      const isLabel = Math.abs(v / labelStep - Math.round(v / labelStep)) < 1e-6;
      out.push({ v: Math.round(v * 1000) / 1000, major: isMajor, label: isLabel });
      if (out.length > 600) break;
    }
    return out;
  };

  const xt = ticks(vis.min.x, vis.max.x);
  const yt = ticks(vis.min.y, vis.max.y);
  let xd = '';
  for (const tk of xt) {
    const x = Math.round(tk.v * zoom + tx) + 0.5;
    const h = tk.major ? 8 : 4;
    xd += `M${x} ${RULER_SIZE}V${RULER_SIZE - h}`;
  }
  let yd = '';
  for (const tk of yt) {
    const y = Math.round(tk.v * zoom + ty) + 0.5;
    const w = tk.major ? 8 : 4;
    yd += `M${RULER_SIZE} ${y}H${RULER_SIZE - w}`;
  }
  // guide markers: small triangles pointing into the canvas
  let gx = '';
  let gy = '';
  for (const g of guides ?? []) {
    if (g.orientation === 'vertical') {
      const x = g.position * zoom + tx;
      gx += `M${x - 4} ${RULER_SIZE - 6}L${x + 4} ${RULER_SIZE - 6}L${x} ${RULER_SIZE}Z`;
    } else {
      const y = g.position * zoom + ty;
      gy += `M${RULER_SIZE - 6} ${y - 4}L${RULER_SIZE - 6} ${y + 4}L${RULER_SIZE} ${y}Z`;
    }
  }

  return (
    // Decoration only: screen readers skip the ruler numbers (UX F29); the corner gear is a real button.
    <div className="k-rulers">
      <svg className="k-ruler k-ruler-top" width={viewport.width} height={RULER_SIZE} aria-hidden="true">
        <rect width={viewport.width} height={RULER_SIZE} className="k-ruler-bg" />
        <path d={xd} className="k-ruler-ticks" />
        {gx && <path d={gx} className="k-ruler-guide" />}
        {xt
          .filter((tk) => tk.label)
          .map((tk) => (
            <text key={tk.v} x={tk.v * zoom + tx + 3} y={10} className="k-ruler-label">
              {label(tk.v)}
            </text>
          ))}
      </svg>
      <svg className="k-ruler k-ruler-left" width={RULER_SIZE} height={viewport.height} aria-hidden="true">
        <rect width={RULER_SIZE} height={viewport.height} className="k-ruler-bg" />
        <path d={yd} className="k-ruler-ticks" />
        {gy && <path d={gy} className="k-ruler-guide" />}
        {yt
          .filter((tk) => tk.label)
          .map((tk) => (
            <text
              key={tk.v}
              x={10}
              y={tk.v * zoom + ty + 3}
              className="k-ruler-label"
              transform={`rotate(-90 10 ${tk.v * zoom + ty + 3})`}
            >
              {label(tk.v)}
            </text>
          ))}
      </svg>
      <RulerCorner />
    </div>
  );
});

const stop = (e: SyntheticEvent) => e.stopPropagation();

/** The gear in the ruler corner and its popover: the app-wide length unit, rulers and grid. */
const RulerCorner = memo(function RulerCorner() {
  const { t } = useTranslation();
  const c = useController();
  const showRulers = useApp((s) => s.showRulers);
  const showGrid = useApp((s) => s.showGrid);
  return (
    // Clicks on the gear or in its popover (React bubbles through the portal) never reach the canvas.
    <div className="k-ruler-corner" onPointerDown={stop} onDoubleClick={stop} onContextMenu={stop}>
      <Popover.Root>
        <Popover.Trigger asChild>
          <button type="button" className="k-ruler-gear" aria-label={t('shell.ruler.settings')} title={t('shell.ruler.settings')}>
            <Settings size={13} aria-hidden />
          </button>
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content className="k-popover k-ruler-popover" side="bottom" align="start" sideOffset={4} collisionPadding={8} aria-label={t('shell.ruler.title')}>
            <h4 className="k-popover-title">{t('shell.ruler.title')}</h4>
            <UnitsPicker showHint={false} />
            <SwitchRow label={t('view.rulers')} checked={showRulers} onChange={(v) => c.setPref('showRulers', v)} />
            <SwitchRow label={t('view.grid')} checked={showGrid} onChange={(v) => c.setPref('showGrid', v)} />
            <GridFields />
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
});
