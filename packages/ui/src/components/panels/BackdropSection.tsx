// Design panel: the tracing image under the design (D-36) — add, opacity, show/hide, lock,
// fit to hoop, remove, and (desktop) click-to-digitize a region.

import { useTranslation } from 'react-i18next';
import { Eye, EyeOff, ImageUp, Lock, LockOpen, Maximize, Pipette, Trash2 } from 'lucide-react';
import { useApp, useAppStore, useController } from '../../app/context';
import { cmdLabel } from '../../app/labels';
import { NumberField, Section } from '../common/controls';

export function BackdropSection() {
  const { t } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const backdrop = useApp((s) => s.design?.backdrop ?? null);
  const live = useApp((s) => s.backdropDrag);
  const image = useApp((s) => s.backdropImage);
  const tool = useApp((s) => s.tool);
  if (!c.backdropSupported) return null;

  if (!backdrop) {
    return (
      <Section title={t('backdrop.title')}>
        <p className="k-field-hint">{t('backdrop.hint')}</p>
        <button type="button" className="k-btn small" onClick={() => void c.addBackdropFile()}>
          <ImageUp size={14} aria-hidden /> {t('backdrop.add')}
        </button>
      </Section>
    );
  }

  const shown = live ?? backdrop;
  const thumb = image && image.asset === backdrop.asset && image.url ? image.url : null;
  return (
    <Section
      title={t('backdrop.title')}
      actions={
        <span className="k-section-actions">
          <button
            type="button"
            className={`k-icon-btn small${backdrop.visible ? '' : ' active'}`}
            aria-pressed={!backdrop.visible}
            aria-label={backdrop.visible ? t('backdrop.hide') : t('backdrop.show')}
            title={backdrop.visible ? t('backdrop.hide') : t('backdrop.show')}
            onClick={() => void c.patchBackdrop({ visible: !backdrop.visible }, cmdLabel('cmd.backdrop'))}
          >
            {backdrop.visible ? <Eye size={15} aria-hidden /> : <EyeOff size={15} aria-hidden />}
          </button>
          <button
            type="button"
            className={`k-icon-btn small${backdrop.locked ? ' active' : ''}`}
            aria-pressed={backdrop.locked}
            aria-label={backdrop.locked ? t('backdrop.unlock') : t('backdrop.lock')}
            title={backdrop.locked ? t('backdrop.unlock') : t('backdrop.lock')}
            onClick={() => {
              void c.patchBackdrop({ locked: !backdrop.locked }, cmdLabel('cmd.backdrop'));
              if (backdrop.locked) c.setTool('select');
            }}
          >
            {backdrop.locked ? <Lock size={15} aria-hidden /> : <LockOpen size={15} aria-hidden />}
          </button>
        </span>
      }
    >
      <div className="k-backdrop-card">
        {thumb ? <img className="k-backdrop-thumb" src={thumb} alt="" /> : <div className="k-backdrop-thumb empty" aria-hidden />}
        <div className="k-backdrop-meta">
          <span>
            {t('backdrop.size', {
              w: Math.round(shown.width * 10) / 10,
              h: Math.round(shown.height * 10) / 10,
            })}
          </span>
          <span className="k-muted">{backdrop.locked ? t('backdrop.lockedHint') : t('backdrop.unlockedHint')}</span>
        </div>
      </div>
      <NumberField
        label={t('backdrop.opacity')}
        value={Math.round(shown.opacity * 100)}
        min={5}
        max={100}
        step={5}
        decimals={0}
        unit="%"
        slider
        onPreview={(v) => store.setState({ backdropDrag: { ...backdrop, opacity: v / 100 } })}
        onCancel={() => store.setState({ backdropDrag: null })}
        onCommit={(v) =>
          void c.patchBackdrop({ opacity: Math.max(0.05, Math.min(1, v / 100)) }, cmdLabel('cmd.backdropOpacity')).then(() => store.setState({ backdropDrag: null }))
        }
      />
      <div className="k-backdrop-actions">
        {c.regionSupported && (
          <button
            type="button"
            className={`k-btn small${tool === 'region' ? ' primary' : ''}`}
            aria-pressed={tool === 'region'}
            disabled={!backdrop.visible}
            title={t('hints.region')}
            onClick={() => c.setTool(tool === 'region' ? 'select' : 'region')}
          >
            <Pipette size={14} aria-hidden /> {t('tools.region')}
          </button>
        )}
        <button type="button" className="k-btn ghost small" onClick={() => void c.fitBackdropToHoop()}>
          <Maximize size={14} aria-hidden /> {t('backdrop.fit')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={() => void c.addBackdropFile()}>
          <ImageUp size={14} aria-hidden /> {t('backdrop.replace')}
        </button>
        <button type="button" className="k-btn ghost small danger" onClick={() => void c.removeBackdrop()}>
          <Trash2 size={14} aria-hidden /> {t('backdrop.remove')}
        </button>
      </div>
    </Section>
  );
}
