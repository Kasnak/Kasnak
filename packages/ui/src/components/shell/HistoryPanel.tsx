// History panel (SE-09): every undo step of the active document with its label; click a step to
// go back to it (repeated undo) or forward again (redo). Steps after the current one are greyed
// until a new change removes them.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CircleDot, History, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { displayLabel } from '../../app/labels';
import { jumpHistory, setHistoryOpen } from '../../shell/install';

export function HistoryPanel() {
  const { t } = useTranslation();
  const c = useController();
  const h = useApp((s) => s.history);
  const [busy, setBusy] = useState(false);
  const listRef = useRef<HTMLOListElement>(null);
  const label = (raw: string) => displayLabel(t, raw) || t('shell.history.unnamed');
  const go = async (position: number, toStart = false) => {
    if (busy) return;
    setBusy(true);
    try {
      await jumpHistory(c, position, toStart);
    } finally {
      setBusy(false);
    }
  };
  // Keep the current step in view.
  useEffect(() => {
    listRef.current?.querySelector('[aria-current="step"]')?.scrollIntoView({ block: 'nearest' });
  }, [h]);
  const now = h.past.length;
  return (
    <section className="k-history" aria-label={t('shell.history.title')} aria-busy={busy}>
      <header className="k-history-header">
        <History size={15} aria-hidden />
        <h3>{t('shell.history.title')}</h3>
        <button type="button" className="k-icon-btn small" aria-label={t('shell.history.close')} title={t('shell.history.close')} onClick={() => setHistoryOpen(c, false)}>
          <X size={14} />
        </button>
      </header>
      {now === 0 && h.future.length === 0 && !h.older ? (
        <p className="k-history-empty">{t('shell.history.empty')}</p>
      ) : (
        <ol className="k-history-list" ref={listRef}>
          <li>
            <button
              type="button"
              className={`k-history-step start${now === 0 && !h.older ? ' current' : ''}`}
              aria-current={now === 0 && !h.older ? 'step' : undefined}
              title={t('shell.history.startHint')}
              disabled={busy}
              onClick={() => void go(0, true)}
            >
              <span className="k-history-dot" aria-hidden />
              <span className="k-history-label">{h.older ? `${t('shell.history.start')} · ${t('shell.history.earlier')}` : t('shell.history.start')}</span>
            </button>
          </li>
          {h.past.map((raw, i) => {
            const pos = i + 1;
            const current = pos === now;
            return (
              <li key={`p${i}`}>
                <button
                  type="button"
                  className={`k-history-step${current ? ' current' : ''}`}
                  aria-current={current ? 'step' : undefined}
                  title={t('shell.history.jump', { label: label(raw) })}
                  disabled={busy}
                  onClick={() => void go(pos)}
                >
                  {current ? <CircleDot size={13} className="k-history-here" aria-hidden /> : <span className="k-history-dot" aria-hidden />}
                  <span className="k-history-label">{label(raw)}</span>
                  {current && <span className="k-history-tag">{t('shell.history.current')}</span>}
                </button>
              </li>
            );
          })}
          {h.future.map((raw, i) => {
            const pos = now + i + 1;
            return (
              <li key={`f${i}`}>
                <button type="button" className="k-history-step undone" title={t('shell.history.jump', { label: label(raw) })} disabled={busy} onClick={() => void go(pos)}>
                  <span className="k-history-dot" aria-hidden />
                  <span className="k-history-label">{label(raw)}</span>
                </button>
              </li>
            );
          })}
          {h.newer && (
            <li>
              <span className="k-history-step undone more">{t('shell.history.later')}</span>
            </li>
          )}
        </ol>
      )}
      {h.future.length > 0 && <p className="k-history-hint">{t('shell.history.redoHint')}</p>}
    </section>
  );
}
