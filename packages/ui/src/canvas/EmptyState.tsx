// Shown on an empty design: the three easiest ways to start.

import { useTranslation } from 'react-i18next';
import { ExternalLink, FolderOpen, ImagePlus, ImageUp, Square, Type, LayoutTemplate } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { openAutoDigitize } from '../components/panels/AutoDigitizePanel'; // ui-fn (arrange/digitize)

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
        <button type="button" className="k-empty-card" onClick={() => void c.addTextAtCenter()}>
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
          <button type="button" className="k-empty-card" onClick={() => openAutoDigitize(c)}>
            <ImagePlus size={22} aria-hidden />
            <span className="k-empty-card-title">{t('empty.image')}</span>
            <span className="k-empty-card-sub">{t('empty.imageSub')}</span>
          </button>
        ) : c.backdropSupported ? (
          // Web: tracing is the way to turn a picture into embroidery (UX F15).
          <button type="button" className="k-empty-card" onClick={() => void c.addBackdropFile()}>
            <ImageUp size={22} aria-hidden />
            <span className="k-empty-card-title">{t('empty.trace')}</span>
            <span className="k-empty-card-sub">{t('empty.traceSub')}</span>
          </button>
        ) : (
          <button type="button" className="k-empty-card" onClick={() => void c.open()}>
            <FolderOpen size={22} aria-hidden />
            <span className="k-empty-card-title">{t('empty.open')}</span>
            <span className="k-empty-card-sub">{t('empty.openSub')}</span>
          </button>
        )}
      </div>
      <div className="k-empty-links">
      <button type="button" className="k-link-btn" onClick={() => c.openDialog({ kind: 'welcome', startAt: 'templates' })}>
        <LayoutTemplate size={14} aria-hidden /> {t('empty.templates')}
      </button>
      {!c.engine.features.autoDigitize && c.engine.platform === 'web' && (
        <button type="button" className="k-link-btn k-empty-teaser" onClick={() => void c.root.host.openUrl('https://kasnak.org')}>
          <ImagePlus size={14} aria-hidden /> {t('empty.desktopTeaser')} <ExternalLink size={12} aria-hidden />
        </button>
      )}
      </div>
      <p className="k-empty-drop">{t('empty.drop')}</p>
    </div>
  );
}
