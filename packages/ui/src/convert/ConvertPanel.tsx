// D-118: "Convert to objects" in the function panel (Shape menu, context menu, command palette, and
// the button under an imported object's stitch hint). Stitches from a machine file become satin,
// fill and running objects (engine `convertStitches`, pure): the panel shows the stitches before
// and after side by side and what was found; Convert applies the commands as one `batch` (one
// undo step). The originals stay in the design, hidden. Only offered when the engine has it.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Shapes } from 'lucide-react';
import type { ConvertStitchesReport, ConvertStitchesResult, KObject, ObjectId, PatternData } from '@kasnak/engine-api';
import type { Action } from '../app/actions';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { closeFunctionPanel, openFunctionPanel } from '../functions/functionPanel';
import { FieldRow, Segmented } from '../components/common/controls';
import { errorMessage, formatInt } from '../lib/format';
import { unionRects } from '../lib/geometry';
import { rectToBounds, type BoundsLike } from '../lib/preview';
import { stitchLayer } from '../production/mockup';

export const CONVERT_FN = 'shape.convertStitches';

/** Stitches from a machine file the engine converts: visible, unlocked, sewn (no guide), not warped. */
export const convertible = (o: KObject): boolean =>
  o.stitch.type === 'imported' && o.shape.type === 'stitches' && o.visible && !o.locked && !o.guide && !o.envelope;

const allConvertible = (s: AppState): KObject[] => s.design?.objects.filter(convertible) ?? [];
const selectedConvertible = (s: AppState): ObjectId[] => {
  const set = new Set(s.selection);
  return allConvertible(s).filter((o) => set.has(o.id)).map((o) => o.id);
};

export function openConvertPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: CONVERT_FN,
    title: (t) => t('convert.title'),
    icon: <Shapes size={15} aria-hidden />,
    render: () => <ConvertBody />,
  });
}

export function convertAction(c: Controller): Action {
  return {
    id: CONVERT_FN,
    group: 'shape',
    label: 'convert.action',
    icon: Shapes,
    available: !!c.engine.convertStitches,
    enabled: (s) => allConvertible(s).length > 0,
    run: () => openConvertPanel(c),
  };
}

const ROWS: [keyof ConvertStitchesReport, string][] = [
  ['satins', 'convert.rows.satins'],
  ['fills', 'convert.rows.fills'],
  ['runs', 'convert.rows.runs'],
  ['triple_runs', 'convert.rows.triples'],
  ['kept', 'convert.rows.kept'],
];

/** One picture of stitches over `area`, drawn to fit its box. */
function Picture({ pattern, area, label }: { pattern: PatternData | null; area: BoundsLike | null; label: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const realistic = useController().engine.features.realisticRender;
  useEffect(() => {
    const cv = ref.current;
    if (!cv) return;
    // Nothing (yet): an empty picture, never the last one.
    if (!pattern || !area) {
      cv.getContext('2d')?.clearRect(0, 0, cv.width, cv.height);
      return;
    }
    const dpr = globalThis.devicePixelRatio || 1;
    const [w, h] = [Math.max(1, cv.clientWidth || 130), Math.max(1, cv.clientHeight || 130)];
    const [bw, bh] = [Math.max(1, area.maxX - area.minX), Math.max(1, area.maxY - area.minY)];
    const img = stitchLayer(pattern, area, Math.min(w / bw, h / bh) * dpr, realistic);
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
    const ctx = cv.getContext('2d');
    if (!ctx || !img) return;
    const k = Math.min(cv.width / img.width, cv.height / img.height);
    ctx.clearRect(0, 0, cv.width, cv.height);
    ctx.drawImage(img, (cv.width - img.width * k) / 2, (cv.height - img.height * k) / 2, img.width * k, img.height * k);
  }, [pattern, area, realistic]);
  return (
    <figure className="k-convert-picture">
      <canvas ref={ref} role="img" aria-label={label} />
      <figcaption>{label}</figcaption>
    </figure>
  );
}

function ConvertBody() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const revision = useApp((s) => s.doc.revision);
  // A string, so the store hands back the same value while the selection stays.
  const selectedKey = useApp((s) => selectedConvertible(s).join(','));
  const selected = useMemo(() => (selectedKey ? selectedKey.split(',') : []), [selectedKey]);
  const pattern = useApp((s) => s.pattern);
  const bounds = useApp((s) => s.bounds);
  const [scope, setScope] = useState<'selected' | 'all'>(selected.length ? 'selected' : 'all');
  const ids = scope === 'selected' && selected.length ? selected : [];
  const key = ids.join(',');
  const [res, setRes] = useState<ConvertStitchesResult | null>(null);
  const [after, setAfter] = useState<PatternData | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Worked out after a short pause (latest wins), so edits with the panel open never queue
  // whole conversions ahead of the canvas.
  useEffect(() => {
    let off = false;
    setRes(null);
    setAfter(null);
    const run = async () => {
      await new Promise((r) => setTimeout(r, 120));
      if (off) return;
      const r = await c.engine.convertStitches!(key ? key.split(',') : []);
      if (off) return;
      setRes(r);
      setError(null);
      const cmd = c.batch(r.commands, cmdLabel('convert.cmd'));
      if (cmd) {
        const p = await c.engine.previewPattern(cmd);
        if (!off) setAfter(p);
      }
    };
    run().catch((e) => !off && setError(errorMessage(e)));
    return () => {
      off = true;
    };
  }, [c, key, revision]);
  // The pictures show what is converted: the chosen objects, or every imported one.
  const area = useMemo(() => {
    const d = c.store.getState().design;
    const which = key ? key.split(',') : (d?.objects.filter(convertible).map((o) => o.id) ?? []);
    const r = unionRects(which.map((id) => bounds[id]).filter(Boolean));
    return r ? rectToBounds(r) : null;
  }, [c, key, bounds]);
  const apply = async () => {
    const r = res ?? (await c.engine.convertStitches?.(ids).catch(() => null));
    if (!r?.commands.length) return;
    if (await c.exec(() => c.batch(r.commands, cmdLabel('convert.cmd')))) {
      closeFunctionPanel(c, CONVERT_FN);
      // The new objects, not the hidden original.
      const made = r.commands.flatMap((cmd) => (cmd.type === 'add_object' ? [cmd.object.id] : []));
      if (made.length) c.select(made, { exact: true });
      c.toast('success', t('convert.done'));
    }
  };
  const n = (v: number) => formatInt(v, i18n.language);
  return (
    <div className="k-fn-section k-convert">
      <p className="k-field-hint">{t('convert.intro')}</p>
      {selected.length > 0 && (
        <FieldRow label={t('convert.scope')} stacked>
          <Segmented<'selected' | 'all'>
            ariaLabel={t('convert.scope')}
            value={scope}
            options={[
              { value: 'selected', label: t('convert.scopeSelected') },
              { value: 'all', label: t('convert.scopeAll') },
            ]}
            onChange={setScope}
          />
        </FieldRow>
      )}
      <div className="k-convert-pictures">
        <Picture pattern={pattern} area={area} label={t('convert.before')} />
        <Picture pattern={after} area={area} label={t('convert.after')} />
      </div>
      {res && res.commands.length > 0 && (
        <>
          <table className="k-simplify-totals" aria-label={t('convert.found')}>
            <tbody>
              {ROWS.map(([k, label]) => (
                <tr key={k}>
                  <th scope="row">{t(label)}</th>
                  <td>{n(res.report[k])}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {res.report.dropped > 0 && <p className="k-field-hint">{t('convert.dropped', { n: n(res.report.dropped) })}</p>}
          <p className="k-field-hint">{t('convert.keep')}</p>
        </>
      )}
      {error ? (
        <p className="k-field-error" role="alert">
          {t('convert.failed', { message: error })}
        </p>
      ) : (
        <p className="k-field-hint" role="status">
          {!res ? t('convert.working') : !res.commands.length ? t('convert.nothing') : null}
        </p>
      )}
      <div className="k-inline-actions">
        <button type="button" className="k-btn ghost small" onClick={() => closeFunctionPanel(c, CONVERT_FN)}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" disabled={!res?.commands.length} onClick={() => void apply()}>
          {t('convert.apply')}
        </button>
      </div>
    </div>
  );
}
