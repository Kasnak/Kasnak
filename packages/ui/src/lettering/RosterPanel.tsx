// Team names / personalisation (LT-22, D-56): the name list as a small spreadsheet over the canvas
// (not modal, so the canvas shows the row being previewed). Type or paste (from a spreadsheet:
// tab / comma / semicolon separated), import CSV, step through rows with ↑ / ↓ (the canvas shows
// each row live), export one machine file per row or one file with a stop between rows.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Download, FileUp, Plus, Trash2, X } from 'lucide-react';
import type { Format, Roster } from '@kasnak/engine-api';
import { FORMATS } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { Segmented, Select, Switch } from '../components/common/controls';
import { errorMessage } from '../lib/format';
import { exportRoster, saveRoster, setPlaceholder, singleText } from './commands';
import { addRow, normalizedRoster, parseTable, pasteTable, placeholders, removeRows, rowPreviewCommand, setCell, storedRoster } from './roster';

export function RosterPanel({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const selectedText = useApp(singleText);
  const row = useApp((s) => s.lettering.rosterRow);
  const exportPrefs = useApp((s) => s.lettering.rosterExport);
  const roster = useMemo(() => normalizedRoster(design), [design]);
  const fields = useMemo(() => placeholders(design), [design]);
  const [showOnCanvas, setShowOnCanvas] = useState(true);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const formats = c.machineFormats();
  const [format, setFormat] = useState<Format>(() => (formats.find((f) => f === exportPrefs.format) ?? formats[0] ?? 'dst') as Format);
  const [combined, setCombined] = useState(exportPrefs.combined);
  const tableRef = useRef<HTMLTableElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const usedCols = new Set(fields.map((f) => f.column.toLowerCase()));

  const setRow = useCallback(
    (r: number | null) => {
      const s = c.store.getState();
      if (s.lettering.rosterRow !== r) c.store.setState({ lettering: { ...s.lettering, rosterRow: r } });
    },
    [c],
  );

  // Live preview of the focused row on the canvas.
  useEffect(() => {
    const d = c.store.getState().design;
    if (!showOnCanvas || row === null || !d || row >= roster.rows.length) {
      c.cancelPreview();
      return;
    }
    const cmd = rowPreviewCommand(d, roster, row);
    if (cmd) c.preview(cmd);
    else c.cancelPreview();
  }, [c, row, roster, showOnCanvas]);
  useEffect(
    () => () => {
      c.cancelPreview();
      const s = c.store.getState();
      c.store.setState({ lettering: { ...s.lettering, rosterRow: null } });
    },
    [c],
  );

  const save = (next: Roster, label?: string) => void saveRoster(c, storedRoster(next), label);

  const commitCell = (r: number, col: number) => {
    const k = `${r}:${col}`;
    if (!(k in drafts)) return;
    const v = drafts[k];
    setDrafts((d) => {
      const n = { ...d };
      delete n[k];
      return n;
    });
    if ((roster.rows[r]?.[col] ?? '') !== v) save(setCell(roster, r, col, v));
  };

  // Focus moves after the list re-renders (a row typed in the new-row line becomes a row first).
  const pendingFocus = useRef<[number, number] | null>(null);
  const focusCell = (r: number, col: number): boolean => {
    const el = tableRef.current?.querySelector(`input[data-cell="${r}:${col}"]`) as HTMLInputElement | null;
    if (!el) return false;
    el.focus();
    el.select();
    return true;
  };
  const moveTo = (r: number, col: number) => {
    pendingFocus.current = [r, col];
    requestAnimationFrame(() => {
      if (pendingFocus.current && focusCell(...pendingFocus.current)) pendingFocus.current = null;
    });
  };
  useEffect(() => {
    if (pendingFocus.current && focusCell(...pendingFocus.current)) pendingFocus.current = null;
  }, [roster]);

  const onPaste = (e: React.ClipboardEvent, r: number, col: number) => {
    const text = e.clipboardData.getData('text/plain');
    if (!/[\t\n]/.test(text)) return;
    e.preventDefault();
    const { roster: next, rows } = pasteTable(roster, parseTable(text), r, col);
    save(next, 'lettering.cmd.rosterPaste');
    c.toast('success', t('lettering.roster.pasted', { count: rows }));
  };

  const importCsv = async () => {
    try {
      const f = await c.root.host.openFile({ title: t('lettering.roster.import'), filters: [{ name: t('lettering.roster.csvFiles'), extensions: ['csv', 'txt', 'tsv'] }] });
      if (!f) return;
      if (f.bytes.length > 2 * 1024 * 1024) throw new Error(t('lettering.roster.tooBig'));
      const { roster: next, rows } = pasteTable(roster, parseTable(new TextDecoder().decode(f.bytes)), roster.rows.length, 0);
      save(next, 'lettering.cmd.rosterImport');
      c.toast('success', t('lettering.roster.imported', { count: rows, name: f.name }));
    } catch (err) {
      c.toast('error', t('lettering.roster.importFailed', { message: errorMessage(err) }));
    }
  };

  const doExport = async () => {
    setBusy(true);
    try {
      await exportRoster(c, format, combined);
    } finally {
      setBusy(false);
    }
  };

  const rows = [...roster.rows, roster.columns.map(() => '')]; // the last one is the new-row line
  const canExport = typeof c.engine.exportRoster === 'function';

  return (
    <div
      ref={panelRef}
      className="k-lt-roster"
      role="dialog"
      aria-modal="false"
      aria-label={t('lettering.roster.title')}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.stopPropagation();
          onClose();
        }
      }}
    >
      <header className="k-lt-roster-head">
        <h2>{t('lettering.roster.title')}</h2>
        <span className="k-muted">{t('lettering.roster.count', { count: roster.rows.length })}</span>
        <button type="button" className="k-icon-btn small" aria-label={t('common.close')} title={t('common.close')} onClick={onClose}>
          <X size={15} aria-hidden />
        </button>
      </header>
      {fields.length === 0 ? (
        <div className="k-lt-roster-empty">
          <p>{t('lettering.roster.noFields')}</p>
          {selectedText && (
            <button type="button" className="k-btn small primary" onClick={() => void setPlaceholder(c, selectedText.id, t('lettering.roster.defaultColumn'))}>
              {t('lettering.roster.useSelected')}
            </button>
          )}
        </div>
      ) : (
        <>
          <div className="k-lt-roster-tools">
            <button type="button" className="k-btn ghost small" onClick={() => void importCsv()}>
              <FileUp size={14} aria-hidden /> {t('lettering.roster.import')}
            </button>
            <button type="button" className="k-btn ghost small" onClick={() => save(addRow(roster, (row ?? roster.rows.length - 1) + 1), 'lettering.cmd.rosterRow')}>
              <Plus size={14} aria-hidden /> {t('lettering.roster.addRow')}
            </button>
            <button type="button" className="k-btn ghost small" disabled={row === null || row >= roster.rows.length} onClick={() => row !== null && save(removeRows(roster, [row]), 'lettering.cmd.rosterRow')}>
              <Trash2 size={14} aria-hidden /> {t('lettering.roster.deleteRow')}
            </button>
            <span className="k-inline-field">
              {t('lettering.roster.showOnCanvas')}
              <Switch checked={showOnCanvas} label={t('lettering.roster.showOnCanvas')} onChange={setShowOnCanvas} />
            </span>
          </div>
          <div className="k-lt-roster-grid">
            <table ref={tableRef}>
              <thead>
                <tr>
                  <th scope="col">#</th>
                  {roster.columns.map((col) => (
                    <th key={col} scope="col" className={usedCols.has(col.toLowerCase()) ? '' : 'unused'} title={usedCols.has(col.toLowerCase()) ? undefined : t('lettering.roster.unusedColumn')}>
                      {col}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map((cells, r) => {
                  const isNew = r === roster.rows.length;
                  return (
                    <tr key={r} className={`${row === r ? 'current' : ''}${isNew ? ' new' : ''}`}>
                      <th scope="row">{isNew ? '+' : r + 1}</th>
                      {cells.map((v, col) => {
                        const k = `${r}:${col}`;
                        const fallback = fields.find((f) => f.column.toLowerCase() === roster.columns[col].toLowerCase())?.text ?? '';
                        return (
                          <td key={col}>
                            <input
                              className="k-input slim"
                              data-cell={k}
                              aria-label={t('lettering.roster.cell', { column: roster.columns[col], row: r + 1 })}
                              placeholder={isNew ? t('lettering.roster.newRow') : fallback}
                              value={k in drafts ? drafts[k] : v}
                              onFocus={() => setRow(isNew ? null : r)}
                              onChange={(e) => setDrafts((d) => ({ ...d, [k]: e.target.value }))}
                              onBlur={() => commitCell(r, col)}
                              onPaste={(e) => onPaste(e, r, col)}
                              onKeyDown={(e) => {
                                if (e.key === 'ArrowDown' || (e.key === 'Enter' && !e.shiftKey)) {
                                  e.preventDefault();
                                  commitCell(r, col);
                                  moveTo(r + 1, col);
                                } else if (e.key === 'ArrowUp' || (e.key === 'Enter' && e.shiftKey)) {
                                  e.preventDefault();
                                  commitCell(r, col);
                                  if (r > 0) moveTo(r - 1, col);
                                } else if (e.key === 'Escape' && k in drafts) {
                                  e.stopPropagation();
                                  setDrafts((d) => {
                                    const n = { ...d };
                                    delete n[k];
                                    return n;
                                  });
                                }
                              }}
                            />
                          </td>
                        );
                      })}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <p className="k-field-hint">{t('lettering.roster.hint')}</p>
          <div className="k-lt-roster-export">
            <Select<Format> ariaLabel={t('lettering.roster.format')} value={format} options={formats.map((f) => ({ value: f, label: FORMATS.find((x) => x.id === f)?.name ?? f.toUpperCase() }))} onChange={setFormat} />
            <Segmented<'files' | 'combined'>
              ariaLabel={t('lettering.roster.mode')}
              value={combined ? 'combined' : 'files'}
              options={[
                { value: 'files', label: t('lettering.roster.perRow'), description: t('lettering.roster.perRowHint') },
                { value: 'combined', label: t('lettering.roster.combined'), description: t('lettering.roster.combinedHint') },
              ]}
              onChange={(v) => setCombined(v === 'combined')}
            />
            <button type="button" className="k-btn primary small" disabled={!canExport || busy || !roster.rows.length} onClick={() => void doExport()}>
              <Download size={14} aria-hidden /> {t('lettering.roster.export')}
            </button>
          </div>
          {!canExport && <p className="k-field-hint">{t('lettering.roster.noExport')}</p>}
        </>
      )}
    </div>
  );
}
