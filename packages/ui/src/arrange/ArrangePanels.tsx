// ui-arrange (K1) × ui-fn (arrange/digitize): the parameterised shaping commands — outline / offset
// (AR-16), divide (AR-12), simplify (IN-15), fill a hole (IN-16), step and repeat (SE-08) — open in
// the function panel (functions/functionPanel.ts): a drawer over the canvas attached to the
// properties panel, so the canvas beside it keeps taking clicks, zoom and pan. They used to float
// over the top of the canvas.
//
// Every change previews live on the canvas (`controller.preview`, latest wins); Apply commits one
// undo step and closes the function; Cancel, ✕ and Esc drop the preview (Esc also on the canvas
// while one of them is open: an uncommitted preview is on show). Hiding the drawer behind its tab
// keeps the values and the preview. The function closes by itself when its objects disappear
// (undo, delete, another tab).

import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { CircleDashed, PaintBucket, Repeat, Split, WandSparkles } from 'lucide-react';
import { newId, type Command, type ObjectId, type Path, type Point } from '@kasnak/engine-api';
import { useController } from '../app/context';
import { NumberField, Segmented } from '../components/common/controls';
import type { Controller } from '../store/controller';
import { closeFunctionPanel, openFunctionPanel, type FunctionSpec } from '../functions/functionPanel';
import { nextDuplicateOffset, stepAndRepeat, stepAndRepeatCommand } from './selection';
import { DEFAULT_OFFSET, planDivide, planFillHoles, planOffset, planSimplify, type OffsetParams, type OutlineStyle } from './shaping';
import type { ArrangePanel } from './state';

/** Function panel ids of the shaping commands. */
export const ARRANGE_FN: Record<ArrangePanel['kind'], string> = {
  offset: 'arrange.outline',
  divide: 'arrange.divide',
  simplify: 'arrange.simplify',
  fillHole: 'arrange.fillHoles',
  stepRepeat: 'arrange.stepRepeat',
};

const TITLE: Record<ArrangePanel['kind'], string> = {
  offset: 'arr.panel.offsetTitle',
  divide: 'arr.panel.divideTitle',
  simplify: 'arr.panel.simplifyTitle',
  fillHole: 'arr.panel.fillHoleTitle',
  stepRepeat: 'arr.panel.stepRepeatTitle',
};

const ICON: Record<ArrangePanel['kind'], ReactNode> = {
  offset: <CircleDashed size={15} aria-hidden />,
  divide: <Split size={15} aria-hidden />,
  simplify: <WandSparkles size={15} aria-hidden />,
  fillHole: <PaintBucket size={15} aria-hidden />,
  stepRepeat: <Repeat size={15} aria-hidden />,
};

/** Last values, so a function opens with what was used before (per app session). */
const memory = { offset: { ...DEFAULT_OFFSET } as OffsetParams, divide: 0.3, simplify: 0.2, holeOverlap: 0.5, holeMode: 'exact' as 'exact' | 'overlap', copies: 3 };

/** How a body ends its function: Apply (commit one step) or Cancel (drop the preview). */
interface FnEnd {
  /** Close the function and commit `cmd` (one undo step); the preview gives way to the result. */
  apply: (cmd: Command | null, select?: ObjectId[]) => Promise<boolean>;
  /** Close the function without a change (its `onClose` drops the preview). */
  cancel: () => void;
  /** Close the function before committing some other way (step and repeat). */
  closeForCommit: () => void;
}

const objectIds = (p: ArrangePanel): ObjectId[] => ('ids' in p ? p.ids : [p.id]);

/** The function panel spec of a shaping command for `panel`'s objects. */
function arrangeSpec(c: Controller, panel: ArrangePanel): FunctionSpec {
  const id = ARRANGE_FN[panel.kind];
  const ids = objectIds(panel);
  // Apply closes the function before its commit: the preview must not be dropped then (no flash of
  // the old stitches before the result arrives — the commit ends the preview itself).
  let committing = false;
  const end: FnEnd = {
    closeForCommit: () => {
      committing = true;
      closeFunctionPanel(c, id);
    },
    apply: (cmd, select) => {
      end.closeForCommit();
      if (!cmd) {
        c.cancelPreview();
        return Promise.resolve(false);
      }
      return c.exec(() => cmd, { select, endPreview: true });
    },
    cancel: () => closeFunctionPanel(c, id),
  };
  const key = `${panel.kind}:${ids.join(',')}`;
  return {
    id,
    title: (t) => t(TITLE[panel.kind]),
    icon: ICON[panel.kind],
    render: () => <ArrangeBody key={key} panel={panel} end={end} />,
    onClose: () => {
      if (!committing) c.cancelPreview();
    },
    // its preview belongs to these objects: gone (undo, delete, another tab) = closed
    appliesTo: (s) => !!s.design && ids.some((x) => s.design!.objects.some((o) => o.id === x)),
  };
}

/** Show a shaping command in the function panel (replacing any other function). */
export function openArrangeFunction(c: Controller, panel: ArrangePanel): void {
  openFunctionPanel(c, arrangeSpec(c, panel));
}

/** Close whichever shaping command is open (its preview is dropped). */
export function closeArrangeFunction(c: Controller): void {
  for (const id of Object.values(ARRANGE_FN)) closeFunctionPanel(c, id);
}

function ArrangeBody({ panel, end }: { panel: ArrangePanel; end: FnEnd }) {
  switch (panel.kind) {
    case 'offset':
      return <OffsetBody ids={panel.ids} end={end} />;
    case 'divide':
      return <DivideBody ids={panel.ids} end={end} />;
    case 'simplify':
      return <SimplifyBody id={panel.id} end={end} />;
    case 'fillHole':
      return <FillHoleBody id={panel.id} end={end} />;
    case 'stepRepeat':
      return <StepRepeatBody ids={panel.ids} end={end} />;
  }
}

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

/** The body: settings, an optional note, Cancel / Apply. Esc anywhere (not typing) cancels. */
function FnFrame({ children, end, onApply, applyDisabled, note }: { children: ReactNode; end: FnEnd; onApply: () => void; applyDisabled?: boolean; note?: ReactNode }) {
  const { t } = useTranslation();
  const c = useController();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (e.key !== 'Escape' || e.defaultPrevented || c.store.getState().dialog) return;
      // an open menu / list / popover takes its own Esc first
      if (el?.closest?.('[role="menu"], [role="listbox"], [role="dialog"], [data-radix-popper-content-wrapper]')) return;
      if (el && (['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName) || el.isContentEditable)) {
        const type = (el as HTMLInputElement).type;
        // a typed value takes its own Esc first; switches, sliders and radios do not
        if (el.tagName !== 'INPUT' || !['checkbox', 'radio', 'range', 'button'].includes(type)) return;
      }
      e.preventDefault();
      e.stopPropagation();
      end.cancel();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [c, end]);
  return (
    <div className="k-fn-section k-arr-fn">
      {children}
      {note && <div className="k-arr-fn-note">{note}</div>}
      <div className="k-inline-actions k-arr-fn-actions">
        <button type="button" className="k-btn ghost small" onClick={end.cancel}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" disabled={applyDisabled} onClick={onApply}>
          {t('arr.panel.apply')}
        </button>
      </div>
    </div>
  );
}

// ----- outline / offset (AR-16) ---------------------------------------------------------------------------

function OffsetBody({ ids, end }: { ids: ObjectId[]; end: FnEnd }) {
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
    <FnFrame end={end} applyDisabled={live.error} note={live.error ? t('arr.panel.nothing') : undefined} onApply={() => void live.commandFor(p).then((cmd) => end.apply(cmd, [id.current]))}>
      <NumberField label={t('arr.panel.distance')} value={p.distance} min={-10} max={20} step={0.5} decimals={2} unit="mm" slider onPreview={(v) => change({ distance: v })} onCommit={(v) => change({ distance: v })} />
      <Segmented ariaLabel={t('arr.panel.style')} value={p.style} options={styles} onChange={(v) => change({ style: v })} />
      {(p.style === 'satin' || p.style === 'ring') && (
        <NumberField label={t(p.style === 'ring' ? 'arr.panel.ringWidth' : 'arr.panel.width')} value={p.width} min={0.5} max={15} step={0.5} decimals={2} unit="mm" slider onPreview={(v) => change({ width: v })} onCommit={(v) => change({ width: v })} />
      )}
    </FnFrame>
  );
}

// ----- divide (AR-12) -------------------------------------------------------------------------------------

function DivideBody({ ids, end }: { ids: ObjectId[]; end: FnEnd }) {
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
    <FnFrame end={end} applyDisabled={live.error} onApply={() => void live.commandFor(overlap).then((cmd) => end.apply(cmd))}>
      <NumberField label={t('arr.panel.overlap')} hint={t('arr.panel.overlapHint')} value={overlap} min={0} max={3} step={0.1} decimals={2} unit="mm" slider onPreview={change} onCommit={change} />
    </FnFrame>
  );
}

// ----- simplify (IN-15) -----------------------------------------------------------------------------------

function SimplifyBody({ id, end }: { id: ObjectId; end: FnEnd }) {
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
    <FnFrame
      end={end}
      applyDisabled={live.error}
      note={counts && <span role="status">{t('arr.panel.nodes', { before: counts.before, after: counts.after })}</span>}
      onApply={() => void live.commandFor(tol).then((cmd) => end.apply(cmd, [id]))}
    >
      <NumberField label={t('arr.panel.tolerance')} hint={t('arr.panel.toleranceHint')} value={tol} min={0.02} max={3} step={0.05} decimals={2} unit="mm" slider onPreview={change} onCommit={change} />
    </FnFrame>
  );
}

// ----- fill a hole (IN-16) ----------------------------------------------------------------------------------

function FillHoleBody({ id, end }: { id: ObjectId; end: FnEnd }) {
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
    <FnFrame
      end={end}
      applyDisabled={live.error}
      onApply={() => void live.commandFor(params(mode, overlap)).then((cmd) => end.apply(cmd, cmd?.type === 'batch' ? cmd.commands.flatMap((x) => (x.type === 'add_object' ? [x.object.id] : [])) : undefined))}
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
    </FnFrame>
  );
}

// ----- step and repeat (SE-08) ------------------------------------------------------------------------------

function StepRepeatBody({ ids, end }: { ids: ObjectId[]; end: FnEnd }) {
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
    <FnFrame
      end={end}
      onApply={() => {
        // its own commit (it remembers the step for Duplicate); the commit ends the preview
        end.closeForCommit();
        void stepAndRepeat(c, ids, count, offset);
      }}
    >
      <NumberField label={t('arr.panel.copies')} value={count} min={1} max={50} step={1} decimals={0} slider onPreview={(v) => change(v, offset)} onCommit={(v) => change(v, offset)} />
      <NumberField label={t('arr.panel.offsetX')} value={offset.x} min={-100} max={100} step={0.5} decimals={2} unit="mm" onPreview={(v) => change(count, { ...offset, x: v })} onCommit={(v) => change(count, { ...offset, x: v })} />
      <NumberField label={t('arr.panel.offsetY')} value={offset.y} min={-100} max={100} step={0.5} decimals={2} unit="mm" onPreview={(v) => change(count, { ...offset, y: v })} onCommit={(v) => change(count, { ...offset, y: v })} />
    </FnFrame>
  );
}
