// Recent exports (OU-14): what was written, when, from which design; "Show in folder" where the
// host can reveal files (desktop). Kept for this user (`ui.exportHistory`, newest first, max 50).

import { useTranslation } from 'react-i18next';
import { FileImage, FileText, FolderOpen, Package, PenTool, Trash2 } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { Modal } from '../components/common/Modal';
import { canReveal, clearHistory, revealExport } from './exports';
import type { ExportKind } from './state';

const ICONS: Record<ExportKind, typeof Package> = { machine: Package, png: FileImage, report: FileText, vector: PenTool };

export function ExportHistoryDialog({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const history = useApp((s) => s.production.history);
  const reveal = canReveal(c);
  const when = (at: string) => {
    const d = new Date(at);
    return Number.isNaN(d.getTime()) ? at : d.toLocaleString(i18n.language, { dateStyle: 'medium', timeStyle: 'short' });
  };
  return (
    <Modal
      open
      onClose={onClose}
      title={t('prod.history.title')}
      description={t('prod.history.description')}
      footer={
        <>
          <button type="button" className="k-btn ghost" disabled={!history.length} onClick={() => clearHistory(c)}>
            <Trash2 size={15} aria-hidden /> {t('prod.history.clear')}
          </button>
          <button type="button" className="k-btn primary" onClick={onClose}>
            {t('common.close')}
          </button>
        </>
      }
    >
      {!history.length ? (
        <p className="k-muted">{t('prod.history.empty')}</p>
      ) : (
        <ul className="k-prod-history">
          {history.map((h) => {
            const Icon = ICONS[h.kind];
            return (
              <li key={h.id} className="k-prod-history-row">
                <Icon size={18} aria-hidden />
                <div className="k-prod-history-main">
                  <span className="k-prod-history-name">{h.name}</span>
                  <span className="k-muted">
                    {h.design ? `${h.design} · ` : ''}
                    {when(h.at)}
                  </span>
                  {h.path && <span className="k-prod-history-path" title={h.path}>{h.path}</span>}
                </div>
                {reveal && h.path && (
                  <button type="button" className="k-btn ghost small" onClick={() => void revealExport(c, h.path)}>
                    <FolderOpen size={14} aria-hidden /> {t('prod.history.reveal')}
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {!reveal && history.length > 0 && <p className="k-field-hint">{t('prod.history.webHint')}</p>}
    </Modal>
  );
}
