// Shown on an empty design: the three easiest ways to start.

import { useTranslation } from 'react-i18next';
import { FolderOpen, ImagePlus, Square, Type, LayoutTemplate } from 'lucide-react';
import { useApp, useController } from '../app/context';

export function EmptyState() {
  const { t } = useTranslation();
  const c = useController();
  // Hidden while a tracing image is shown: the user is about to trace it.
  const empty = useApp((s) => s.ready && (s.design?.objects.length ?? 0) === 0 && !s.design?.backdrop?.visible);
  const tool = useApp((s) => s.tool);
  const dialog = useApp((s) => s.dialog);
  if (!empty || tool !== 'select' || dialog) return null;
  return (
    <div className="k-empty" onPointerDown={(e) => e.stopPropagation()}>
      <h2>{t('empty.title')}</h2>
      <p>{t('empty.subtitle')}</p>
      <div className="k-empty-actions">
        <button type="button" className="k-empty-card" onClick={() => c.setTool('text')}>
          <Type size={22} aria-hidden />
          <span className="k-empty-card-title">{t('empty.text')}</span>
          <span className="k-empty-card-sub">{t('empty.textSub')}</span>
        </button>
        <button type="button" className="k-empty-card" onClick={() => c.setTool('rect')}>
          <Square size={22} aria-hidden />
          <span className="k-empty-card-title">{t('empty.shape')}</span>
          <span className="k-empty-card-sub">{t('empty.shapeSub')}</span>
        </button>
        {c.engine.features.autoDigitize ? (
          <button type="button" className="k-empty-card" onClick={() => c.openDialog({ kind: 'autoDigitize' })}>
            <ImagePlus size={22} aria-hidden />
            <span className="k-empty-card-title">{t('empty.image')}</span>
            <span className="k-empty-card-sub">{t('empty.imageSub')}</span>
          </button>
        ) : (
          <button type="button" className="k-empty-card" onClick={() => void c.open()}>
            <FolderOpen size={22} aria-hidden />
            <span className="k-empty-card-title">{t('empty.open')}</span>
            <span className="k-empty-card-sub">{t('empty.openSub')}</span>
          </button>
        )}
      </div>
      <button type="button" className="k-link-btn" onClick={() => c.openDialog({ kind: 'welcome', startAt: 'templates' })}>
        <LayoutTemplate size={14} aria-hidden /> {t('empty.templates')}
      </button>
      <p className="k-empty-drop">{t('empty.drop')}</p>
    </div>
  );
}
