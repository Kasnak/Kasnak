// Options chip of the Letters (LT-10) and Envelope (LT-11) tools: the selected letters' colour,
// turn and size with Reset / Reset all, or the envelope presets with Remove; Done leaves.

import { useTranslation } from 'react-i18next';
import { Check, RotateCcw, X } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { NumberInput } from '../components/common/NumberInput';
import { useObjectEdit } from '../components/panels/useObjectEdit';
import { resetLetters, setEnvelope, singleObject, singleText, withSpec } from './commands';
import { letters, overrideOf, withOverrides } from './glyphs';
import { ThreadSwatches } from './controls';
import { EnvelopePresets } from './ObjectExtras';
import { canEnvelope, isIdentityEnvelope } from './envelope';

export function LettersChip() {
  const { t } = useTranslation();
  const c = useController();
  const obj = useApp(singleText);
  const sel = useApp((s) => s.lettering.letterSel);
  const { preview, commit, cancel } = useObjectEdit(obj ? [obj.id] : []);
  if (!obj || obj.shape.type !== 'text') return null;
  const spec = obj.shape;
  const indices = sel && sel.id === obj.id ? sel.indices : [];
  const refs = letters(spec.text);
  const first = indices.length ? overrideOf(spec, indices[0]) : null;
  const same = <K extends 'rotation_deg' | 'scale' | 'thread'>(k: K) => (first && indices.every((i) => overrideOf(spec, i)[k] === first[k]) ? first[k] : null);
  const apply = (p: { rotation_deg?: number; scale?: number; thread?: number | null }) => withSpec((s) => withOverrides(s, indices, () => p));
  const name = indices.length === 1 ? t('lettering.letters.one', { char: refs[indices[0]]?.ch ?? '?', n: indices[0] + 1, total: refs.length }) : indices.length ? t('lettering.letters.many', { count: indices.length }) : t('lettering.letters.none');
  return (
    <div className="k-lt-chip" role="group" aria-label={t('lettering.letters.chip')}>
      <span className="k-lt-chip-name">{name}</span>
      {indices.length > 0 && (
        <>
          <ThreadSwatches value={same('thread')} label={t('lettering.letters.colour')} noneLabel={t('lettering.letters.textColour')} onChange={(v) => commit(apply({ thread: v }), cmdLabel('lettering.cmd.letterColour'))} />
          <label className="k-inline-field" title={t('lettering.letters.turn')}>
            ⟳
            <NumberInput value={same('rotation_deg') ?? 0} min={-180} max={180} step={1} decimals={0} unit="°" ariaLabel={t('lettering.letters.turn')} onPreview={(v) => preview(apply({ rotation_deg: v }))} onCommit={(v) => commit(apply({ rotation_deg: v }), cmdLabel('lettering.cmd.rotateLetter'))} onCancel={cancel} />
          </label>
          <label className="k-inline-field" title={t('lettering.letters.size')}>
            ⤢
            <NumberInput value={Math.round((same('scale') ?? 1) * 100)} min={20} max={500} step={5} decimals={0} unit="%" ariaLabel={t('lettering.letters.size')} onPreview={(v) => preview(apply({ scale: v / 100 }))} onCommit={(v) => commit(apply({ scale: v / 100 }), cmdLabel('lettering.cmd.scaleLetter'))} onCancel={cancel} />
          </label>
          <button type="button" className="k-btn ghost small" onClick={() => void resetLetters(c, obj.id, indices)}>
            <RotateCcw size={13} aria-hidden /> {t('lettering.letters.reset')}
          </button>
        </>
      )}
      {!!spec.glyph_overrides?.length && (
        <button type="button" className="k-btn ghost small" onClick={() => void resetLetters(c, obj.id, null)}>
          {t('lettering.letters.resetAll')}
        </button>
      )}
      <button type="button" className="k-btn small" onClick={() => c.setTool('select')}>
        <Check size={13} aria-hidden /> {t('lettering.letters.done')}
      </button>
    </div>
  );
}

export function EnvelopeChip() {
  const { t } = useTranslation();
  const c = useController();
  const obj = useApp(singleObject);
  const { preview, cancel } = useObjectEdit(obj ? [obj.id] : []);
  if (!obj || !canEnvelope(obj)) return null;
  const has = !!obj.envelope && !isIdentityEnvelope(obj.envelope);
  return (
    <div className="k-lt-chip" role="group" aria-label={t('lettering.envelope.title')}>
      <EnvelopePresets obj={obj} preview={preview} cancel={cancel} />
      {has && (
        <button type="button" className="k-btn ghost small" onClick={() => void setEnvelope(c, [obj.id], null)}>
          <X size={13} aria-hidden /> {t('lettering.envelope.remove')}
        </button>
      )}
      <button type="button" className="k-btn small" onClick={() => c.setTool('select')}>
        <Check size={13} aria-hidden /> {t('lettering.letters.done')}
      </button>
    </div>
  );
}
