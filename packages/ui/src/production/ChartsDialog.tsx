// My thread charts (CO-05) and the conversion table between two charts (CO-06).
//
// My charts: import CSV / .kasthreads, rename, export, delete, use for the design; "My stash" —
// add the design's threads or any chart's threads, remove. Conversion: the design's threads (or a
// whole chart) → the nearest threads of another chart with ΔE00 and a match-quality word; copy /
// save CSV; for the design: make a colourway with the converted threads (non-destructive) or
// replace the palette (one undo step each).

import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ClipboardCopy, Download, FileDown, FileUp, Layers3, Pencil, Plus, Replace, Trash2, X } from 'lucide-react';
import type { Thread, ThreadChart } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { Modal } from '../components/common/Modal';
import { Select } from '../components/common/controls';
import {
  addToStash,
  conversionCsv,
  chartConversion,
  conversionTable,
  type ConversionLine,
  deleteChart,
  exportChart,
  importChart,
  lastImport,
  isUserChartId,
  matchQuality,
  removeFromStash,
  renameChart,
  STASH_ID,
} from './charts';
import { EMPTY_COLORWAYS, nextColorwayName, normalizeThreads, setActiveColorway, setColorwayThreads, viewPalette } from './colorways';
import { DialogTabs } from './controls';
import { usedSlots } from './palette';

type Tab = 'mine' | 'convert';

export function ChartsDialog({ initialTab, onClose }: { initialTab?: Tab; onClose: () => void }) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>(initialTab ?? 'mine');
  return (
    <Modal open onClose={onClose} title={t('prod.charts.title')} description={t('prod.charts.description')} size="lg" className="k-prod-charts-modal">
      <DialogTabs<Tab>
        ariaLabel={t('prod.charts.title')}
        value={tab}
        options={[
          { value: 'mine', label: t('prod.charts.mine') },
          { value: 'convert', label: t('prod.convert.title') },
        ]}
        onChange={setTab}
      />
      <div role="tabpanel">{tab === 'mine' ? <MyCharts /> : <Conversion />}</div>
    </Modal>
  );
}

function MyCharts() {
  const { t } = useTranslation();
  const c = useController();
  const mine = useApp((s) => s.production.userCharts);
  const charts = useApp((s) => s.charts);
  const designChart = useApp((s) => s.design?.settings.thread_chart ?? null);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  const [renaming, setRenaming] = useState<string | null>(null);
  // Rows the last import could not read (engine or fallback reader).
  const [skipped, setSkipped] = useState<{ name: string; skipped: string[] } | null>(null);
  const [browse, setBrowse] = useState<string>('');
  const [query, setQuery] = useState('');
  const stash = mine.find((ch) => ch.id === STASH_ID) ?? null;
  const others = mine.filter((ch) => ch.id !== STASH_ID);
  const browseChart = charts.find((ch) => ch.id === browse) ?? null;
  const q = query.trim().toLowerCase();
  const found = useMemo(
    () => (browseChart ? browseChart.threads.filter((th) => !q || `${th.name} ${th.code ?? ''} ${th.brand ?? ''}`.toLowerCase().includes(q)).slice(0, 120) : []),
    [browseChart, q],
  );

  const addDesignThreads = () => {
    const s = c.store.getState();
    if (!s.design) return;
    const n = addToStash(c, usedSlots(s.design).map((i) => viewPalette(s)[i]));
    c.toast('success', n ? t('prod.charts.addedToStash', { count: n }) : t('prod.charts.alreadyInStash'));
  };

  const useForDesign = (id: string) => void c.setSettings({ thread_chart: id }, cmdLabel('cmd.chart'));

  const row = (ch: ThreadChart & { stash?: boolean }) => (
    <li key={ch.id} className="k-prod-chart-row">
      <span className="k-prod-chart-swatches" aria-hidden>
        {ch.threads.slice(0, 10).map((th, i) => (
          <span key={i} style={{ background: th.color }} />
        ))}
      </span>
      {renaming === ch.id ? (
        <input
          className="k-input slim"
          autoFocus
          aria-label={t('prod.charts.rename')}
          defaultValue={ch.name}
          onBlur={(e) => {
            renameChart(c, ch.id, e.target.value);
            setRenaming(null);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
            if (e.key === 'Escape') {
              e.stopPropagation();
              setRenaming(null);
            }
          }}
        />
      ) : (
        <span className="k-prod-chart-name">
          {ch.name} <span className="k-muted">· {t('prod.charts.count', { count: ch.threads.length })}</span>
          {designChart === ch.id && <span className="k-tag">{t('prod.charts.inUse')}</span>}
        </span>
      )}
      <span className="k-prod-chart-actions">
        {designChart !== ch.id && (
          <button type="button" className="k-btn ghost small" onClick={() => useForDesign(ch.id)}>
            {t('prod.charts.useForDesign')}
          </button>
        )}
        <button type="button" className="k-icon-btn small" aria-label={t('prod.charts.renameOf', { name: ch.name })} title={t('prod.charts.rename')} onClick={() => setRenaming(ch.id)}>
          <Pencil size={14} />
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('prod.charts.exportOf', { name: ch.name })} title={t('prod.charts.exportKas')} onClick={() => void exportChart(c, ch, 'kasthreads')}>
          <FileDown size={14} />
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('prod.charts.exportCsvOf', { name: ch.name })} title={t('prod.charts.exportCsv')} onClick={() => void exportChart(c, ch, 'csv')}>
          <Download size={14} />
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('prod.charts.deleteOf', { name: ch.name })} title={t('prod.charts.delete')} onClick={() => deleteChart(c, ch.id)}>
          <Trash2 size={14} />
        </button>
      </span>
    </li>
  );

  return (
    <div className="k-prod-mycharts">
      <div className="k-inline-actions">
        <button type="button" className="k-btn small" onClick={() => void importChart(c).then((chart) => setSkipped(chart ? lastImport(c) : null))}>
          <FileUp size={14} aria-hidden /> {t('prod.charts.import')}
        </button>
        <span className="k-field-hint">{t('prod.charts.importHint')}</span>
      </div>
      {skipped && skipped.skipped.length > 0 && (
        <div className="k-banner warning k-prod-skipped" role="status">
          <div>
            <strong>{t('prod.charts.skippedTitle', { count: skipped.skipped.length, name: skipped.name })}</strong>
            <ul className="k-compact-list">
              {skipped.skipped.slice(0, 50).map((row, i) => (
                <li key={i}>{row}</li>
              ))}
            </ul>
          </div>
        </div>
      )}
      <h4 className="k-prod-h">{t('prod.charts.stashName')}</h4>
      <p className="k-field-hint">{t('prod.charts.stashHint')}</p>
      {stash ? <ul className="k-prod-chart-list">{row(stash)}</ul> : null}
      {stash && stash.threads.length > 0 && (
        <div className="k-prod-stash" role="list" aria-label={t('prod.charts.stashName')}>
          {stash.threads.map((th, i) => (
            <span key={`${th.color}-${th.code}-${i}`} className="k-prod-stash-item" role="listitem" title={`${th.brand ?? ''} ${th.code ?? ''} ${th.name}`.trim()}>
              <span className="k-swatch small" style={{ background: th.color }} aria-hidden />
              <span className="k-prod-stash-name">{th.code || th.name}</span>
              <button type="button" className="k-icon-btn tiny" aria-label={t('prod.charts.removeFromStash', { name: th.name })} onClick={() => removeFromStash(c, i)}>
                <X size={11} />
              </button>
            </span>
          ))}
        </div>
      )}
      <div className="k-inline-actions">
        <button type="button" className="k-btn ghost small" disabled={!hasObjects} onClick={addDesignThreads}>
          <Plus size={14} aria-hidden /> {t('prod.charts.addDesignThreads')}
        </button>
        <Select
          ariaLabel={t('prod.charts.browse')}
          value={browse}
          options={[{ value: '', label: t('prod.charts.browse') }, ...charts.filter((ch) => ch.id !== STASH_ID).map((ch) => ({ value: ch.id, label: ch.name }))]}
          onChange={setBrowse}
        />
      </div>
      {browseChart && (
        <div className="k-prod-browse">
          <input className="k-input" type="search" placeholder={t('prod.charts.search')} aria-label={t('prod.charts.search')} value={query} onChange={(e) => setQuery(e.target.value)} />
          <ul className="k-prod-browse-list">
            {found.map((th, i) => (
              <li key={`${th.code}-${th.color}-${i}`}>
                <button type="button" className="k-match-row" onClick={() => {
                  const n = addToStash(c, [th]);
                  c.toast('success', n ? t('prod.charts.addedToStash', { count: n }) : t('prod.charts.alreadyInStash'));
                }}>
                  <span className="k-swatch small" style={{ background: th.color }} />
                  <span className="k-match-name">
                    {th.name}
                    <span className="k-muted"> {th.code}</span>
                  </span>
                  <Plus size={13} aria-label={t('prod.charts.addToStash')} />
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <h4 className="k-prod-h">{t('prod.charts.imported')}</h4>
      {others.length ? <ul className="k-prod-chart-list">{others.map(row)}</ul> : <p className="k-muted">{t('prod.charts.noneImported')}</p>}
      <p className="k-field-hint">{t('prod.charts.privacy')}</p>
    </div>
  );
}

function Conversion() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const charts = useApp((s) => s.charts);
  const design = useApp((s) => s.design);
  const shown = useApp(viewPalette);
  const colorways = useApp((s) => s.design?.colorways ?? EMPTY_COLORWAYS);
  const designChart = design?.settings.thread_chart ?? null;
  const [from, setFrom] = useState<string>(design && design.objects.length ? '' : (designChart ?? charts[0]?.id ?? ''));
  const [to, setTo] = useState<string>(charts.find((ch) => ch.id !== designChart)?.id ?? charts[0]?.id ?? '');
  const [query, setQuery] = useState('');
  const slots = useMemo(() => (design ? usedSlots(design) : []), [design]);
  const source: Thread[] = useMemo(() => (from === '' ? slots.map((i) => shown[i]) : (charts.find((ch) => ch.id === from)?.threads ?? [])), [from, slots, shown, charts]);
  const target = charts.find((ch) => ch.id === to) ?? null;
  // Charts: the engine's table when it has one (user charts included); the design's threads: local matcher.
  const localRows = useMemo(() => (target ? conversionTable(source, target.threads) : []), [source, target]);
  const useEngine = from !== '' && !!target && typeof c.engine.conversionTable === 'function';
  const [engineRows, setEngineRows] = useState<{ key: string; rows: ConversionLine[] } | null>(null);
  useEffect(() => {
    if (!useEngine || !target) return;
    let alive = true;
    const key = `${from}|${to}`;
    void chartConversion(c, from, to, source, target.threads).then((r) => alive && setEngineRows({ key, rows: r }));
    return () => {
      alive = false;
    };
  }, [useEngine, from, to, source, target, c]);
  const rows = useEngine && engineRows?.key === `${from}|${to}` ? engineRows.rows : localRows;
  const q = query.trim().toLowerCase();
  const visible = rows.filter((r) => !q || `${r.from.name} ${r.from.code ?? ''} ${r.to?.name ?? ''} ${r.to?.code ?? ''}`.toLowerCase().includes(q));
  const fromName = from === '' ? t('prod.convert.thisDesign') : (charts.find((ch) => ch.id === from)?.name ?? '');
  const csv = () => conversionCsv(rows, fromName, target?.name ?? '');
  const lang = i18n.language;

  // Design threads → new colourway / palette (slot by slot).
  const converted = () => {
    const next: (Thread | null)[] = design ? design.palette.map(() => null) : [];
    slots.forEach((slot, k) => {
      const r = rows[k];
      if (r?.to) next[slot] = { ...r.to };
    });
    return next;
  };
  const makeColorway = async () => {
    if (!design || !target) return;
    const threads = normalizeThreads(converted(), design.palette);
    const name = colorways.some((cw) => cw.name === target.name) ? nextColorwayName(colorways, target.name) : target.name;
    const ok = await c.exec((d) => c.batch([{ type: 'set_colorways', colorways: [...(d.colorways ?? []), { name, threads, fabric_color: null }] }], cmdLabel('prod.cmd.addColorway')));
    if (ok) {
      setActiveColorway(c, (c.store.getState().design?.colorways?.length ?? 1) - 1);
      c.toast('success', t('prod.convert.colorwayMade', { name }));
    }
  };
  const replacePalette = () => {
    if (!design || !target) return;
    const next = converted();
    const active = c.store.getState().productionDoc.colorway;
    // A colourway on view: its threads are replaced, the palette stays.
    if (active !== null && design.colorways?.[active]) {
      void setColorwayThreads(c, active, next.map((th) => th ?? undefined), cmdLabel('prod.cmd.convertPalette', { chart: target.name }));
      return;
    }
    void c.exec((d) => c.batch([{ type: 'set_palette', palette: d.palette.map((p, i) => next[i] ?? p) }, { type: 'set_settings', settings: { ...d.settings, thread_chart: target.id } }], cmdLabel('prod.cmd.convertPalette', { chart: target.name })));
  };

  const sourceOptions = [
    ...(design && design.objects.length ? [{ value: '', label: t('prod.convert.thisDesign') }] : []),
    ...charts.map((ch) => ({ value: ch.id, label: `${ch.name}${isUserChartId(ch.id) ? ` (${t('prod.charts.mineShort')})` : ''}` })),
  ];

  if (charts.length === 0) return <p className="k-muted">{t('prod.convert.noCharts')}</p>;

  return (
    <div className="k-prod-convert">
      <div className="k-prod-row2">
        <div className="k-field">
          <label className="k-field-label" htmlFor="k-convert-from">
            {t('prod.convert.from')}
          </label>
          <Select id="k-convert-from" ariaLabel={t('prod.convert.from')} value={from} options={sourceOptions} onChange={setFrom} />
        </div>
        <div className="k-field">
          <label className="k-field-label" htmlFor="k-convert-to">
            {t('prod.convert.to')}
          </label>
          <Select id="k-convert-to" ariaLabel={t('prod.convert.to')} value={to} options={charts.map((ch) => ({ value: ch.id, label: ch.name }))} onChange={setTo} />
        </div>
      </div>
      <div className="k-inline-actions">
        <input className="k-input" type="search" placeholder={t('prod.convert.search')} aria-label={t('prod.convert.search')} value={query} onChange={(e) => setQuery(e.target.value)} />
        <button type="button" className="k-btn ghost small" disabled={!rows.length} onClick={() => void c.copyText(csv()).then((ok) => c.toast(ok ? 'success' : 'error', t(ok ? 'prod.usage.copied' : 'prod.usage.copyFailed')))}>
          <ClipboardCopy size={14} aria-hidden /> {t('prod.convert.copy')}
        </button>
        <button
          type="button"
          className="k-btn ghost small"
          disabled={!rows.length}
          onClick={() =>
            void c.root.host
              .saveFile({ title: t('prod.convert.title'), defaultName: `${fromName} - ${target?.name ?? ''}.csv`.replace(/[\\/:*?"<>|]/g, '_'), filters: [{ name: 'CSV', extensions: ['csv'] }], data: new TextEncoder().encode(csv()) })
              .then((saved) => saved && c.toast('success', t('export.done', { name: saved.name })))
          }
        >
          <Download size={14} aria-hidden /> {t('prod.convert.saveCsv')}
        </button>
      </div>
      <div className="k-prod-table-wrap">
        <table className="k-prod-table">
          <thead>
            <tr>
              <th scope="col">{fromName}</th>
              <th scope="col">{target?.name ?? ''}</th>
              <th scope="col" className="num" title={t('palette.deltaE')}>
                ΔE
              </th>
            </tr>
          </thead>
          <tbody>
            {visible.slice(0, 400).map((r, i) => (
              <tr key={i}>
                <td>
                  <span className="k-swatch small" style={{ background: r.from.color }} aria-hidden /> {r.from.code ? `${r.from.code} · ` : ''}
                  {r.from.name}
                </td>
                <td>
                  {r.to ? (
                    <>
                      <span className="k-swatch small" style={{ background: r.to.color }} aria-hidden /> {r.to.code ? `${r.to.code} · ` : ''}
                      {r.to.name}
                    </>
                  ) : (
                    '—'
                  )}
                </td>
                <td className="num">
                  {Number.isFinite(r.distance) ? r.distance.toLocaleString(lang, { maximumFractionDigits: 1 }) : '—'}{' '}
                  <span className={`k-prod-quality ${matchQuality(r.distance)}`}>{t(`prod.convert.quality.${matchQuality(r.distance)}`)}</span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {visible.length > 400 && <p className="k-field-hint">{t('prod.convert.more', { count: visible.length - 400 })}</p>}
      {from === '' && target && rows.length > 0 && (
        <div className="k-inline-actions">
          <button type="button" className="k-btn primary small" onClick={() => void makeColorway()}>
            <Layers3 size={14} aria-hidden /> {t('prod.convert.makeColorway', { chart: target.name })}
          </button>
          <button type="button" className="k-btn ghost small" onClick={replacePalette}>
            <Replace size={14} aria-hidden /> {t('prod.convert.replace')}
          </button>
        </div>
      )}
    </div>
  );
}
