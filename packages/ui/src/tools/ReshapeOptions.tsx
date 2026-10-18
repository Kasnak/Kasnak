// Reshape options in the tool options chip: how many points are selected, smoothness of curve
// points (changing it re-shapes the selected curve points), "Snap to image edges" while a tracing
// image is shown, and Done.

import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { Check } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { Switch } from '../components/common/controls';
import { loadTracePrefs, setTracePrefs } from './tracePrefs';

export function ReshapeOptions() {
  const { t } = useTranslation();
  const c = useController();
  const prefs = useApp((s) => s.tracePrefs);
  const hasImage = useApp((s) => !!s.design?.backdrop?.visible);
  const count = useApp((s) => {
    const p = s.toolPreview;
    if (p?.kind !== 'reshape') return 0;
    return p.nodes.filter((n) => n.selected).length + p.stitchSel.length + p.rungs.reduce((k, r) => k + (r.selA ? 1 : 0) + (r.selB ? 1 : 0), 0);
  });
  useEffect(() => loadTracePrefs(c), [c]);
  return (
    <>
      <span className="k-inline-field k-reshape-count" aria-live="polite">
        {t('nodes.selected', { count })}
      </span>
      <label className="k-inline-field" title={t('nodes.smoothnessHint')}>
        {t('digitize.trace.smoothness')}
        <input
          type="range"
          className="k-slider k-inline-slider"
          aria-label={t('digitize.trace.smoothness')}
          min={0}
          max={100}
          step={5}
          value={prefs.smoothness}
          onChange={(e) => setTracePrefs(c, { smoothness: Number(e.target.value) })}
        />
      </label>
      {hasImage && (
        <span className="k-inline-field" title={t('digitize.trace.snapEdgesHint')}>
          {t('digitize.trace.snapEdges')}
          <Switch checked={prefs.snapEdges} label={t('digitize.trace.snapEdges')} onChange={(v) => setTracePrefs(c, { snapEdges: v })} />
        </span>
      )}
      <button type="button" className="k-btn small" onClick={() => c.setTool('select')}>
        <Check size={14} aria-hidden /> {t('nodes.done')}
      </button>
    </>
  );
}
