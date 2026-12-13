// Dialogs of the ui-library (K3) features, rendered when `store.dialog.kind === 'library'`
// (mounted next to DialogHost in KasnakApp): batch conversion (LB-03), machine-file import options
// with a live preview (IO-07), PDF / AI import (IO-02), Save to USB stick (MC-05), Save as
// template (LB-11) and restoring a library backup (LB-09).

import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CircleCheck, FileOutput, FolderOpen, Import, RefreshCw, TriangleAlert, Usb, BookmarkPlus, ArchiveRestore } from 'lucide-react';
import { FORMATS, type ConvertResult, type EngineApi, type Format, type ImportReport } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { currentHoop } from '../store/store';
import { machineLabel } from '../app/labels';
import { machineOptions } from '../machines/machineList';
import { Modal } from '../components/common/Modal';
import { Disclosure, NumberField, Select, SwitchRow } from '../components/common/controls';
import { useObjectUrl } from '../components/common/useObjectUrl';
import { errorMessage, formatInt, formatNum, safeFileStem } from '../lib/format';
import type { LibraryDialog } from './types';
import { folderOf, isUnder, joinPath, safeFolder, samePath, shortFolder } from './model';
import { libraryApi, useLibrary } from './state';
import { rescan, reveal } from './ops';
import {
  changesFile,
  describeOptions,
  engineOptions,
  ImportPreviewer,
  KEEP_AS_IS,
  MIN_STITCH_MAX,
  importSourceOf,
  reopenImport,
  reportHasNews,
  reportSummary,
  saveImportPrefs,
  type FullImportOptions,
  type ImportPreview,
} from './importOptions';
import { listDrives, loadUsbTargets, rememberUsbTarget, usbFileName, usbMachineId, writeToUsb, type UsbTarget } from './usb';
import { designPreview, saveAsTemplate, suggestedTemplateName, templateNamed } from './templates';
import { applyRestore, type BackupFile, type RestorePlanItem } from './backup';

export function LibraryDialogHost() {
  const c = useController();
  const dialog = useApp((s) => s.dialog);
  if (!dialog || dialog.kind !== 'library') return null;
  const d: LibraryDialog = dialog.dialog;
  const close = () => c.closeDialog();
  switch (d.type) {
    case 'convert':
      return <ConvertDialog paths={d.paths} onClose={close} />;
    case 'importOptions':
      return <ImportOptionsDialog key={d.mode} mode={d.mode} file={d.file} resolve={d.resolve} engine={d.engine} onClose={close} />;
    case 'vector':
      return <VectorImportDialog name={d.name} bytes={d.bytes} replace={d.replace} onClose={close} />;
    case 'usb':
      return <UsbDialog onClose={close} />;
    case 'template':
      return <TemplateDialog onClose={close} />;
    case 'importReport':
      return <ImportReportDialog name={d.name} report={d.report} chart={d.chart} onClose={close} />;
    case 'restore':
      return <RestoreDialog name={d.name} backup={d.backup} plan={d.plan} onClose={close} />;
  }
}

const formatLabel = (f: Format) => `${FORMATS.find((x) => x.id === f)?.name ?? f.toUpperCase()} (.${f})`;

// ----- LB-03 batch conversion -------------------------------------------------------------------------

function ConvertDialog({ paths, onClose }: { paths: string[]; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const lib = libraryApi(c);
  const machines = useApp((s) => s.machines);
  const designMachine = useApp((s) => s.design?.settings.machine ?? '');
  const charts = useApp((s) => s.charts);
  const importPrefs = useLibrary((s) => s.importPrefs);
  const folders = useLibrary((s) => s.folders);
  const [machine, setMachine] = useState(machines.some((m) => m.id === designMachine) ? designMachine : '');
  const [format, setFormat] = useState<Format>(() => c.machineFormats()[0] ?? 'dst');
  const [dest, setDest] = useState('next');
  const [custom, setCustom] = useState('');
  const [driveFolder, setDriveFolder] = useState('');
  const [useImport, setUseImport] = useState(changesFile(importPrefs.options));
  const [drives, setDrives] = useState<{ path: string; label: string }[]>([]);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [results, setResults] = useState<ConvertResult[] | null>(null);
  const running = progress !== null && results === null;

  useEffect(() => {
    let live = true;
    void listDrives(c).then((d) => live && setDrives(d));
    return () => {
      live = false;
    };
  }, [c]);

  const formatOrder = useMemo(() => {
    const m = machines.find((x) => x.id === machine);
    const pref = (m?.formats ?? []).filter((f): f is Format => FORMATS.some((x) => x.id === f));
    return [...pref, ...FORMATS.map((f) => f.id).filter((f) => !pref.includes(f))];
  }, [machines, machine]);

  const outDir = dest === 'next' ? undefined : dest === 'custom' ? custom.trim() || undefined : dest.startsWith('drive:') ? joinPath(dest.slice(6), safeFolder(driveFolder)) : dest.slice(7);
  const invalid = dest === 'custom' && !custom.trim();
  const optionChips = describeOptions(t, importPrefs.options, charts, i18n.language);

  const run = async () => {
    if (!lib || invalid) return;
    setProgress({ done: 0, total: paths.length });
    try {
      const res = await lib.convert(
        paths,
        format,
        { outDir, machine: machine || undefined, import: useImport ? engineOptions(importPrefs.options, charts) : undefined },
        (done, total) => setProgress({ done, total }),
      );
      setResults(res);
      // New files land next to the originals or in the chosen folder: refresh what the library shows.
      const touched = folders.filter((f) => (outDir ? isUnder(outDir, f) : paths.some((p) => isUnder(p, f))));
      for (const f of touched) void rescan(c, f);
    } catch (e) {
      setResults(paths.map((p) => ({ path: p, output: null, error: errorMessage(e) })));
    }
  };

  const ok = results?.filter((r) => r.output) ?? [];
  const failed = results?.filter((r) => !r.output) ?? [];
  const destOptions = [
    { value: 'next', label: t('library.convertDlg.next') },
    ...folders.map((f) => ({ value: `folder:${f}`, label: shortFolder(f), group: t('library.convertDlg.watched') })),
    ...drives.map((d) => ({ value: `drive:${d.path}`, label: d.label ? `${d.label} (${d.path})` : d.path, group: t('library.convertDlg.drives') })),
    { value: 'custom', label: t('library.convertDlg.custom') },
  ];

  return (
    <Modal
      open
      onClose={onClose}
      locked={running}
      size="md"
      className="k-lib-dialog"
      title={t('library.convertDlg.title', { count: paths.length })}
      description={t('library.convertDlg.description')}
      footer={
        results ? (
          <>
            {ok.length > 0 && (
              <button type="button" className="k-btn" onClick={() => void reveal(c, outDir ?? ok[0].output!)}>
                <FolderOpen size={15} aria-hidden /> {t('library.showInFolder')}
              </button>
            )}
            <button type="button" className="k-btn primary" onClick={onClose}>
              {t('common.close')}
            </button>
          </>
        ) : (
          <>
            <button type="button" className="k-btn ghost" disabled={running} onClick={onClose}>
              {t('common.cancel')}
            </button>
            <button type="button" className="k-btn primary" disabled={running || invalid || !paths.length} onClick={() => void run()}>
              <FileOutput size={15} aria-hidden /> {t('library.convertDlg.run', { count: paths.length, format: format.toUpperCase() })}
            </button>
          </>
        )
      }
    >
      {!results && (
        <fieldset className="k-lib-fieldset" disabled={running}>
          <div className="k-lib-form-row">
            <label className="k-field-label" htmlFor="k-lib-cv-machine">
              {t('library.convertDlg.machine')}
            </label>
            <Select
              id="k-lib-cv-machine"
              ariaLabel={t('library.convertDlg.machine')}
              value={machine}
              options={[{ value: '', label: t('library.convertDlg.noMachine') }, ...machineOptions(t, machines)]}
              onChange={(v) => {
                setMachine(v);
                const m = machines.find((x) => x.id === v);
                const pref = m?.formats.find((f): f is Format => FORMATS.some((x) => x.id === f));
                if (pref) setFormat(pref);
              }}
            />
          </div>
          <p className="k-field-hint">{t('library.convertDlg.machineHint')}</p>
          <div className="k-lib-form-row">
            <label className="k-field-label" htmlFor="k-lib-cv-format">
              {t('library.convertDlg.format')}
            </label>
            <Select<Format> id="k-lib-cv-format" ariaLabel={t('library.convertDlg.format')} value={format} options={formatOrder.map((f) => ({ value: f, label: formatLabel(f) }))} onChange={setFormat} />
          </div>
          <div className="k-lib-form-row">
            <label className="k-field-label" htmlFor="k-lib-cv-dest">
              {t('library.convertDlg.dest')}
            </label>
            <Select id="k-lib-cv-dest" ariaLabel={t('library.convertDlg.dest')} value={dest} options={destOptions} onChange={setDest} />
          </div>
          {dest === 'custom' && (
            <input className="k-input k-lib-path" aria-label={t('library.convertDlg.customPath')} placeholder={t('library.convertDlg.customPath')} value={custom} onChange={(e) => setCustom(e.target.value)} />
          )}
          {dest.startsWith('drive:') && (
            <input className="k-input k-lib-path" aria-label={t('library.usb.folder')} placeholder={t('library.usb.folderPlaceholder')} value={driveFolder} onChange={(e) => setDriveFolder(e.target.value)} />
          )}
          <SwitchRow
            label={t('library.convertDlg.useImport')}
            checked={useImport}
            onChange={setUseImport}
            hint={changesFile(importPrefs.options) ? optionChips.join(' · ') : t('library.convertDlg.useImportNone')}
          />
        </fieldset>
      )}
      {running && progress && (
        <div className="k-lib-progress big" role="status">
          <div className="k-lib-progress-bar">
            <span style={{ width: `${progress.total ? Math.round((progress.done / progress.total) * 100) : 0}%` }} />
          </div>
          <span>{t('library.convertDlg.progress', { done: formatInt(progress.done, i18n.language), total: formatInt(progress.total, i18n.language) })}</span>
        </div>
      )}
      {results && (
        <>
          <p className={`k-lib-summary${failed.length ? ' warn' : ''}`} role="status">
            {failed.length ? <TriangleAlert size={16} aria-hidden /> : <CircleCheck size={16} aria-hidden />}
            {t('library.convertDlg.summary', { ok: formatInt(ok.length, i18n.language), failed: formatInt(failed.length, i18n.language) })}
          </p>
          <ul className="k-lib-results" aria-label={t('library.convertDlg.results')}>
            {[...failed, ...ok].slice(0, 500).map((r) => (
              <li key={r.path} className={r.output ? 'ok' : 'error'}>
                <span className="k-lib-result-name" title={r.path}>
                  {r.output ? <CircleCheck size={14} aria-hidden /> : <TriangleAlert size={14} aria-hidden />}
                  {shortFolder(r.output ?? r.path)}
                </span>
                {r.output ? (
                  <button type="button" className="k-btn ghost small" aria-label={t('library.showInFolderX', { name: shortFolder(r.output) })} onClick={() => void reveal(c, r.output!)}>
                    <FolderOpen size={13} aria-hidden />
                  </button>
                ) : (
                  <span className="k-lib-result-error">{r.error}</span>
                )}
              </li>
            ))}
          </ul>
          {results.length > 500 && <p className="k-muted">{t('library.convertDlg.more', { count: results.length - 500 })}</p>}
          {ok.length > 0 && outDir && <p className="k-muted">{t('library.convertDlg.writtenTo', { folder: outDir })}</p>}
          {ok.length > 0 && !outDir && <p className="k-muted">{t('library.convertDlg.writtenNext', { folder: shortFolder(folderOf(ok[0].output!)) })}</p>}
        </>
      )}
    </Modal>
  );
}

// ----- IO-07 machine-file import options --------------------------------------------------------------

function ImportOptionsDialog({
  mode,
  file,
  resolve,
  engine,
  onClose,
}: {
  mode: 'ask' | 'edit' | 'reopen';
  file?: { name: string; bytes: Uint8Array };
  resolve?: (o: ReturnType<typeof engineOptions> | null) => void;
  engine?: EngineApi;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const charts = useApp((s) => s.charts);
  const prefs = useLibrary((s) => s.importPrefs);
  const dirty = useApp((s) => s.doc.revision !== s.savedRevision);
  const [o, setO] = useState<FullImportOptions>(prefs.options);
  const [remember, setRemember] = useState(true);
  // (Closing an "ask" without choosing cancels the open: askImportOptions watches the dialog.)
  const answer = (v: ReturnType<typeof engineOptions> | null) => resolve?.(v);

  // ----- live preview -----
  // (created in an effect, so React StrictMode's mount → cleanup → mount gets a fresh one)
  const [previewer, setPreviewer] = useState<ImportPreviewer | null>(null);
  const [base, setBase] = useState<ImportPreview | null>(null);
  const [after, setAfter] = useState<ImportPreview | null>(null);
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    if (!file) return;
    const p = new ImportPreviewer(c, file);
    if (!p.supported) return;
    let live = true;
    setPreviewer(p);
    void p.preview(undefined).then((r) => live && r && setBase(r));
    return () => {
      live = false;
      void p.dispose();
    };
  }, [c, file]);
  const options = engineOptions(o, charts);
  const key = JSON.stringify(options ?? {});
  useEffect(() => {
    if (!previewer?.supported) return;
    let live = true;
    if (!options) {
      setAfter(null);
      return;
    }
    setLoading(true);
    void previewer.preview(options).then((p) => {
      if (!live) return;
      setLoading(false);
      if (p) setAfter(p);
    });
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [previewer, key]);
  const shown = options ? after : base;
  const pictureUrl = useObjectUrl(shown?.png ?? null, 'image/png');

  const save = () => saveImportPrefs(c, { asked: true, options: o });
  const confirm = () => {
    if (mode === 'ask') {
      save();
      answer(options);
      onClose();
    } else if (mode === 'edit') {
      save();
      onClose();
      c.toast('success', t('library.import.saved'));
    } else {
      if (remember) save();
      onClose();
      if (engine) void reopenImport(c, engine, options);
    }
  };

  const num = (n: number) => formatInt(n, i18n.language);
  const delta = (a: number, b: number) => (a === b ? num(a) : `${num(a)} → ${num(b)}`);

  return (
    <Modal
      open
      onClose={onClose}
      size="md"
      className="k-lib-dialog k-lib-import"
      title={mode === 'reopen' ? t('library.import.reopenTitle') : t('library.import.title')}
      description={!file ? t('library.import.descriptionEdit') : mode === 'reopen' ? t('library.import.descriptionReopen', { name: file.name }) : t('library.import.description', { name: file.name })}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={() => setO(KEEP_AS_IS)} disabled={!changesFile(o)}>
            {t('library.import.keep')}
          </button>
          <span className="k-spacer" />
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" onClick={confirm}>
            {mode === 'ask' ? t('library.import.open') : mode === 'edit' ? t('common.save') : t('library.import.reopen')}
          </button>
        </>
      }
    >
      <div className="k-lib-import-grid">
        <div className="k-lib-import-fields">
          <NumberField
            label={t('library.import.minStitch')}
            hint={t('library.import.minStitchHint')}
            value={o.min_stitch}
            min={0}
            max={MIN_STITCH_MAX}
            step={0.05}
            decimals={2}
            unit={t('units.mm')}
            slider
            onPreview={(v) => setO((x) => ({ ...x, min_stitch: v }))}
            onCommit={(v) => setO((x) => ({ ...x, min_stitch: v }))}
          />
          <SwitchRow label={t('library.import.merge')} hint={t('library.import.mergeHint')} checked={o.merge_same_color} onChange={(v) => setO((x) => ({ ...x, merge_same_color: v }))} />
          <div className="k-lib-form-stack">
            <label className="k-field-label" htmlFor="k-lib-imp-chart">
              {t('library.import.chart')}
            </label>
            <Select
              id="k-lib-imp-chart"
              ariaLabel={t('library.import.chart')}
              value={o.thread_chart ?? ''}
              options={[{ value: '', label: t('library.import.keepColors') }, ...charts.map((ch) => ({ value: ch.id, label: ch.name }))]}
              onChange={(v) => setO((x) => ({ ...x, thread_chart: v || null }))}
            />
          </div>
          <p className="k-field-hint">{t('library.import.chartHint')}</p>
          <SwitchRow label={t('library.import.lenient')} hint={t('library.import.lenientHint')} checked={o.lenient} onChange={(v) => setO((x) => ({ ...x, lenient: v }))} />
          {mode === 'reopen' && <SwitchRow label={t('library.import.remember')} checked={remember} onChange={setRemember} />}
        </div>
        {previewer?.supported && (
          <figure className="k-lib-import-preview" aria-live="polite">
            <div className={`k-lib-import-pic${loading ? ' loading' : ''}`}>{pictureUrl ? <img src={pictureUrl} alt={t('library.import.previewAlt')} /> : <span className="k-muted">{t('library.import.reading')}</span>}</div>
            {base && (
              <figcaption>
                <dl className="k-lib-stats">
                  <dt>{t('library.import.stitches')}</dt>
                  <dd>{delta(base.stats.stitch_count, shown?.stats.stitch_count ?? base.stats.stitch_count)}</dd>
                  <dt>{t('library.import.colorChanges')}</dt>
                  <dd>{delta(base.stats.color_changes, shown?.stats.color_changes ?? base.stats.color_changes)}</dd>
                  <dt>{t('library.import.size')}</dt>
                  <dd>
                    {formatNum((shown ?? base).stats.width_mm, i18n.language, 1)} × {formatNum((shown ?? base).stats.height_mm, i18n.language, 1)} mm
                  </dd>
                </dl>
              </figcaption>
            )}
          </figure>
        )}
      </div>
      {mode === 'ask' && <p className="k-lib-note">{t('library.import.onceNote')}</p>}
      {mode === 'reopen' && <p className="k-lib-note">{dirty ? t('library.import.reopenDirty') : t('library.import.reopenNote')}</p>}
      {mode === 'reopen' && engine && <LastReport engine={engine} />}
    </Modal>
  );
}

// ----- IO-02 PDF / AI import ---------------------------------------------------------------------------

function VectorImportDialog({ name, bytes, replace, onClose }: { name: string; bytes: Uint8Array; replace: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const hoop = useApp(currentHoop);
  const busy = useApp((s) => s.busy);
  const [keepSize, setKeepSize] = useState(false);
  const [width, setWidth] = useState(Math.round(Math.min(100, (hoop?.width ?? 100) * 0.7)));
  const [center, setCenter] = useState(true);
  const run = async () => {
    const ok = await c.importSvg('', { target_width_mm: keepSize ? null : width, center }, replace, name, bytes);
    if (ok) onClose();
  };
  return (
    <Modal
      open
      onClose={onClose}
      size="sm"
      locked={!!busy}
      title={t('library.vector.title')}
      description={t('svg.description', { name })}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!!busy} onClick={() => void run()}>
            <Import size={15} aria-hidden /> {t('svg.import')}
          </button>
        </>
      }
    >
      <SwitchRow label={t('svg.keepSize')} checked={keepSize} onChange={setKeepSize} />
      {!keepSize && <NumberField label={t('svg.width')} value={width} min={5} max={Math.max(50, hoop?.width ?? 400)} step={1} decimals={0} unit={t('units.mm')} slider onCommit={setWidth} />}
      <SwitchRow label={t('svg.center')} checked={center} onChange={setCenter} />
      <p className="k-field-hint">{t('library.vector.hint')}</p>
    </Modal>
  );
}

// ----- MC-05 Save to USB stick --------------------------------------------------------------------------

function UsbDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const machines = useApp((s) => s.machines);
  const machineId = usbMachineId(c);
  const machine = machines.find((m) => m.id === machineId);
  const formats = useMemo(() => c.machineFormats(), [c]);
  const [drives, setDrives] = useState<{ path: string; label: string }[] | null>(null);
  const [drive, setDrive] = useState('');
  const [folder, setFolder] = useState('');
  const [format, setFormat] = useState<Format>(formats[0] ?? 'dst');
  const [stem, setStem] = useState(() => usbFileName(c, 'dst').replace(/\.dst$/, ''));
  const [remember, setRemember] = useState(true);
  const [busy, setBusy] = useState(false);

  const refresh = async () => {
    setDrives(null);
    const [list, targets] = await Promise.all([listDrives(c), loadUsbTargets(c)]);
    setDrives(list);
    const saved = targets[machineId];
    const match = saved ? list.find((d) => samePath(d.path, saved.drive)) : undefined;
    if (saved) {
      setFolder(saved.folder);
      setFormat(saved.format);
    }
    setDrive((cur) => (cur && list.some((d) => d.path === cur) ? cur : (match?.path ?? list[0]?.path ?? '')));
  };
  useEffect(() => {
    void refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const d = drives?.find((x) => x.path === drive);
  const fileName = `${safeFileStem(stem, 'design')}.${format}`;
  const target: UsbTarget | null = d ? { drive: d.path, label: d.label, folder: safeFolder(folder), format } : null;
  const save = async () => {
    if (!target) return;
    setBusy(true);
    const path = await writeToUsb(c, target, fileName);
    setBusy(false);
    if (!path) return;
    if (remember && machineId) await rememberUsbTarget(c, machineId, target);
    onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      size="sm"
      locked={busy}
      className="k-lib-dialog"
      title={t('library.usb.title')}
      description={machine ? t('library.usb.description', { machine: machineLabel(t, machine) }) : undefined}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose} disabled={busy}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!target || busy} onClick={() => void save()}>
            <Usb size={15} aria-hidden /> {t('library.usb.save')}
          </button>
        </>
      }
    >
      <div className="k-lib-form-row">
        <label className="k-field-label" htmlFor="k-lib-usb-drive">
          {t('library.usb.drive')}
        </label>
        <div className="k-lib-inline">
          <Select
            id="k-lib-usb-drive"
            ariaLabel={t('library.usb.drive')}
            value={drive}
            disabled={!drives?.length}
            options={drives?.length ? drives.map((x) => ({ value: x.path, label: x.label ? `${x.label} (${x.path})` : x.path })) : [{ value: '', label: drives ? t('library.usb.none') : t('library.usb.looking') }]}
            onChange={setDrive}
          />
          <button type="button" className="k-icon-btn" aria-label={t('library.usb.refresh')} title={t('library.usb.refresh')} onClick={() => void refresh()}>
            <RefreshCw size={15} aria-hidden className={drives ? undefined : 'k-spin'} />
          </button>
        </div>
      </div>
      {drives && !drives.length && <p className="k-field-hint">{t('library.usb.plugIn')}</p>}
      <div className="k-lib-form-row">
        <label className="k-field-label" htmlFor="k-lib-usb-folder">
          {t('library.usb.folder')}
        </label>
        <input id="k-lib-usb-folder" className="k-input" placeholder={t('library.usb.folderPlaceholder')} value={folder} onChange={(e) => setFolder(e.target.value)} />
      </div>
      <div className="k-lib-form-row">
        <label className="k-field-label" htmlFor="k-lib-usb-format">
          {t('library.convertDlg.format')}
        </label>
        <Select<Format> id="k-lib-usb-format" ariaLabel={t('library.convertDlg.format')} value={format} options={formats.map((f) => ({ value: f, label: formatLabel(f) }))} onChange={setFormat} />
      </div>
      <div className="k-lib-form-row">
        <label className="k-field-label" htmlFor="k-lib-usb-name">
          {t('library.usb.fileName')}
        </label>
        <input id="k-lib-usb-name" className="k-input" value={stem} onChange={(e) => setStem(e.target.value)} />
      </div>
      {target && <p className="k-lib-path-preview">{joinPath(target.drive, target.folder, fileName)}</p>}
      {machineId && <SwitchRow label={t('library.usb.remember', { machine: machine ? machineLabel(t, machine) : machineId })} checked={remember} onChange={setRemember} />}
    </Modal>
  );
}

// ----- LB-11 Save as template ----------------------------------------------------------------------------

function TemplateDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const templates = useLibrary((s) => s.templates);
  const [name, setName] = useState(() => suggestedTemplateName(c));
  const [preview, setPreview] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    void designPreview(c).then((p) => live && setPreview(p));
    return () => {
      live = false;
    };
  }, [c]);
  const existing = templateNamed(templates, name);
  const save = async () => {
    setBusy(true);
    const ok = await saveAsTemplate(c, name, preview);
    setBusy(false);
    if (ok) onClose();
  };
  return (
    <Modal
      open
      onClose={onClose}
      size="sm"
      locked={busy}
      className="k-lib-dialog"
      title={t('library.templates.saveTitle')}
      description={t('library.templates.saveDescription')}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!name.trim() || busy} onClick={() => void save()}>
            <BookmarkPlus size={15} aria-hidden /> {existing ? t('library.templates.replace') : t('library.templates.save')}
          </button>
        </>
      }
    >
      <div className="k-lib-template-save">
        <div className="k-lib-template-pic">{preview ? <img src={preview} alt="" /> : null}</div>
        <div className="k-lib-template-fields">
          <label className="k-field-label" htmlFor="k-lib-tpl-name">
            {t('library.templates.name')}
          </label>
          <input
            id="k-lib-tpl-name"
            className="k-input"
            value={name}
            maxLength={80}
            autoFocus
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && name.trim()) void save();
            }}
          />
          {existing && <p className="k-field-hint">{t('library.templates.replacesNote', { name: existing.name })}</p>}
          <p className="k-field-hint">{t('library.templates.whereNote')}</p>
        </div>
      </div>
    </Modal>
  );
}

// ----- LB-09 restore ----------------------------------------------------------------------------------

function RestoreDialog({ name, backup, plan, onClose }: { name: string; backup: BackupFile; plan: RestorePlanItem[]; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const [busy, setBusy] = useState(false);
  const created = Date.parse(backup.created);
  const nothing = plan.every((p) => p.added === 0 && p.updated === 0);
  const merge = async () => {
    setBusy(true);
    try {
      const changed = await applyRestore(c, backup);
      onClose();
      c.toast('success', changed.length ? t('library.backup.restored', { count: changed.length }) : t('library.backup.upToDate'));
    } catch (e) {
      c.toast('error', t('errors.open', { message: errorMessage(e) }));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open
      onClose={onClose}
      size="sm"
      locked={busy}
      className="k-lib-dialog"
      title={t('library.backup.restoreTitle')}
      description={Number.isFinite(created) ? t('library.backup.restoreFrom', { name, date: new Intl.DateTimeFormat(i18n.language, { dateStyle: 'medium', timeStyle: 'short' }).format(created) }) : name}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={busy || nothing} onClick={() => void merge()}>
            <ArchiveRestore size={15} aria-hidden /> {t('library.backup.merge')}
          </button>
        </>
      }
    >
      <ul className="k-lib-plan">
        {plan.map((p) => (
          <li key={p.key}>
            <span className="k-lib-plan-name">{t(p.label)}</span>
            <span className="k-lib-plan-what">
              {p.added === 0 && p.updated === 0
                ? t('library.backup.same')
                : [p.added ? t('library.backup.added', { count: p.added }) : '', p.updated ? t('library.backup.updated', { count: p.updated }) : ''].filter(Boolean).join(' · ')}
            </span>
          </li>
        ))}
      </ul>
      <p className="k-lib-note">{t('library.backup.mergeNote')}</p>
    </Modal>
  );
}

// ----- IO-07 what the options changed --------------------------------------------------------------

function ReportBody({ report, chart }: { report: ImportReport; chart: string | null }) {
  const { t, i18n } = useTranslation();
  const parts = reportSummary(t, report, chart, i18n.language);
  return (
    <div className="k-lib-report">
      {parts.length ? (
        <ul className="k-lib-report-list">
          {parts.map((p) => (
            <li key={p}>{p}</li>
          ))}
        </ul>
      ) : (
        <p className="k-muted">{t('library.report.nothing')}</p>
      )}
      {report.warnings.length > 0 && (
        <Disclosure title={t('library.report.warningsTitle', { count: report.warnings.length })} defaultOpen={report.warnings.length <= 5}>
          <ul className="k-lib-report-warnings">
            {report.warnings.map((w, i) => (
              <li key={i}>
                <TriangleAlert size={13} aria-hidden /> {w}
              </li>
            ))}
          </ul>
        </Disclosure>
      )}
    </div>
  );
}

function ImportReportDialog({ name, report, chart, onClose }: { name: string; report: ImportReport; chart: string | null; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <Modal
      open
      onClose={onClose}
      size="sm"
      className="k-lib-dialog"
      title={t('library.report.title')}
      description={name}
      footer={
        <button type="button" className="k-btn primary" onClick={onClose}>
          {t('common.close')}
        </button>
      }
    >
      <ReportBody report={report} chart={chart} />
    </Modal>
  );
}

/** In "Import options of this file": what the options changed when the tab was opened. */
function LastReport({ engine }: { engine: EngineApi }) {
  const { t } = useTranslation();
  const charts = useApp((s) => s.charts);
  useLibrary((s) => s.importsVersion);
  const src = importSourceOf(engine);
  if (!src?.report || !reportHasNews(src.report)) return null;
  const chart = src.options?.thread_chart ? (charts.find((x) => x.id === src.options?.thread_chart)?.name ?? null) : null;
  return (
    <section className="k-lib-lastreport" aria-label={t('library.report.last')}>
      <h4 className="k-lib-subhead">{t('library.report.last')}</h4>
      <ReportBody report={src.report} chart={chart} />
    </section>
  );
}
