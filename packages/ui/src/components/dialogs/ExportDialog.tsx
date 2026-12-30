// Export machine files: format checklist (machine's preferred first, ticked by default; one
// export writes every ticked format, a row warns when its format cannot hold the design), file
// name, warnings summary, and what failed (with the reason) after an export of several files.
// ui-production (K3): the colourway to write (CO-08, default = the one viewed), the export set —
// worksheet PDF and preview PNG in the same step, remembered per machine (OU-08) —, recent
// exports (OU-14) and "Why?" on every check (HL-02).

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Download, ExternalLink, FileClock, Share2 } from 'lucide-react';
import { FORMATS, type Format } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { Select } from '../common/controls';
import { safeFileStem, formatInt } from '../../lib/format';
import { currentMachine, suggestedStem } from '../../store/store';
import { SeverityIcon } from '../shell/StatusBar';
import { durationText } from '../../app/time';
import { machineLabel, warningText } from '../../app/labels';
import { fixesFor } from '../../shell/fixes';
import { EMPTY_COLORWAYS, activeColorwayIndex } from '../../production/colorways';
import { exportSetFor, formatLimitWarning, runExport, saveExportSet, type ExportResult } from '../../production/exports';
import { reportAvailable } from '../../production/reports';
import { WhyButton } from '../../production/WhyButton';
import { ToggleRow } from '../../production/controls';
// ui-hooping (K5): one machine file per hooping (D-58)
import { useHoopingExportChoice } from '../../hooping/HoopingExportChoice';

export function ExportDialog({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const formats = useMemo(() => c.machineFormats(), [c]);
  const machine = useApp(currentMachine);
  const preferred = machine?.formats[0];
  const machineId = machine?.id ?? '';
  // OU-08: the set remembered for this machine (formats, worksheet, picture).
  const remembered = useMemo(() => exportSetFor(c.store.getState(), machineId, formats[0]), [c, machineId, formats]);
  const [picked, setPicked] = useState<Format[]>(() => {
    const set = formats.filter((f) => remembered.formats.includes(f));
    return set.length ? set : [formats[0]];
  });
  const toggle = (f: Format, on: boolean) => setPicked((cur) => formats.filter((x) => (x === f ? on : cur.includes(x))));
  const all = picked.length === formats.length;
  const [result, setResult] = useState<ExportResult | null>(null);
  const [worksheet, setWorksheet] = useState(remembered.worksheet);
  const [png, setPng] = useState(remembered.png);
  // An untitled lettering-only design is named after its text (UX F8).
  const docName = useApp((s) => suggestedStem(s, t('app.untitled')));
  const [stem, setStem] = useState(safeFileStem(docName, 'design'));
  const colorways = useApp((s) => s.design?.colorways ?? EMPTY_COLORWAYS);
  const [colorway, setColorway] = useState<number | null>(() => activeColorwayIndex(c.store.getState()));
  const warnings = useApp((s) => s.warnings);
  const stats = useApp((s) => s.stats);
  const busy = useApp((s) => s.busy);
  const historyCount = useApp((s) => s.production.history.length);
  const max = c.engine.features.maxStitches;
  const over = max != null && (stats?.stitch_count ?? 0) > max;
  const errors = warnings.filter((w) => w.severity === 'error');
  const warns = warnings.filter((w) => w.severity === 'warning');
  const canReport = reportAvailable(c);
  const hooping = useHoopingExportChoice(onClose, picked, stem); // ui-hooping (K5)

  const doExport = async (share = false) => {
    saveExportSet(c, machineId, { formats: picked, worksheet, png });
    setResult(null);
    // ui-hooping (K5): one file per hooping (and format)
    const res = hooping.perHooping ? await hooping.run({ formats: picked, stem, colorway }) : await runExport(c, { formats: picked, stem, colorway, worksheet: worksheet && canReport, png, share });
    // Something failed: stay open and say what and why.
    if (res?.failed.length) setResult(res);
    else if (res) onClose();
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
          {historyCount > 0 && (
            <button type="button" className="k-btn ghost k-prod-footer-left" onClick={() => c.openDialog({ kind: 'production', view: { id: 'history' } })}>
              <FileClock size={15} aria-hidden /> {t('prod.history.button')}
            </button>
          )}
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          {c.root.host.shareFiles && (
            <button type="button" className="k-btn" disabled={over || !!busy || !stem.trim() || !picked.length || hooping.perHooping} onClick={() => void doExport(true)}>
              <Share2 size={15} aria-hidden /> {t('library.actions.share')}
            </button>
          )}
          <button type="button" className="k-btn primary" data-lesson="export-go" disabled={over || !!busy || !stem.trim() || !picked.length || (hooping.perHooping && !!hooping.blocker)} onClick={() => void doExport()}>
            <Download size={15} aria-hidden /> {picked.length > 1 ? t('export.exportMany', { n: picked.length }) : t('export.exportAs', { ext: (picked[0] ?? formats[0]).toUpperCase() })}
          </button>
        </>
      }
    >
      {result && (
        <div className={`k-banner ${result.written.length ? 'warning' : 'error'}`} role="alert">
          <SeverityIcon severity={result.written.length ? 'warning' : 'error'} />
          <div>
            {result.written.length > 0 && <p>{t('export.resultSaved', { names: result.written.map((w) => w.name).join(', ') })}</p>}
            <strong>{t('export.resultFailed')}</strong>
            <ul className="k-compact-list">
              {result.failed.map((f, i) => (
                <li key={i}>
                  {f.name}: {f.reason}
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}
      <div className="k-format-list" role="group" aria-label={t('export.format')}>
        <label className="k-check k-format-all">
          <input
            type="checkbox"
            checked={all}
            ref={(el) => {
              if (el) el.indeterminate = picked.length > 0 && !all;
            }}
            onChange={(e) => setPicked(e.target.checked ? formats : [])}
          />
          {t('export.allFormats')}
        </label>
        {formats.map((f) => {
          const info = FORMATS.find((x) => x.id === f);
          const on = picked.includes(f);
          const limit = formatLimitWarning(c, f, stats);
          return (
            <label key={f} className={`k-format${on ? ' selected' : ''}`}>
              <input type="checkbox" checked={on} onChange={(e) => toggle(f, e.target.checked)} />
              <span className="k-format-ext">.{f}</span>
              <span className="k-format-name">
                {info?.name ?? f}
                {limit && (
                  <span className="k-format-warn">
                    <SeverityIcon severity="warning" size={12} /> {limit}
                  </span>
                )}
              </span>
              {f === preferred && <span className="k-tag">{t('export.recommended')}</span>}
            </label>
          );
        })}
        {picked.length > 1 && c.engine.platform !== 'mobile' && <p className="k-field-hint">{t(c.root.host.pickFolder && c.root.host.writeNewFile ? 'export.folderHint' : 'export.downloadHint')}</p>}
      </div>
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-export-name">
          {t('export.fileName')}
        </label>
        <div className="k-input-suffix">
          <input id="k-export-name" className="k-input" value={stem} onChange={(e) => setStem(e.target.value)} />
          <span>{picked.map((f) => `.${f}`).join(' ')}</span>
        </div>
      </div>
      {colorways.length > 0 && (
        <div className="k-field">
          <label className="k-field-label" htmlFor="k-export-colorway">
            {t('prod.cw.exportLabel')}
          </label>
          <Select
            id="k-export-colorway"
            ariaLabel={t('prod.cw.exportLabel')}
            value={colorway === null ? '' : String(colorway)}
            options={[{ value: '', label: t('prod.cw.main') }, ...colorways.map((cw, i) => ({ value: String(i), label: cw.name }))]}
            onChange={(v) => setColorway(v === '' ? null : Number(v))}
          />
        </div>
      )}
      {/* ui-hooping (K5): hoopings — one file each or the whole design */}
      {hooping.node}
      {!hooping.perHooping && (
      <div className="k-prod-export-set" role="group" aria-label={t('prod.exportSet.title')}>
        <span className="k-field-label">{t('prod.exportSet.title')}</span>
        <ToggleRow label={t('prod.exportSet.worksheet')} checked={worksheet && canReport} disabled={!canReport} hint={canReport ? undefined : t('prod.report.unavailableShort')} onChange={setWorksheet} />
        <ToggleRow label={t('prod.exportSet.png')} checked={png} onChange={setPng} />
        {c.engine.platform !== 'mobile' && <p className="k-field-hint">{t(c.root.host.writeFile ? 'prod.exportSet.hintDesktop' : 'prod.exportSet.hintWeb', { machine: machine ? machineLabel(t, machine) : '' })}</p>}
      </div>
      )}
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
                    {warningText(t, i18n.language, w)} <WhyButton warning={w} />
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
