// "Round corners…": radius and style (round / inverted / chamfer) for every sharp corner of the
// selected paths, in the function panel (a drawer over the canvas: the canvas never resizes and
// keeps taking clicks). Every change previews live; Apply commits one undo step.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { SquareRoundCorner } from 'lucide-react';
import type { Command, Design, KObject, ObjectId } from '@kasnak/engine-api';
import { useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { NumberField, Segmented } from '../components/common/controls';
import { transformPath } from '../lib/bezier';
import { withWorldShape } from '../arrange/shaping';
import { closeFunctionPanel, openFunctionPanel } from '../functions/functionPanel';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { largestRadius, roundCorners, sharpCorners, type CornerStyle } from './roundCorners';

export const ROUND_CORNERS_FN = 'builders.roundCorners';

const worldPathOf = (o: KObject) => (o.shape.type === 'path' ? (o.transform ? transformPath(o.shape.path, o.transform) : o.shape.path) : null);

/** Selected, unlocked path objects with at least one sharp corner. */
export function cornerObjects(s: Pick<AppState, 'design' | 'selection'>): KObject[] {
  return s.design?.objects.filter((o) => s.selection.includes(o.id) && !o.locked && o.shape.type === 'path' && sharpCorners(o.shape.path).length > 0) ?? [];
}

export const canRoundCorners = (s: AppState) => cornerObjects(s).length > 0;

/** The edit rounding every sharp corner of `ids` (world radius `r`), or null. */
export function planRoundCorners(d: Design, ids: ObjectId[], r: number, style: CornerStyle): Command | null {
  const cmds: Command[] = [];
  for (const o of d.objects) {
    const w = ids.includes(o.id) ? worldPathOf(o) : null;
    if (!w) continue;
    const rounded = roundCorners(w, r, style);
    if (rounded !== w) cmds.push({ type: 'update_object', object: withWorldShape(o, rounded) });
  }
  return cmds.length ? { type: 'batch', commands: cmds, label: cmdLabel('builders.cmd.roundCorners') } : null;
}

/** Last values (per app session). */
const memory = { r: 2, style: 'round' as CornerStyle };

export function openRoundCorners(c: Controller): void {
  const ids = cornerObjects(c.store.getState()).map((o) => o.id);
  if (!ids.length) {
    c.toast('info', c.t('builders.round.none'));
    return;
  }
  let committing = false;
  openFunctionPanel(c, {
    id: ROUND_CORNERS_FN,
    title: (t) => t('builders.round.title'),
    icon: <SquareRoundCorner size={15} aria-hidden />,
    render: () => (
      <RoundCornersBody
        key={ids.join(',')}
        ids={ids}
        onDone={(cmd) => {
          committing = !!cmd;
          closeFunctionPanel(c, ROUND_CORNERS_FN);
          if (cmd) void c.exec(() => cmd, { endPreview: true });
        }}
      />
    ),
    onClose: () => {
      if (!committing) c.cancelPreview();
    },
    appliesTo: (s) => !!s.design && ids.some((x) => s.design!.objects.some((o) => o.id === x)),
  });
}

function RoundCornersBody({ ids, onDone }: { ids: ObjectId[]; onDone: (cmd: Command | null) => void }) {
  const { t } = useTranslation();
  const c = useController();
  const [r, setR] = useState(memory.r);
  const [style, setStyle] = useState<CornerStyle>(memory.style);
  // the most any corner can take (the slider's range); computed once from the objects as opened
  const max = useRef(
    Math.max(
      0.5,
      ...(c.store.getState().design?.objects ?? []).filter((o) => ids.includes(o.id)).map((o) => {
        const w = worldPathOf(o);
        return w ? largestRadius(w) : 0;
      }),
    ),
  );
  const count = (c.store.getState().design?.objects ?? []).filter((o) => ids.includes(o.id)).reduce((n, o) => n + (o.shape.type === 'path' ? sharpCorners(o.shape.path).length : 0), 0);
  const plan = (v: number, st: CornerStyle) => {
    const d = c.store.getState().design;
    return d ? planRoundCorners(d, ids, v, st) : null;
  };
  const show = (v: number, st: CornerStyle) => {
    const cmd = plan(v, st);
    if (cmd) c.preview(cmd);
    else c.cancelPreview();
  };
  useEffect(() => {
    show(r, style);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const change = (v: number, st: CornerStyle) => {
    setR(v);
    setStyle(st);
    memory.r = v;
    memory.style = st;
    show(v, st);
  };
  const styles: { value: CornerStyle; label: string }[] = [
    { value: 'round', label: t('builders.round.round') },
    { value: 'inverted', label: t('builders.round.inverted') },
    { value: 'chamfer', label: t('builders.round.chamfer') },
  ];
  return (
    <div className="k-fn-section k-arr-fn">
      <NumberField label={t('builders.round.radius')} hint={t('builders.round.radiusHint')} value={r} min={0} max={Math.round(max.current * 10) / 10} hardMax={500} step={0.1} decimals={2} unit="mm" slider onPreview={(v) => change(v, style)} onCommit={(v) => change(v, style)} />
      <Segmented ariaLabel={t('builders.round.style')} value={style} options={styles} onChange={(v) => change(r, v)} />
      <div className="k-arr-fn-note" role="status">
        {t('builders.round.count', { count })}
      </div>
      <div className="k-inline-actions k-arr-fn-actions">
        <button type="button" className="k-btn ghost small" onClick={() => onDone(null)}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" disabled={r <= 0} onClick={() => onDone(plan(r, style))}>
          {t('arr.panel.apply')}
        </button>
      </div>
    </div>
  );
}
