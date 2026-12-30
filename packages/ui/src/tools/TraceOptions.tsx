// Tracing options in the tool options chip of the point tools (closed / open shape, line, satin line): smoothness (curve
// tension), "Snap to image edges" (only while a tracing image is shown) and, behind the sliders
// button, "Stitch preview while drawing" plus a short how-to. Saved per user (tools/tracePrefs.ts).

import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { SlidersHorizontal } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { Segmented, Switch } from '../components/common/controls';
import { loadTracePrefs, setTracePrefs, TRACE_STITCH_PREVIEWS, type TraceStitchPreview } from './tracePrefs';

/** `lineTool`: line / satin line, which don't snap to image edges and where Alt+click is no curve point. */
export function TraceOptions({ lineTool = false }: { lineTool?: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const prefs = useApp((s) => s.tracePrefs);
  const hasImage = useApp((s) => !!s.design?.backdrop?.visible);
  useEffect(() => loadTracePrefs(c), [c]);
  return (
    <>
      <label className="k-inline-field" title={t('digitize.trace.smoothnessHint')}>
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
      {hasImage && !lineTool && (
        <span className="k-inline-field" title={t('digitize.trace.snapEdgesHint')}>
          {t('digitize.trace.snapEdges')}
          <Switch checked={prefs.snapEdges} label={t('digitize.trace.snapEdges')} onChange={(v) => setTracePrefs(c, { snapEdges: v })} />
        </span>
      )}
      <Popover.Root>
        <Popover.Trigger className="k-btn small k-trace-options-btn" aria-label={t('digitize.trace.options')} title={t('digitize.trace.options')}>
          <SlidersHorizontal size={14} aria-hidden />
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content className="k-popover k-trace-popover" side="top" sideOffset={8} collisionPadding={8}>
            <div className="k-preview-label">{t('digitize.trace.stitchPreview')}</div>
            <Segmented<TraceStitchPreview>
              ariaLabel={t('digitize.trace.stitchPreview')}
              value={prefs.stitchPreview}
              options={TRACE_STITCH_PREVIEWS.map((v) => ({ value: v, label: t(`digitize.trace.stitchPreviews.${v}`), description: t(`digitize.trace.stitchPreviewHints.${v}`) }))}
              onChange={(v) => setTracePrefs(c, { stitchPreview: v })}
            />
            <p className="k-field-hint">{t(`digitize.trace.stitchPreviewHints.${prefs.stitchPreview}`)}</p>
            <ul className="k-trace-tips">
              <li>{t('digitize.trace.tipDrag')}</li>
              <li>{t('digitize.trace.tipMove')}</li>
              {!lineTool && <li className="k-key-words">{t('digitize.trace.tipFree')}</li>}
              <li>{t('digitize.trace.tipUndo')}</li>
            </ul>
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </>
  );
}
