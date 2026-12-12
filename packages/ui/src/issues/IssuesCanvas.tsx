// wave Z (D-66): the issues on the canvas (mounted in the canvas wrapper, pointer-transparent except
// the bar):
//   - the issue pointed at in the list (or the current one) lights up its faulty stitches;
//   - going through the issues fades everything but the current place and shows a slim bar at the
//     foot of the canvas: "3 of 7 · <what's wrong>", previous / next, × (Esc) to leave;
//   - the "Connect gaps" slider's preview marks the gaps that would be sewn instead of trimmed.

import { useEffect, useId } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronLeft, ChevronRight, X } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { warningText } from '../app/labels';
import { worldToScreen } from '../lib/view';
import { currentStep, faultySegments, issueKey, issuePlace, startSteps, stepBy, stopSteps, useIssuesState } from './issues';

export function IssuesCanvas() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const hoverKey = useIssuesState((s) => s.hover);
  const step = useIssuesState((s) => s.step);
  const gaps = useIssuesState((s) => s.gaps);
  const warnings = useApp((s) => s.warnings);
  useApp((s) => s.design); // hidden issues change the list
  const pattern = useApp((s) => s.pattern);
  const bounds = useApp((s) => s.bounds);
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const sim = useApp((s) => s.simulator.open);
  const maskId = useId();
  const cur = step ? currentStep(c) : null;
  const curKey = cur ? issueKey(cur.w) : null;

  // the current issue went away (fixed, hidden): show the one in its place, or leave
  useEffect(() => {
    if (!step) return;
    if (!cur) stopSteps(c);
    else if (curKey !== step.key) startSteps(c, cur.w);
  }, [c, step, cur, curKey]);

  // Esc leaves (before the app's own Esc: tool / selection)
  const stepping = !!step;
  useEffect(() => {
    if (!stepping) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || c.store.getState().dialog) return;
      const el = e.target as HTMLElement | null;
      if (el && (['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName) || el.isContentEditable)) return;
      e.preventDefault();
      e.stopPropagation();
      stopSteps(c);
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [c, stepping]);

  if (sim) return null;
  const lit = (hoverKey && warnings.find((w) => issueKey(w) === hoverKey)) || cur?.w || null;
  const segs = lit ? faultySegments(pattern, lit) : [];
  const hole = cur ? ((cur.w.object && bounds[cur.w.object]) || issuePlace({ pattern, bounds }, cur.w, 4)) : null;
  if (!segs.length && !hole && !gaps?.length && !cur) return null;

  const { zoom } = view;
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  const a = hole ? worldToScreen(view, viewport, hole.min) : null;
  const b = hole ? worldToScreen(view, viewport, hole.max) : null;
  const pad = 12;
  const r = 3.5 / zoom;
  return (
    <>
      <svg className="k-issues-layer" width={viewport.width} height={viewport.height} aria-hidden="true">
        {a && b && (
          <>
            <defs>
              <mask id={maskId}>
                <rect width="100%" height="100%" fill="white" />
                <rect x={a.x - pad} y={a.y - pad} width={b.x - a.x + pad * 2} height={b.y - a.y + pad * 2} rx={8} fill="black" />
              </mask>
            </defs>
            <rect className="k-issues-fade" width="100%" height="100%" mask={`url(#${maskId})`} />
          </>
        )}
        <g transform={`matrix(${zoom} 0 0 ${zoom} ${tx} ${ty})`}>
          {segs.length > 0 && <path className="k-issues-stitches" d={segs.map(([p, q]) => `M${p.x} ${p.y}L${q.x} ${q.y}`).join('')} vectorEffect="non-scaling-stroke" />}
          {segs.length > 0 && segs.length <= 4 && segs.map(([, q], i) => <circle key={i} className="k-issues-point" cx={q.x} cy={q.y} r={r} />)}
          {gaps?.map((g, i) => (
            <g key={i} className="k-issues-gap">
              <line x1={g.from.x} y1={g.from.y} x2={g.to.x} y2={g.to.y} vectorEffect="non-scaling-stroke" />
              <circle cx={g.from.x} cy={g.from.y} r={r} />
              <circle cx={g.to.x} cy={g.to.y} r={r} />
            </g>
          ))}
        </g>
      </svg>
      {cur && (
        <div className="k-issues-bar" role="toolbar" aria-label={t('issues.step.bar')}>
          <button type="button" className="k-icon-btn small" aria-label={t('issues.step.prev')} title={t('issues.step.prev')} disabled={cur.total < 2} onClick={() => stepBy(c, -1)}>
            <ChevronLeft size={15} />
          </button>
          <span className="k-issues-bar-text" role="status">
            <b>{t('issues.step.of', { n: cur.index + 1, total: cur.total })}</b> · {warningText(t, i18n.language, cur.w)}
          </span>
          <button type="button" className="k-icon-btn small" aria-label={t('issues.step.next')} title={t('issues.step.next')} disabled={cur.total < 2} onClick={() => stepBy(c, 1)}>
            <ChevronRight size={15} />
          </button>
          <button type="button" className="k-icon-btn small" aria-label={t('issues.step.leave')} title={t('issues.step.leave')} onClick={() => stopSteps(c)}>
            <X size={15} />
          </button>
        </div>
      )}
    </>
  );
}
