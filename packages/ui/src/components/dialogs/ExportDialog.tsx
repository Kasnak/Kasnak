// Export a machine file: format list (machine's preferred first), file name, warnings summary.

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Download, ExternalLink } from 'lucide-react';
import { FORMATS, type Format } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { safeFileStem, formatInt } from '../../lib/format';
import { currentMachine, suggestedStem } from '../../store/store';
import { SeverityIcon } from '../shell/StatusBar';
import { durationText } from '../../app/time';
import { warningText } from '../../app/labels';
import { fixesFor } from '../../shell/fixes';

export function ExportDialog({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const formats = useMemo(() => c.machineFormats(), [c]);
  const machine = useApp(currentMachine);
  const preferred = machine?.formats[0];
  const [format, setFormat] = useState<Format>(formats[0]);
  // An untitled lettering-only design is named after its text (UX F8).
  const docName = useApp((s) => suggestedStem(s, t('app.untitled')));
  const [stem, setStem] = useState(safeFileStem(docName, 'design'));
  const warnings = useApp((s) => s.warnings);
  const stats = useApp((s) => s.stats);
  const busy = useApp((s) => s.busy);
  const max = c.engine.features.maxStitches;
  const over = max != null && (stats?.stitch_count ?? 0) > max;
  const errors = warnings.filter((w) => w.severity === 'error');
  const warns = warnings.filter((w) => w.severity === 'warning');

  const doExport = async () => {
    const ok = await c.exportMachine(format, `${safeFileStem(stem, 'design')}.${format}`);
    if (ok) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('export.title')}
      description={t('export.description')}
      locked={!!busy}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={over || !!busy || !stem.trim()} onClick={() => void doExport()}>
            <Download size={15} aria-hidden /> {t('export.exportAs', { ext: format.toUpperCase() })}
          </button>
        </>
      }
    >
      <div className="k-format-list" role="radiogroup" aria-label={t('export.format')}>
        {formats.map((f) => {
          const info = FORMATS.find((x) => x.id === f);
          return (
            <button
              key={f}
              type="button"
              role="radio"
              aria-checked={format === f}
              className={`k-format${format === f ? ' selected' : ''}`}
              onClick={() => setFormat(f)}
            >
              <span className="k-format-ext">.{f}</span>
              <span className="k-format-name">{info?.name ?? f}</span>
              {f === preferred && <span className="k-tag">{t('export.recommended')}</span>}
            </button>
          );
        })}
      </div>
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-export-name">
          {t('export.fileName')}
        </label>
        <div className="k-input-suffix">
          <input id="k-export-name" className="k-input" value={stem} onChange={(e) => setStem(e.target.value)} />
          <span>.{format}</span>
        </div>
      </div>
      {stats && (
        <p className="k-muted">
          {t('export.summary', {
            stitches: t('counts.stitches', { count: stats.stitch_count, n: formatInt(stats.stitch_count, i18n.language) }),
            colors: `${t('counts.threads', { count: stats.distinct_threads })} · ${t('counts.colorChanges', { count: stats.color_changes })}`,
            time: durationText(t, stats.estimated_seconds),
          })}
        </p>
      )}
      {over && (
        <div className="k-banner error">
          <SeverityIcon severity="error" />
          <div>
            {t('limits.stitches', { max })}{' '}
            <button type="button" className="k-link-btn" onClick={() => void c.engine.host.openUrl('https://kasnak.org')}>
              {t('web.getDesktop')} <ExternalLink size={12} aria-hidden />
            </button>
          </div>
        </div>
      )}
      {(errors.length > 0 || warns.length > 0) && (
        <div className={`k-banner ${errors.length ? 'error' : 'warning'}`}>
          <SeverityIcon severity={errors.length ? 'error' : 'warning'} />
          <div>
            <strong>{t('export.checks', { errors: errors.length, warnings: warns.length })}</strong>
            <ul className="k-compact-list">
              {[...errors, ...warns].slice(0, 5).map((w, i) => {
                // ui-shell (CV-22): one-click fixes right where the problem is reported
                const fixes = fixesFor(c, w, warnings).filter((f) => f.id !== 'select' && f.id !== 'show');
                return (
                  <li key={i}>
                    {warningText(t, i18n.language, w)}
                    {fixes.length > 0 && (
                      <span className="k-warning-fixes inline">
                        {fixes.map((f) => (
                          <button key={f.id} type="button" className="k-btn small k-fix-btn" title={f.hint ? t(f.hint) : undefined} onClick={() => void f.run()}>
                            {t(f.label)}
                          </button>
                        ))}
                      </span>
                    )}
                  </li>
                );
              })}
            </ul>
            <span className="k-muted">{t('export.checksHint')}</span>
          </div>
        </div>
      )}
      {errors.length === 0 && warns.length === 0 && !over && <div className="k-banner ok">{t('export.allGood')}</div>}
    </Modal>
  );
}
