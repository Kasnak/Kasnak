// ui-arrange (K1): floating panels of the parameterised commands — outline / offset (AR-16),
// divide (AR-12), simplify (IN-15), fill a hole (IN-16), step and repeat (SE-08). Non-modal, at
// the top of the canvas; every change previews live on the canvas (`controller.preview`, latest
// wins), Apply commits one undo step, Cancel / Esc drops the preview.

import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { newId, type Command, type ObjectId, type Path, type Point } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { NumberField, Segmented } from '../components/common/controls';
import type { Controller } from '../store/controller';
import { closePanel } from './actions';
import { nextDuplicateOffset, stepAndRepeat, stepAndRepeatCommand } from './selection';
import { DEFAULT_OFFSET, planDivide, planFillHoles, planOffset, planSimplify, type OffsetParams, type OutlineStyle } from './shaping';
import type { ArrangePanel } from './state';

/** Last values, so a panel opens with what was used before (per app session). */
const memory = { offset: { ...DEFAULT_OFFSET } as OffsetParams, divide: 0.3, simplify: 0.2, holeOverlap: 0.5, holeMode: 'exact' as 'exact' | 'overlap', copies: 3 };

/**
 * Runs `plan` for the latest parameters only (one at a time, newest wins) and shows the result
 * as a live preview. Returns `run(params)` and the last planned command.
 */
function useLivePlan<P>(c: Controller, plan: (p: P) => Promise<Command | null>) {
  const busy = useRef(false);
  const next = useRef<{ p: P } | null>(null);
  const last = useRef<{ p: P; cmd: Command | null } | null>(null);
  const alive = useRef(true);
  const [error, setError] = useState(false);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const pump = async () => {
    busy.current = true;
    while (next.current && alive.current) {
      const { p } = next.current;
      next.current = null;
      try {
        const cmd = await plan(p);
        if (!alive.current) break;
        last.current = { p, cmd };
        setError(!cmd);
        if (cmd) c.preview(cmd);
        else c.cancelPreview();
      } catch {
        if (alive.current) setError(true);
      }
    }
    busy.current = false;
  };
  const run = (p: P) => {
    next.current = { p };
    if (!busy.current) void pump();
  };
  /** The command for `p` (reuses the last preview when it is for the same values). */
  const commandFor = async (p: P): Promise<Command | null> => (last.current && JSON.stringify(last.current.p) === JSON.stringify(p) ? last.current.cmd : plan(p));
  return { run, commandFor, error };
}

function PanelFrame({ title, children, onApply, onCancel, applyDisabled, note }: { title: string; children: ReactNode; onApply: () => void; onCancel: () => void; applyDisabled?: boolean; note?: ReactNode }) {
  const { t } = useTranslation();
  return (
    <div
      className="k-arr-panel"
      role="dialog"
      aria-modal="false"
      aria-label={title}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          onCancel();
        }
      }}
    >
      <div className="k-arr-panel-title">{title}</div>
      <div className="k-arr-panel-body">{children}</div>
      {note && <div className="k-arr-panel-note">{note}</div>}
      <div className="k-arr-panel-actions">
        <button type="button" className="k-btn ghost small" onClick={onCancel}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" disabled={applyDisabled} onClick={onApply}>
          {t('arr.panel.apply')}
        </button>
      </div>
    </div>
  );
}

/** Apply: commit the planned command as one undo step and close. */
async function commit(c: Controller, cmd: Command | null, select?: ObjectId[]): Promise<boolean> {
  closePanel(c);
  if (!cmd) {
    c.cancelPreview();
    return false;
  }
  return c.exec(() => cmd, { select, endPreview: true });
}

function cancel(c: Controller) {
  c.cancelPreview();
  closePanel(c);
}

// ----- outline / offset (AR-16) ---------------------------------------------------------------------------

function OffsetPanel({ ids }: { ids: ObjectId[] }) {
  const { t } = useTranslation();
  const c = useController();
  const [p, setP] = useState<OffsetParams>(memory.offset);
  const base = useRef<Path | null>(null);
  const id = useRef(newId());
  const live = useLivePlan<OffsetParams>(c, (q) => (base.current ? planOffset(c, ids, base.current, q, id.current) : Promise.resolve(null)));
  useEffect(() => {
    let off = false;
    void c.engine.geometry
      ?.outline(ids)
      .then((b) => {
        if (off) return;
        base.current = b;
        live.run(p);
      })
      .catch(() => undefined);
    return () => {
      off = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [c, ids]);
  const change = (patch: Partial<OffsetParams>) => {
    const next = { ...p, ...patch };
    setP(next);
    memory.offset = next;
    if (base.current) live.run(next);
  };
  const styles: { value: OutlineStyle; label: string }[] = [
    { value: 'run', label: t('arr.panel.styles.run') },
    { value: 'bean', label: t('arr.panel.styles.bean') },
    { value: 'satin', label: t('arr.panel.styles.satin') },
    { value: 'ring', label: t('arr.panel.styles.ring') },
  ];
  return (
    <PanelFrame
      title={t('arr.panel.offsetTitle')}
      onCancel={() => cancel(c)}
      applyDisabled={live.error}
      note={live.error ? t('arr.panel.nothing') : undefined}
      onApply={() => void live.commandFor(p).then((cmd) => commit(c, cmd, [id.current]))}
    >
      <NumberField label={t('arr.panel.distance')} value={p.distance} min={-10} max={20} step={0.5} decimals={2} unit="mm" slider onPreview={(v) => change({ distance: v })} onCommit={(v) => change({ distance: v })} />
      <Segmented ariaLabel={t('arr.panel.style')} value={p.style} options={styles} onChange={(v) => change({ style: v })} />
      {(p.style === 'satin' || p.style === 'ring') && (
        <NumberField label={t(p.style === 'ring' ? 'arr.panel.ringWidth' : 'arr.panel.width')} value={p.width} min={0.5} max={15} step={0.5} decimals={2} unit="mm" slider onPreview={(v) => change({ width: v })} onCommit={(v) => change({ width: v })} />
      )}
    </PanelFrame>
  );
}

// ----- divide (AR-12) -------------------------------------------------------------------------------------

function DividePanel({ ids }: { ids: ObjectId[] }) {
  const { t } = useTranslation();
  const c = useController();
  const [overlap, setOverlap] = useState(memory.divide);
  const live = useLivePlan<number>(c, (v) => planDivide(c, ids, v));
  useEffect(() => {
    live.run(overlap);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const change = (v: number) => {
    setOverlap(v);
    memory.divide = v;
    live.run(v);
  };
  return (
    <PanelFrame title={t('arr.panel.divideTitle')} onCancel={() => cancel(c)} applyDisabled={live.error} onApply={() => void live.commandFor(overlap).then((cmd) => commit(c, cmd))}>
      <NumberField label={t('arr.panel.overlap')} hint={t('arr.panel.overlapHint')} value={overlap} min={0} max={3} step={0.1} decimals={2} unit="mm" slider onPreview={change} onCommit={change} />
    </PanelFrame>
  );
}

// ----- simplify (IN-15) -----------------------------------------------------------------------------------

function SimplifyPanel({ id }: { id: ObjectId }) {
  const { t } = useTranslation();
  const c = useController();
  const [tol, setTol] = useState(memory.simplify);
  const [counts, setCounts] = useState<{ before: number; after: number } | null>(null);
  const live = useLivePlan<number>(c, async (v) => {
    const r = await planSimplify(c, id, v);
    setCounts(r ? { before: r.before, after: r.after } : null);
    return r?.cmd ?? null;
  });
  useEffect(() => {
    live.run(tol);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const change = (v: number) => {
    setTol(v);
    memory.simplify = v;
    live.run(v);
  };
  return (
    <PanelFrame
      title={t('arr.panel.simplifyTitle')}
      onCancel={() => cancel(c)}
      applyDisabled={live.error}
      note={counts && <span role="status">{t('arr.panel.nodes', { before: counts.before, after: counts.after })}</span>}
      onApply={() => void live.commandFor(tol).then((cmd) => commit(c, cmd, [id]))}
    >
      <NumberField label={t('arr.panel.tolerance')} hint={t('arr.panel.toleranceHint')} value={tol} min={0.02} max={3} step={0.05} decimals={2} unit="mm" slider onPreview={change} onCommit={change} />
    </PanelFrame>
  );
}

// ----- fill a hole (IN-16) ----------------------------------------------------------------------------------

function FillHolePanel({ id }: { id: ObjectId }) {
  const { t } = useTranslation();
  const c = useController();
  const geo = !!c.engine.geometry;
  const [mode, setMode] = useState<'exact' | 'overlap'>(geo ? memory.holeMode : 'exact');
  const [overlap, setOverlap] = useState(memory.holeOverlap);
  const ids = useRef<ObjectId[]>(Array.from({ length: 64 }, () => newId()));
  const params = (m: 'exact' | 'overlap', v: number) => (m === 'exact' ? 0 : v);
  const live = useLivePlan<number>(c, (v) => planFillHoles(c, id, v, ids.current));
  useEffect(() => {
    live.run(params(mode, overlap));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const change = (m: 'exact' | 'overlap', v: number) => {
    setMode(m);
    setOverlap(v);
    memory.holeMode = m;
    memory.holeOverlap = v;
    live.run(params(m, v));
  };
  return (
    <PanelFrame
      title={t('arr.panel.fillHoleTitle')}
      onCancel={() => cancel(c)}
      applyDisabled={live.error}
      onApply={() => void live.commandFor(params(mode, overlap)).then((cmd) => commit(c, cmd, cmd?.type === 'batch' ? cmd.commands.flatMap((x) => (x.type === 'add_object' ? [x.object.id] : [])) : undefined))}
    >
      <Segmented
        ariaLabel={t('arr.panel.holeMode')}
        value={mode}
        options={[
          { value: 'exact', label: t('arr.panel.exact') },
          ...(geo ? [{ value: 'overlap' as const, label: t('arr.panel.withOverlap') }] : []),
        ]}
        onChange={(m) => change(m, overlap)}
      />
      {mode === 'overlap' && <NumberField label={t('arr.panel.overlap')} value={overlap} min={0.1} max={3} step={0.1} decimals={2} unit="mm" slider onPreview={(v) => change('overlap', v)} onCommit={(v) => change('overlap', v)} />}
    </PanelFrame>
  );
}

// ----- step and repeat (SE-08) ------------------------------------------------------------------------------

function StepRepeatPanel({ ids }: { ids: ObjectId[] }) {
  const { t } = useTranslation();
  const c = useController();
  const [count, setCount] = useState(memory.copies);
  const [offset, setOffset] = useState<Point>(() => nextDuplicateOffset(c.store.getState()));
  const live = useLivePlan<{ count: number; offset: Point }>(c, async (q) => {
    const d = c.store.getState().design;
    return d ? stepAndRepeatCommand(d, ids, q.count, q.offset) : null;
  });
  useEffect(() => {
    live.run({ count, offset });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const change = (n: number, o: Point) => {
    setCount(n);
    setOffset(o);
    memory.copies = n;
    live.run({ count: n, offset: o });
  };
  return (
    <PanelFrame
      title={t('arr.panel.stepRepeatTitle')}
      onCancel={() => cancel(c)}
      onApply={() => {
        c.cancelPreview();
        closePanel(c);
        void stepAndRepeat(c, ids, count, offset);
      }}
    >
      <NumberField label={t('arr.panel.copies')} value={count} min={1} max={50} step={1} decimals={0} slider onPreview={(v) => change(v, offset)} onCommit={(v) => change(v, offset)} />
      <NumberField label={t('arr.panel.offsetX')} value={offset.x} min={-100} max={100} step={0.5} decimals={2} unit="mm" onPreview={(v) => change(count, { ...offset, x: v })} onCommit={(v) => change(count, { ...offset, x: v })} />
      <NumberField label={t('arr.panel.offsetY')} value={offset.y} min={-100} max={100} step={0.5} decimals={2} unit="mm" onPreview={(v) => change(count, { ...offset, y: v })} onCommit={(v) => change(count, { ...offset, y: v })} />
    </PanelFrame>
  );
}

// ----- host ---------------------------------------------------------------------------------------------

function panelKey(p: ArrangePanel): string {
  return `${p.kind}:${'ids' in p ? p.ids.join(',') : p.id}`;
}

export function ArrangePanelView() {
  const c = useController();
  const panel = useApp((s) => s.arrangeUi.panel);
  // A tab switch or the objects disappearing closes the panel (its preview belongs to them).
  const valid = useApp((s) => {
    const p = s.arrangeUi.panel;
    if (!p || !s.design) return false;
    const ids = 'ids' in p ? p.ids : [p.id];
    return ids.some((id) => s.design!.objects.some((o) => o.id === id));
  });
  useEffect(() => {
    if (panel && !valid) cancel(c);
  }, [panel, valid, c]);
  // Esc anywhere (not typing) cancels the open panel.
  useEffect(() => {
    if (!panel) return;
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (e.key !== 'Escape' || e.defaultPrevented || (el && ['INPUT', 'TEXTAREA'].includes(el.tagName))) return;
      e.preventDefault();
      e.stopPropagation();
      cancel(c);
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [panel, c]);
  if (!panel || !valid) return null;
  const key = panelKey(panel);
  switch (panel.kind) {
    case 'offset':
      return <OffsetPanel key={key} ids={panel.ids} />;
    case 'divide':
      return <DividePanel key={key} ids={panel.ids} />;
    case 'simplify':
      return <SimplifyPanel key={key} id={panel.id} />;
    case 'fillHole':
      return <FillHolePanel key={key} id={panel.id} />;
    case 'stepRepeat':
      return <StepRepeatPanel key={key} ids={panel.ids} />;
  }
}
