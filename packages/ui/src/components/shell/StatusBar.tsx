// Status bar: size, stitches, colors, trims, estimated time, warnings (popover), zoom.

import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Info, Maximize, Minus, OctagonAlert, Plug, Plus, TriangleAlert, CheckCircle2 } from 'lucide-react';
import type { Warning } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { formatInt, formatNum } from '../../lib/format';
import { zoomPercent } from '../../lib/view';
import { durationText } from '../../app/time';
import { warningText } from '../../app/labels';

export function SeverityIcon({ severity, size = 14 }: { severity: Warning['severity']; size?: number }) {
  const { t } = useTranslation();
  const label = t(`warnings.severity.${severity}`);
  if (severity === 'error') return <OctagonAlert size={size} className="sev-error" aria-label={label} role="img" />;
  if (severity === 'warning') return <TriangleAlert size={size} className="sev-warning" aria-label={label} role="img" />;
  return <Info size={size} className="sev-info" aria-label={label} role="img" />;
}

export function StatusBar() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const stats = useApp((s) => s.stats);
  const warnings = useApp((s) => s.warnings);
  const view = useApp((s) => s.view);
  const lang = i18n.language;
  const max = c.engine.features.maxStitches;
  const maxObj = c.engine.features.maxObjects;
  const objects = useApp((s) => s.design?.objects.length ?? 0);
  const overLimit = max != null && (stats?.stitch_count ?? 0) > max;
  const mcpOn = useApp((s) => !!s.mcp?.enabled);
  const hint = useApp((s) => s.toolHint);

  const errors = warnings.filter((w) => w.severity === 'error').length;
  const warns = warnings.filter((w) => w.severity === 'warning').length;
  const worst: Warning['severity'] | null = errors ? 'error' : warns ? 'warning' : warnings.length ? 'info' : null;

  return (
    <footer className="k-statusbar" aria-label={t('status.title')}>
      {hint && (
        <span className="k-status-hint k-tool-hint" title={t(hint)}>
          {t(hint)}
        </span>
      )}
      <div className="k-status-items">
        {stats && stats.object_count > 0 ? (
          <>
            <span className="k-status-item s-size" title={t('status.size')}>
              <span className="k-status-label">{t('status.size')}</span>
              {formatNum(stats.width_mm, lang)} × {formatNum(stats.height_mm, lang)} {t('units.mm')}
            </span>
            <span className={`k-status-item s-stitches${overLimit ? ' over' : ''}`} title={overLimit ? t('limits.stitches', { max }) : t('status.stitches')}>
              <span className="k-status-label">{t('status.stitches')}</span>
              {formatInt(stats.stitch_count, lang)}
              {max != null && <span className="k-muted"> / {formatInt(max, lang)}</span>}
              {overLimit && <TriangleAlert size={13} className="sev-warning" aria-hidden />}
            </span>
            {/* UX F24: different spools, plus the colour changes in sewing order */}
            <span className="k-status-item s-colors" title={t('status.threadsTitle', { threads: stats.distinct_threads, count: stats.color_changes })}>
              <span className="k-status-label">{t('status.threads')}</span>
              {stats.distinct_threads}
              <span className="k-muted"> · {t('counts.colorChanges', { count: stats.color_changes })}</span>
            </span>
            <span className="k-status-item s-trims">
              <span className="k-status-label">{t('status.trims')}</span>
              {stats.trim_count}
            </span>
            <span className="k-status-item s-time">
              <span className="k-status-label">{t('status.time')}</span>
              {durationText(t, stats.estimated_seconds)}
            </span>
            {maxObj != null && (
              <span className={`k-status-item s-objects${objects >= maxObj ? ' over' : ''}`}>
                <span className="k-status-label">{t('status.objects')}</span>
                {objects} / {maxObj}
              </span>
            )}
          </>
        ) : (
          <span className="k-status-item k-muted">{t('status.empty')}</span>
        )}
      </div>
      <Popover.Root>
          <Popover.Trigger className={`k-status-warnings ${worst ?? 'ok'}`} aria-label={t('warnings.button', { count: warnings.length })}>
            {worst ? <SeverityIcon severity={worst} size={14} /> : <CheckCircle2 size={14} className="sev-ok" aria-hidden />}
            {warnings.length ? t('warnings.count', { count: warnings.length }) : t('warnings.none')}
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Content className="k-popover k-warnings-popover" side="top" align="start" sideOffset={6} collisionPadding={8}>
              <h4 className="k-popover-title">{t('warnings.title')}</h4>
              {warnings.length === 0 && <p className="k-muted">{t('warnings.allGood')}</p>}
              <ul className="k-warning-list">
                {warnings.map((w, i) => (
                  <li key={i}>
                    <Popover.Close asChild>
                      <button
                        type="button"
                        className="k-warning-item"
                        disabled={!w.object && !w.position}
                        onClick={() => {
                          if (w.object) {
                            c.select([w.object]);
                            const b = c.store.getState().bounds[w.object];
                            if (b) c.centerOn(b);
                          } else if (w.position) c.centerOn({ min: w.position, max: w.position });
                        }}
                      >
                        <SeverityIcon severity={w.severity} />
                        <span>{warningText(t, i18n.language, w)}</span>
                      </button>
                    </Popover.Close>
                  </li>
                ))}
              </ul>
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
      {mcpOn && (
        <button
          type="button"
          className="k-status-mcp"
          title={t('mcp.statusTip')}
          onClick={() => c.openDialog({ kind: 'settings', section: 'mcp' })}
        >
          <Plug size={13} aria-hidden />
          <span>{t('mcp.statusOn')}</span>
        </button>
      )}
      <div className="k-status-zoom">
        <button type="button" className="k-icon-btn small" aria-label={t('view.zoomOut')} title={t('view.zoomOut')} onClick={() => c.zoomBy(0.8)}>
          <Minus size={14} />
        </button>
        <button type="button" className="k-zoom-value" title={t('view.zoom100')} onClick={() => c.zoom100()}>
          {Math.round(zoomPercent(view))}%
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('view.zoomIn')} title={t('view.zoomIn')} onClick={() => c.zoomBy(1.25)}>
          <Plus size={14} />
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('view.fit')} title={t('view.fit')} onClick={() => c.zoomToFit()}>
          <Maximize size={14} />
        </button>
      </div>
    </footer>
  );
}
