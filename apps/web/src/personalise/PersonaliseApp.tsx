// Kasnak Web personalisation mode (LT-23, `?personalise`): a simple screen for a shop counter or
// an end user. Open a design with name fields (or one of the editor's templates), type or paste
// the names, see each name stitched with its stitch count and sewing time, export one file per
// name or one file with stops between the names.

import { useCallback, useEffect, useMemo, useRef, useState, type ChangeEvent, type DragEvent } from 'react';
import type { EngineApi, Format, PatternData } from '@kasnak/engine-api';
import { FORMATS } from '@kasnak/engine-api';
import { handoverIdOf, takeHandover } from '@kasnak/engine-wasm';
import { createStitchRenderer, fitView, patternBounds, type KasnakStitchRenderer } from '@kasnak/renderer';
import {
  addRow,
  addTable,
  cellText,
  formatDuration,
  fromBase64,
  parseTable,
  plainTexts,
  removeRow,
  rowLabel,
  safeStem,
  setCell,
  zipFiles,
} from './model';
import { PersonaliseSession, type RowStats, type StoredTemplate } from './session';
import { pickLanguage, t as translate, type Lang, type StringKey } from './strings';
import './personalise.css';

type Notice = { kind: 'ok' | 'error'; text: string } | null;

const SAVE_DELAY_MS = 400;
const PREVIEW_DELAY_MS = 150;
const STATS_DELAY_MS = 600;

/** A handover is read once per page, even if the effect runs twice (React strict mode). */
const handovers = new Map<string, ReturnType<typeof takeHandover>>();
function takeOnce(id: string): ReturnType<typeof takeHandover> {
  let p = handovers.get(id);
  if (!p) {
    p = takeHandover(id);
    handovers.set(id, p);
  }
  return p;
}

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function PersonaliseApp({ engine }: { engine: EngineApi }) {
  const session = useMemo(() => new PersonaliseSession(engine), [engine]);
  const [lang, setLang] = useState<Lang>(() => pickLanguage(null, typeof navigator === 'undefined' ? [] : navigator.languages ?? []));
  const t = useCallback((key: StringKey, args?: Record<string, string | number>) => translate(lang, key, args), [lang]);
  const [loading, setLoading] = useState(false);
  const [version, setVersion] = useState(0); // bumps when the session's design / roster changed
  const [templates, setTemplates] = useState<StoredTemplate[]>([]);
  const [row, setRow] = useState(0);
  const [preview, setPreview] = useState<{ pattern: PatternData | null; stats: RowStats } | null>(null);
  const [formats, setFormats] = useState<Format[]>(FORMATS.map((f) => f.id));
  const [format, setFormat] = useState<Format>('dst');
  const [combined, setCombined] = useState(false);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<Notice>(null);
  const [paste, setPaste] = useState('');
  const [, setStatsTick] = useState(0);
  const saveTimer = useRef<number | null>(null);
  const fileInput = useRef<HTMLInputElement | null>(null);
  const csvInput = useRef<HTMLInputElement | null>(null);
  /** Cell to focus after the next render (Enter moves down, adding a row at the end). */
  const focusCell = useRef<string | null>(null);

  useEffect(() => {
    const key = focusCell.current;
    if (!key) return;
    focusCell.current = null;
    document.querySelector<HTMLInputElement>(`.kp-table input[data-cell="${key}"]`)?.focus();
  });

  const design = session.design;
  const roster = session.roster;
  const rowCount = roster.rows.length;

  // Language and theme follow the editor's choices (read only).
  useEffect(() => {
    void engine.host.loadSetting<string>('ui.language').then((v) => setLang(pickLanguage(v, navigator.languages ?? [])), () => undefined);
    // The full theme needs data-theme (the system preference alone sets only a few colours).
    const system = () => (typeof matchMedia === 'function' && matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
    void engine.host.loadSetting<string>('ui.theme').then(
      (v) => (document.documentElement.dataset.theme = v === 'dark' || v === 'light' ? v : system()),
      () => (document.documentElement.dataset.theme = system()),
    );
    void session.templates().then(setTemplates);
    return () => void session.dispose();
  }, [engine, session]);

  // A design handed over by the editor (HostApi.openPersonalise): opened at once, taken once.
  useEffect(() => {
    const id = handoverIdOf(window.location.search);
    if (!id) return;
    let live = true;
    setLoading(true);
    void takeOnce(id)
      .then(async (h) => {
        // The id is used up: a reload shows the start screen instead of waiting for it again.
        const url = new URL(window.location.href);
        url.searchParams.delete('design');
        window.history.replaceState(null, '', url.pathname + url.search.replace(/=(&|$)/g, '$1') + url.hash);
        if (!live) return;
        if (h) await open(/\.kas$/i.test(h.name) ? h.name : `${h.name}.kas`, h.bytes);
        else setNotice({ kind: 'error', text: t('handoverMissing') });
      })
      .catch((e: unknown) => live && setNotice({ kind: 'error', text: t('error', { message: errorText(e) }) }))
      .finally(() => live && setLoading(false));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per page
  }, []);

  const bump = () => setVersion((v) => v + 1);

  const open = async (name: string, bytes: Uint8Array) => {
    setLoading(true);
    setNotice(null);
    try {
      await session.open(name, bytes);
      setRow(0);
      const f = await session.formats();
      setFormats(f);
      setFormat(f[0] ?? 'dst');
      bump();
    } catch (e) {
      setNotice({ kind: 'error', text: t('error', { message: errorText(e) }) });
    } finally {
      setLoading(false);
    }
  };

  const openPicked = async (file: File | undefined | null) => {
    if (!file) return;
    await open(file.name, new Uint8Array(await file.arrayBuffer()));
  };

  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    void openPicked(e.dataTransfer.files?.[0]);
  };

  // Store the list a moment after the last edit (one undo step per pause, not per key).
  const changeRoster = (next: typeof roster) => {
    session.roster = next;
    bump();
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      saveTimer.current = null;
      void session.saveRoster(session.roster).catch((e) => setNotice({ kind: 'error', text: t('error', { message: errorText(e) }) }));
    }, SAVE_DELAY_MS);
  };

  // Preview of the selected name (latest wins).
  useEffect(() => {
    if (!design) return;
    let live = true;
    const index = Math.min(row, Math.max(0, rowCount - 1));
    // A short pause while typing, so every key does not plan a name.
    const timer = window.setTimeout(() => {
      void session.rowResult(index).then((r) => {
        if (live) setPreview(r);
        setStatsTick((n) => n + 1);
      });
    }, PREVIEW_DELAY_MS);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [session, design, roster, row, rowCount, version]);

  // Numbers of every name, in the background (cached per row content).
  useEffect(() => {
    if (!design) return;
    let live = true;
    const timer = window.setTimeout(() => {
      void (async () => {
        for (let i = 0; i < rowCount && live; i++) {
          if (session.cachedStats(i)) continue;
          await session.rowResult(i);
          if (live) setStatsTick((n) => n + 1);
        }
      })();
    }, STATS_DELAY_MS);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [session, design, roster, rowCount, version]);

  const makeFields = async () => {
    setBusy(true);
    try {
      await session.makeFields();
      bump();
    } catch (e) {
      setNotice({ kind: 'error', text: t('error', { message: errorText(e) }) });
    } finally {
      setBusy(false);
    }
  };

  const addPasted = (text: string) => {
    const { roster: next, added } = addTable(roster, parseTable(text));
    if (added) {
      changeRoster(next);
      setNotice({ kind: 'ok', text: t('added', { n: added }) });
    }
    return added;
  };

  const importCsv = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    addPasted(new TextDecoder().decode(new Uint8Array(await file.arrayBuffer())));
  };

  const doExport = async () => {
    setBusy(true);
    setNotice(null);
    try {
      const files = await session.export(format, combined);
      const stem = safeStem(design?.meta.name || session.fileName.replace(/\.kas$/i, ''));
      if (files.length === 1) {
        const saved = await engine.host.saveFile({ defaultName: files[0].name, filters: [{ name: format.toUpperCase(), extensions: [format] }], data: files[0].bytes });
        if (saved) setNotice({ kind: 'ok', text: t('exportedOne', { name: saved.name }) });
      } else if (files.length > 1) {
        const saved = await engine.host.saveFile({ defaultName: `${stem}-names.zip`, filters: [{ name: 'ZIP', extensions: ['zip'] }], data: zipFiles(files) });
        if (saved) setNotice({ kind: 'ok', text: t('exported', { n: files.length }) });
      }
    } catch (e) {
      setNotice({ kind: 'error', text: t('error', { message: errorText(e) }) });
    } finally {
      setBusy(false);
    }
  };

  const statsText = (s: RowStats | undefined) => {
    if (!s) return { stitches: '…', time: '…', note: '' };
    if (s.error) return { stitches: '–', time: '–', note: s.error.name === 'LimitError' ? t('tooLarge') : t('failed') };
    return { stitches: s.stitches.toLocaleString(lang), time: Number.isFinite(s.seconds) ? formatDuration(s.seconds, lang) : '–', note: '' };
  };

  const totals = (() => {
    let stitches = 0;
    let seconds = 0;
    let known = 0;
    let named = 0;
    for (let i = 0; i < rowCount; i++) {
      if (!roster.rows[i]?.some((c) => c.trim())) continue; // empty rows are not exported
      named++;
      const s = session.cachedStats(i);
      if (s && !s.error) {
        stitches += s.stitches;
        seconds += Number.isFinite(s.seconds) ? s.seconds : 0;
        known++;
      }
    }
    return { stitches, seconds, complete: known === named };
  })();

  const header = (
    <header className="kp-header">
      <div className="kp-brand">
        <img src="./icons/icon.svg" alt="" width={28} height={28} />
        <div>
          <h1>{t('title')}</h1>
          <p>{t('subtitle')}</p>
        </div>
      </div>
      <div className="kp-header-actions">
        <button type="button" className="k-btn" onClick={() => fileInput.current?.click()}>
          {t('open')}
        </button>
        <a className="k-btn ghost" href="./">
          {t('editor')}
        </a>
        <button type="button" className="k-btn ghost" onClick={() => setLang(lang === 'en' ? 'tr' : 'en')}>
          {t('language')}
        </button>
      </div>
      <input ref={fileInput} type="file" accept=".kas" hidden onChange={(e) => void openPicked(e.target.files?.[0])} />
    </header>
  );

  if (!design) {
    return (
      <div className="kp-app" lang={lang} onDragOver={(e) => e.preventDefault()} onDrop={onDrop}>
        {header}
        <main className="kp-start">
          <section className="kp-drop">
            <p>{loading ? t('loading') : t('openHint')}</p>
            <button type="button" className="k-btn primary" disabled={loading} onClick={() => fileInput.current?.click()}>
              {t('open')}
            </button>
          </section>
          <section className="kp-templates">
            <h2>{t('templates')}</h2>
            {templates.length === 0 && <p className="kp-muted">{t('noTemplates')}</p>}
            <ul>
              {templates.map((tpl) => (
                <li key={tpl.id}>
                  <button type="button" className="kp-template" disabled={loading} onClick={() => void open(`${tpl.name}.kas`, fromBase64(tpl.kas))}>
                    {tpl.preview ? <img src={tpl.preview} alt="" /> : <span className="kp-template-blank" />}
                    <span>{tpl.name}</span>
                  </button>
                </li>
              ))}
            </ul>
          </section>
          {notice && <p className={`kp-notice ${notice.kind}`}>{notice.text}</p>}
        </main>
      </div>
    );
  }

  const fields = session.fields;
  const current = Math.min(row, Math.max(0, rowCount - 1));
  const shown = statsText(preview?.stats);
  const canMakeFields = fields.length === 0 && plainTexts(design).length > 0;

  return (
    <div className="kp-app" lang={lang} onDragOver={(e) => e.preventDefault()} onDrop={onDrop}>
      {header}
      <main className="kp-main">
        <section className="kp-preview" aria-label={t('preview')}>
          <PatternView pattern={preview?.pattern ?? null} fabric={design.settings.fabric_color ?? '#f4f1ea'} />
          <div className="kp-preview-bar">
            <span className="kp-badge">
              {rowCount ? t('previewOf', { n: current + 1, count: rowCount }) : t('template')}
              {rowCount > 0 && rowLabel(roster, current) && <strong> · {rowLabel(roster, current)}</strong>}
            </span>
            <span>
              {t('stitches')}: <strong>{shown.stitches}</strong> · {t('time')}: <strong>{shown.time}</strong>
              {shown.note && <em className="kp-warn"> · {shown.note}</em>}
            </span>
            <span className="kp-nav">
              <button type="button" className="k-btn ghost" disabled={current <= 0} onClick={() => setRow(current - 1)} aria-label="Previous">
                ‹
              </button>
              <button type="button" className="k-btn ghost" disabled={current >= rowCount - 1} onClick={() => setRow(current + 1)} aria-label="Next">
                ›
              </button>
            </span>
          </div>
        </section>

        <section className="kp-side">
          <div className="kp-card">
            <h2>{design.meta.name || session.fileName}</h2>
            <h3>{t('fields')}</h3>
            {fields.length > 0 ? (
              <ul className="kp-chips">
                {fields.map((f) => (
                  <li key={f.id} title={f.text}>
                    {f.column}
                  </li>
                ))}
              </ul>
            ) : (
              <div className="kp-empty">
                <p>{t('noFields')}</p>
                {canMakeFields ? (
                  <button type="button" className="k-btn primary" disabled={busy} onClick={() => void makeFields()}>
                    {t('makeFields')}
                  </button>
                ) : (
                  <p className="kp-muted">{t('noTexts')}</p>
                )}
              </div>
            )}
          </div>

          {roster.columns.length > 0 && (
            <div className="kp-card kp-names">
              <h3>{t('names')}</h3>
              <div className="kp-table-wrap">
                <table className="kp-table">
                  <thead>
                    <tr>
                      <th aria-label="#" />
                      {roster.columns.map((c) => (
                        <th key={c}>{c}</th>
                      ))}
                      <th>{t('stitches')}</th>
                      <th>{t('time')}</th>
                      <th aria-label={t('remove')} />
                    </tr>
                  </thead>
                  <tbody>
                    {roster.rows.map((r, ri) => {
                      const s = statsText(session.cachedStats(ri));
                      return (
                        <tr key={ri} className={ri === current ? 'selected' : undefined} onClick={() => setRow(ri)}>
                          <td className="kp-num">{ri + 1}</td>
                          {roster.columns.map((c, ci) => (
                            <td key={c}>
                              <input
                                value={r[ci] ?? ''}
                                placeholder={fields.find((f) => f.column.toLowerCase() === c.toLowerCase())?.text ?? ''}
                                onFocus={() => setRow(ri)}
                                onChange={(e) => changeRoster(setCell(roster, ri, ci, e.target.value))}
                                data-cell={`${ri}:${ci}`}
                                onKeyDown={(e) => {
                                  if (e.key !== 'Enter') return;
                                  if (ri === rowCount - 1) changeRoster(addRow(roster));
                                  setRow(ri + 1);
                                  focusCell.current = `${ri + 1}:${ci}`;
                                }}
                                aria-label={`${c} ${ri + 1}`}
                              />
                            </td>
                          ))}
                          <td className="kp-num">{s.stitches}</td>
                          <td className="kp-num" title={s.note || undefined}>
                            {s.note ? <span className="kp-warn">⚠ {s.time}</span> : s.time}
                          </td>
                          <td>
                            <button
                              type="button"
                              className="k-btn ghost kp-remove"
                              aria-label={t('remove')}
                              onClick={(e) => {
                                e.stopPropagation();
                                changeRoster(removeRow(roster, ri));
                                setRow(Math.max(0, Math.min(current, rowCount - 2)));
                              }}
                            >
                              ×
                            </button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                  {rowCount > 1 && (
                    <tfoot>
                      <tr>
                        <td />
                        <td colSpan={roster.columns.length}>{t('total')}</td>
                        <td className="kp-num">{totals.complete ? totals.stitches.toLocaleString(lang) : '…'}</td>
                        <td className="kp-num">{totals.complete ? formatDuration(totals.seconds, lang) : '…'}</td>
                        <td />
                      </tr>
                    </tfoot>
                  )}
                </table>
              </div>
              {rowCount === 0 && <p className="kp-muted">{t('emptyList')}</p>}
              <div className="kp-row-actions">
                <button
                  type="button"
                  className="k-btn"
                  onClick={() => {
                    changeRoster(addRow(roster));
                    setRow(rowCount);
                  }}
                >
                  {t('addRow')}
                </button>
                <button type="button" className="k-btn" onClick={() => csvInput.current?.click()}>
                  {t('importCsv')}
                </button>
                <input ref={csvInput} type="file" accept=".csv,.txt,.tsv,text/csv,text/plain" hidden onChange={(e) => void importCsv(e)} />
              </div>
              <details className="kp-paste">
                <summary>{t('paste')}</summary>
                <textarea value={paste} placeholder={t('pastePlaceholder')} rows={4} onChange={(e) => setPaste(e.target.value)} />
                <button
                  type="button"
                  className="k-btn"
                  disabled={!paste.trim()}
                  onClick={() => {
                    if (addPasted(paste)) setPaste('');
                  }}
                >
                  {t('pasteAdd')}
                </button>
              </details>
            </div>
          )}

          {fields.length > 0 && (
            <div className="kp-card kp-export">
              <h3>{t('export')}</h3>
              <label>
                {t('format')}
                <select value={format} onChange={(e) => setFormat(e.target.value as Format)}>
                  {formats.map((f) => (
                    <option key={f} value={f}>
                      {FORMATS.find((x) => x.id === f)?.name ?? f.toUpperCase()}
                    </option>
                  ))}
                </select>
              </label>
              <label className="kp-radio">
                <input type="radio" name="kp-mode" checked={!combined} onChange={() => setCombined(false)} />
                {t('perName')}
              </label>
              <label className="kp-radio">
                <input type="radio" name="kp-mode" checked={combined} onChange={() => setCombined(true)} />
                {t('combined')}
              </label>
              <button type="button" className="k-btn primary" disabled={busy || !roster.rows.some((r) => r.some((c) => c.trim()))} onClick={() => void doExport()}>
                {busy ? t('exporting') : t('download')}
              </button>
            </div>
          )}
          {notice && <p className={`kp-notice ${notice.kind}`}>{notice.text}</p>}
          {rowCount > 0 && fields.length > 0 && (
            <p className="kp-muted kp-small">
              {fields.map((f) => `${f.column}: ${cellText(roster, current, f.column, f.text)}`).join(' · ')}
            </p>
          )}
        </section>
      </main>
    </div>
  );
}

/** The planned stitches of the shown name on the fabric colour (flat rendering). */
function PatternView({ pattern, fabric }: { pattern: PatternData | null; fabric: string }) {
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const renderer = useRef<KasnakStitchRenderer | null>(null);

  const draw = useCallback(() => {
    const c = canvas.current;
    const r = renderer.current;
    if (!c || !r) return;
    const w = c.clientWidth || 600;
    const h = c.clientHeight || 400;
    r.resize(w, h, window.devicePixelRatio || 1);
    r.setOptions({ background: fabric, showJumps: false, mode: 'flat' });
    if (pattern) {
      r.setPattern(pattern.buffer, pattern.threads.map((t) => t.color));
      r.setView(fitView(patternBounds(pattern.buffer), w, h, 32));
    }
    r.render();
  }, [pattern, fabric]);

  useEffect(() => {
    if (!canvas.current) return;
    renderer.current = createStitchRenderer(canvas.current);
    return () => {
      renderer.current?.dispose();
      renderer.current = null;
    };
  }, []);

  useEffect(() => {
    draw();
    const c = canvas.current;
    if (!c || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => draw());
    ro.observe(c);
    return () => ro.disconnect();
  }, [draw]);

  return <canvas ref={canvas} className="kp-canvas" />;
}
