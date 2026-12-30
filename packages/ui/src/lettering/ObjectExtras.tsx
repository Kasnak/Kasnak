// Envelope presets with live preview on hover / focus and on-canvas editing (LT-11, AR-21).

import { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import type { KObject } from '@kasnak/engine-api';
import { useController } from '../app/context';
import type { Mutator } from '../components/panels/useObjectEdit';
import { ENVELOPE_PRESETS, isIdentityEnvelope, presetEnvelope, presetIconPath, roundEnvelope } from './envelope';
import { setEnvelope } from './commands';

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
            onPointerEnter={(e) => e.pointerType !== 'touch' && show(p.id)} // on touch the change would swallow the tap (iOS)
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

// ui-fixes (owner report 2026-10-26): the envelope section moved to the function panel
// (EnvelopePanel.tsx, opened from the selection bar) and the guide switch to the properties
// panel header (a toggle button); LetteringObjectExtras is gone.
