// "My templates" in the welcome / new-design flow (LB-11, ui-library K3): the user's saved
// templates next to the three starter templates. A click starts a new design from it (a new tab
// when the current one has work in it); × removes it (Undo in the toast).

import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { BookmarkPlus, X } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { formatNum } from '../lib/format';
import { useLibrary } from './state';
import { loadTemplates, newFromTemplate, removeTemplate } from './templates';

export function TemplateGallery() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const templates = useLibrary((s) => s.templates);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  useEffect(() => {
    void loadTemplates(c);
  }, [c]);
  if (!templates.length && !hasObjects) return null;
  return (
    <section className="k-lib-gallery" aria-label={t('library.templates.mine')}>
      <h4 className="k-welcome-h">{t('library.templates.mine')}</h4>
      {templates.length === 0 ? (
        <p className="k-muted">{t('library.templates.none')}</p>
      ) : (
        <div className="k-template-grid">
          {templates.map((tpl) => (
            <div key={tpl.id} className="k-lib-tpl">
              <button type="button" className="k-template-card" onClick={() => void newFromTemplate(c, tpl)}>
                <span className="k-lib-tpl-pic">{tpl.preview ? <img src={tpl.preview} alt="" /> : null}</span>
                <span className="k-template-title">{tpl.name}</span>
                <span className="k-template-sub">
                  {tpl.width_mm !== null && tpl.height_mm !== null ? `${formatNum(tpl.width_mm, i18n.language, 0)} × ${formatNum(tpl.height_mm, i18n.language, 0)} mm` : ''}
                  {tpl.colors ? ` · ${t('library.colorsCount', { count: tpl.colors })}` : ''}
                </span>
              </button>
              <button type="button" className="k-icon-btn small k-lib-tpl-remove" aria-label={t('library.templates.remove', { name: tpl.name })} title={t('library.templates.remove', { name: tpl.name })} onClick={() => removeTemplate(c, tpl.id)}>
                <X size={13} aria-hidden />
              </button>
            </div>
          ))}
        </div>
      )}
      {hasObjects && (
        <button type="button" className="k-btn ghost small k-lib-tpl-add" onClick={() => c.openDialog({ kind: 'library', dialog: { type: 'template' } })}>
          <BookmarkPlus size={14} aria-hidden /> {t('library.templates.saveCurrent')}
        </button>
      )}
    </section>
  );
}
