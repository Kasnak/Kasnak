// Object panel additions (any object): envelope presets with live preview on hover / focus and
// on-canvas editing (LT-11, AR-21), and "Guide: shown, never stitched" (OS-13).

import { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Pencil, X } from 'lucide-react';
import type { KObject } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { Section, SwitchRow } from '../components/common/controls';
import type { Mutator } from '../components/panels/useObjectEdit';
import { canEnvelope, ENVELOPE_PRESETS, isIdentityEnvelope, presetEnvelope, presetIconPath, roundEnvelope } from './envelope';
import { setEnvelope, toggleGuide } from './commands';

interface EditProps {
  obj: KObject;
  preview: (m: Mutator) => void;
  commit: (m: Mutator, label: string) => void;
  cancel: () => void;
}

/** Preset tiles: hover / focus previews on the canvas, a click applies (one undo step). */
export function EnvelopePresets({ obj, preview, cancel, onChosen }: Pick<EditProps, 'obj' | 'preview' | 'cancel'> & { onChosen?: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const previewing = useRef(false);
  const cur = obj.envelope?.preset ?? (obj.envelope && !isIdentityEnvelope(obj.envelope) ? 'custom' : null);
  const show = (id: string) => {
    const env = presetEnvelope(id);
    if (!env) return;
    previewing.current = true;
    preview((o) => ({ ...o, envelope: roundEnvelope(env) }));
  };
  const stop = () => {
    if (previewing.current) cancel();
    previewing.current = false;
  };
  return (
    <div className="k-lt-env-tiles" role="radiogroup" aria-label={t('lettering.envelope.presets')} onMouseLeave={stop}>
      {ENVELOPE_PRESETS.map((p) => {
        const env = presetEnvelope(p.id)!;
        return (
          <button
            key={p.id}
            type="button"
            role="radio"
            aria-checked={cur === p.id}
            className={`k-lt-env-tile${cur === p.id ? ' on' : ''}`}
            title={t(`lettering.envelope.preset.${p.id}`)}
            onMouseEnter={() => show(p.id)}
            onFocus={() => show(p.id)}
            onBlur={stop}
            onClick={() => {
              previewing.current = false;
              void setEnvelope(c, [obj.id], env).then(() => onChosen?.());
            }}
          >
            <svg viewBox="0 0 40 28" width={40} height={28} aria-hidden>
              <path d={presetIconPath(env)} />
            </svg>
            <span>{t(`lettering.envelope.preset.${p.id}`)}</span>
          </button>
        );
      })}
    </div>
  );
}

export function LetteringObjectExtras({ obj, preview, cancel }: EditProps) {
  const { t } = useTranslation();
  const c = useController();
  const tool = useApp((s) => s.tool);
  const env = obj.envelope && !isIdentityEnvelope(obj.envelope) ? obj.envelope : null;
  return (
    <>
      {canEnvelope(obj) && !obj.locked && (
        <Section
          title={t('lettering.envelope.title')}
          actions={
            env ? (
              <span className="k-lt-env-actions">
                <button type="button" className={`k-btn ghost small${tool === 'envelope' ? ' active' : ''}`} onClick={() => c.setTool(tool === 'envelope' ? 'select' : 'envelope')}>
                  <Pencil size={13} aria-hidden /> {t('lettering.envelope.edit')}
                </button>
                <button type="button" className="k-btn ghost small" onClick={() => void setEnvelope(c, [obj.id], null)}>
                  <X size={13} aria-hidden /> {t('lettering.envelope.remove')}
                </button>
              </span>
            ) : undefined
          }
        >
          <EnvelopePresets obj={obj} preview={preview} cancel={cancel} onChosen={() => c.setTool('envelope')} />
          <p className="k-field-hint">{env ? t('lettering.envelope.editHint') : t('lettering.envelope.hint')}</p>
        </Section>
      )}
      <Section title={t('lettering.guide.title')}>
        <SwitchRow label={t('lettering.guide.label')} hint={t('lettering.guide.hint')} checked={!!obj.guide} onChange={() => void toggleGuide(c)} />
      </Section>
    </>
  );
}
