// Lettering sections of the text panel (TextSection): size range (LT-15), layout (LT-19 vertical,
// LT-14 letter order), letters (LT-10), effects (LT-17 border, shadow, alternating colours),
// personalisation (LT-22) and convert to objects (LT-18). Smart defaults first; effects behind a
// disclosure. Every change previews live where it has a value and commits one undo step.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CaseSensitive, Plus, RotateCcw, Unlink, UsersRound, X } from 'lucide-react';
import type { BorderStitch, KObject, LetterOrder, TextBorder, TextShadow, TextSpec } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { Disclosure, FieldRow, NumberField, Segmented, SwitchRow } from '../components/common/controls';
import type { Mutator } from '../components/panels/useObjectEdit';
import { formatNum } from '../lib/format';
import { viewPalette } from '../production/colorways';
import { convertTextToObjects, resetLetters, setPlaceholder, withSpec } from './commands';
import { fontName, isSmallFont, SMALL_FONT, sizeStatus, useFontInfo } from './fonts';
import { textScripts, useScriptFont } from './scripts';
import { ThreadSwatches } from './controls';
import { placeholders } from './roster';
// ui-fn (hooping/roster/font): the name list opens in the function panel
import { openRosterPanel } from './functions';

interface EditProps {
  obj: KObject;
  preview: (m: Mutator) => void;
  commit: (m: Mutator, label: string) => void;
  cancel: () => void;
}

const DEFAULT_BORDER: TextBorder = { stitch: 'satin', width: 1.5, offset: 1, thread: null };
const DEFAULT_SHADOW: TextShadow = { offset: { x: 0.8, y: 0.8 }, stitch: 'fill', thread: null };

/** Spec patch helper: undefined / null values remove the field (older files stay tidy). */
export function patchSpec(patch: Partial<TextSpec>): Mutator {
  return withSpec((s) => {
    const n = { ...s, ...patch } as TextSpec & Record<string, unknown>;
    for (const [k, v] of Object.entries(patch)) if (v === undefined || v === null || (Array.isArray(v) && !v.length) || v === false) delete n[k];
    return n;
  });
}

/** LT-15: the font's recommended size range beside the height, with a one-click fix. */
export function SizeRange({ obj, commit }: Pick<EditProps, 'obj' | 'commit'>) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  const info = useFontInfo(c, spec?.font ?? null);
  const smallInfo = useFontInfo(c, SMALL_FONT);
  if (!spec || !info || !(info.max_height_mm > 0)) return null;
  const st = sizeStatus(spec.height_mm, info);
  const min = formatNum(info.min_height_mm, i18n.language);
  const max = formatNum(info.max_height_mm, i18n.language);
  if (st === 'ok') return <p className="k-field-hint k-lt-range">{t('lettering.size.good', { min, max })}</p>;
  const target = st === 'small' ? info.min_height_mm : info.max_height_mm;
  // Below the font's range: the small-text font, when it covers this height (Zigzag head-to-head)
  // and the letters (it has none of the Chinese, Japanese and Korean ones)
  const small = st === 'small' && !isSmallFont(spec.font) && sizeStatus(spec.height_mm, smallInfo) === 'ok' && !textScripts(spec.text).size;
  return (
    <p className="k-banner warning k-lt-range" role="note">
      {t(st === 'small' ? 'lettering.size.tooSmall' : 'lettering.size.tooLarge', { min, max })}{' '}
      {small && (
        <>
          <button type="button" className="k-link-btn" onClick={() => commit(patchSpec({ font: SMALL_FONT }), cmdLabel('cmd.text'))}>
            {t('lettering.size.useSmall')}
          </button>{' '}
        </>
      )}
      <button type="button" className="k-link-btn" onClick={() => commit(patchSpec({ height_mm: target }), cmdLabel('cmd.text'))}>
        {t('lettering.size.use', { value: formatNum(target, i18n.language) })}
      </button>
    </p>
  );
}

/** Characters of the text the font lacks (sewn as empty boxes), with a font that has them. */
export function MissingChars({ obj, commit }: Pick<EditProps, 'obj' | 'commit'>) {
  const { t } = useTranslation();
  const c = useController();
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  const info = useFontInfo(c, spec?.font ?? null);
  const font = useScriptFont(c, spec?.text ?? '');
  if (!spec || !info?.chars?.length) return null;
  const known = new Set(info.chars);
  // Letters only: signs and accents may be built from others.
  const missing = [...new Set(spec.text)].filter((ch) => /\p{L}/u.test(ch) && !known.has(ch) && !known.has(ch.normalize('NFC')));
  if (!missing.length) return null;
  const other = font && JSON.stringify(font) !== JSON.stringify(spec.font) ? font : null;
  return (
    <p className="k-banner warning k-lt-range" role="note">
      {t('lettering.missing.text', { chars: missing.slice(0, 8).join(' ') + (missing.length > 8 ? ' …' : '') })}{' '}
      {other && (
        <button type="button" className="k-link-btn" onClick={() => commit(patchSpec({ font: other }), cmdLabel('lettering.cmd.font'))}>
          {t('lettering.missing.use', { font: fontName(other) })}
        </button>
      )}
    </p>
  );
}

/** LT-19 vertical, LT-14 letter order. */
export function LayoutRows({ obj, commit }: Pick<EditProps, 'obj' | 'commit'>) {
  const { t } = useTranslation();
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  if (!spec) return null;
  return (
    <>
      <SwitchRow label={t('lettering.layout.vertical')} hint={spec.vertical ? t('lettering.layout.verticalHint') : undefined} checked={!!spec.vertical} onChange={(v) => commit(patchSpec({ vertical: v }), cmdLabel('lettering.cmd.vertical'))} />
      <FieldRow label={t('lettering.layout.order')} stacked>
        <Segmented<LetterOrder>
          ariaLabel={t('lettering.layout.order')}
          value={spec.letter_order ?? 'auto'}
          options={(['auto', 'left_to_right', 'centre_out'] as const).map((v) => ({ value: v, label: t(`lettering.layout.orders.${v}`), description: t(`lettering.layout.orderHints.${v}`) }))}
          onChange={(v) => commit(patchSpec({ letter_order: v === 'auto' ? undefined : v }), cmdLabel('lettering.cmd.letterOrder'))}
        />
      </FieldRow>
    </>
  );
}

/** LT-10: letters adjusted on the canvas. */
export function LettersRow({ obj }: Pick<EditProps, 'obj'>) {
  const { t } = useTranslation();
  const c = useController();
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  if (!spec) return null;
  const n = spec.glyph_overrides?.length ?? 0;
  return (
    <div className="k-field k-lt-letters">
      <div className="k-field-row">
        <button type="button" className="k-btn small" onClick={() => c.setTool('letters')} disabled={obj.locked} title={t('lettering.letters.adjustHint')}>
          <CaseSensitive size={14} aria-hidden /> {t('lettering.actions.adjustLetters')}
        </button>
        {n > 0 && (
          <button type="button" className="k-btn ghost small" onClick={() => void resetLetters(c, obj.id, null)}>
            <RotateCcw size={14} aria-hidden /> {t('lettering.letters.resetAll')}
          </button>
        )}
      </div>
      <div className="k-field-hint">{n > 0 ? t('lettering.letters.adjusted', { count: n }) : t('lettering.letters.adjustHint')}</div>
    </div>
  );
}

/** LT-17: border, shadow, alternating colours. */
export function EffectsDisclosure({ obj, preview, commit, cancel }: EditProps) {
  const { t } = useTranslation();
  const palette = useApp(viewPalette);
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  if (!spec) return null;
  const border = spec.border ?? null;
  const shadow = spec.shadow ?? null;
  const alt = spec.alternate_threads ?? [];
  const on = [border, shadow, alt.length ? alt : null].filter(Boolean).length;
  const setBorder = (b: Partial<TextBorder>): Mutator => patchSpec({ border: { ...(border ?? DEFAULT_BORDER), ...b } });
  const setShadow = (s: Partial<TextShadow>): Mutator => patchSpec({ shadow: { ...(shadow ?? DEFAULT_SHADOW), ...s } });
  const L = cmdLabel('lettering.cmd.effects');
  return (
    <Disclosure title={on ? t('lettering.effects.titleOn', { count: on }) : t('lettering.effects.title')} defaultOpen={on > 0}>
      <SwitchRow label={t('lettering.effects.border')} hint={t('lettering.effects.borderHint')} checked={!!border} onChange={(v) => commit(v ? patchSpec({ border: DEFAULT_BORDER }) : patchSpec({ border: undefined }), L)} />
      {border && (
        <div className="k-lt-sub">
          <FieldRow label={t('lettering.effects.stitch')}>
            <Segmented<BorderStitch>
              ariaLabel={t('lettering.effects.borderStitch')}
              value={border.stitch}
              options={(['run', 'bean', 'satin'] as const).map((v) => ({ value: v, label: t(`lettering.effects.stitches.${v}`) }))}
              onChange={(v) => commit(setBorder({ stitch: v }), L)}
            />
          </FieldRow>
          {border.stitch === 'satin' && (
            <NumberField label={t('lettering.effects.width')} value={border.width} min={0.5} max={6} step={0.1} decimals={1} unit={t('units.mm')} slider onPreview={(v) => preview(setBorder({ width: v }))} onCommit={(v) => commit(setBorder({ width: v }), L)} onCancel={cancel} />
          )}
          <NumberField label={t('lettering.effects.offset')} hint={t('lettering.effects.offsetHint')} value={border.offset} min={0} max={8} step={0.1} decimals={1} unit={t('units.mm')} slider onPreview={(v) => preview(setBorder({ offset: v }))} onCommit={(v) => commit(setBorder({ offset: v }), L)} onCancel={cancel} />
          <FieldRow label={t('lettering.effects.thread')} stacked>
            <ThreadSwatches value={border.thread} label={t('lettering.effects.borderThread')} noneLabel={t('lettering.effects.sameThread')} onChange={(v) => commit(setBorder({ thread: v }), L)} />
          </FieldRow>
        </div>
      )}
      <SwitchRow label={t('lettering.effects.shadow')} hint={t('lettering.effects.shadowHint')} checked={!!shadow} onChange={(v) => commit(v ? patchSpec({ shadow: DEFAULT_SHADOW }) : patchSpec({ shadow: undefined }), L)} />
      {shadow && (
        <div className="k-lt-sub">
          <FieldRow label={t('lettering.effects.stitch')}>
            <Segmented<'fill' | 'run'>
              ariaLabel={t('lettering.effects.shadowStitch')}
              value={shadow.stitch}
              options={(['fill', 'run'] as const).map((v) => ({ value: v, label: t(`lettering.effects.shadowStitches.${v}`) }))}
              onChange={(v) => commit(setShadow({ stitch: v }), L)}
            />
          </FieldRow>
          <NumberField label={t('lettering.effects.shadowX')} value={shadow.offset.x} min={-5} max={5} step={0.1} decimals={1} unit={t('units.mm')} onPreview={(v) => preview(setShadow({ offset: { ...shadow.offset, x: v } }))} onCommit={(v) => commit(setShadow({ offset: { ...shadow.offset, x: v } }), L)} onCancel={cancel} />
          <NumberField label={t('lettering.effects.shadowY')} value={shadow.offset.y} min={-5} max={5} step={0.1} decimals={1} unit={t('units.mm')} onPreview={(v) => preview(setShadow({ offset: { ...shadow.offset, y: v } }))} onCommit={(v) => commit(setShadow({ offset: { ...shadow.offset, y: v } }), L)} onCancel={cancel} />
          <div className="k-field-hint">{t('lettering.effects.shadowDrag')}</div>
          <FieldRow label={t('lettering.effects.thread')} stacked>
            <ThreadSwatches value={shadow.thread} label={t('lettering.effects.shadowThread')} noneLabel={t('lettering.effects.sameThread')} onChange={(v) => commit(setShadow({ thread: v }), L)} />
          </FieldRow>
        </div>
      )}
      <SwitchRow
        label={t('lettering.effects.alternate')}
        hint={t('lettering.effects.alternateHint')}
        checked={alt.length > 0}
        onChange={(v) => {
          const second = palette.length > 1 ? (obj.thread + 1) % palette.length : obj.thread;
          commit(patchSpec({ alternate_threads: v ? [obj.thread, second] : undefined }), L);
        }}
      />
      {alt.length > 0 && (
        <div className="k-lt-sub k-lt-alt" role="list" aria-label={t('lettering.effects.alternateList')}>
          {alt.map((th, i) => (
            <span key={i} className="k-lt-alt-item" role="listitem">
              <span className="k-lt-alt-n">{i + 1}</span>
              <ThreadSwatches value={th} label={t('lettering.effects.alternateN', { n: i + 1 })} onChange={(v) => v !== null && commit(patchSpec({ alternate_threads: alt.map((x, j) => (j === i ? v : x)) }), L)} />
              {alt.length > 2 && (
                <button type="button" className="k-icon-btn small" aria-label={t('lettering.effects.removeColour', { n: i + 1 })} title={t('lettering.effects.removeColour', { n: i + 1 })} onClick={() => commit(patchSpec({ alternate_threads: alt.filter((_, j) => j !== i) }), L)}>
                  <X size={13} aria-hidden />
                </button>
              )}
            </span>
          ))}
          {alt.length < 8 && (
            <button type="button" className="k-btn ghost small" onClick={() => commit(patchSpec({ alternate_threads: [...alt, (alt[alt.length - 1] + 1) % Math.max(1, palette.length)] }), L)}>
              <Plus size={13} aria-hidden /> {t('lettering.effects.addColour')}
            </button>
          )}
        </div>
      )}
    </Disclosure>
  );
}

/** LT-22: this text as a personalisation field. */
export function PersonalisationRows({ obj }: Pick<EditProps, 'obj'>) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  const [col, setCol] = useState(spec?.placeholder ?? '');
  useEffect(() => setCol(spec?.placeholder ?? ''), [spec?.placeholder]);
  if (!spec) return null;
  const on = !!spec.placeholder;
  const others = placeholders(design).filter((p) => p.id !== obj.id).length;
  const rows = design?.roster?.rows.length ?? 0;
  const defaultName = t('lettering.roster.defaultColumn');
  return (
    <div className="k-lt-person">
      <SwitchRow label={t('lettering.person.field')} hint={on ? t('lettering.person.fieldOn', { rows }) : t('lettering.person.fieldHint')} checked={on} onChange={(v) => void setPlaceholder(c, obj.id, v ? spec.placeholder || (others ? `${defaultName} ${others + 1}` : defaultName) : null)} />
      {on && (
        <>
          <FieldRow label={t('lettering.person.column')}>
            <input
              className="k-input slim"
              aria-label={t('lettering.person.column')}
              value={col}
              onChange={(e) => setCol(e.target.value)}
              onBlur={() => col.trim() && col.trim() !== spec.placeholder && void setPlaceholder(c, obj.id, col)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                if (e.key === 'Escape') setCol(spec.placeholder ?? '');
              }}
            />
          </FieldRow>
          <button type="button" className="k-btn small" onClick={() => openRosterPanel(c)}>
            <UsersRound size={14} aria-hidden /> {t('lettering.actions.roster')}
          </button>
        </>
      )}
    </div>
  );
}

/** LT-18: convert to objects. */
export function ConvertRow({ obj }: Pick<EditProps, 'obj'>) {
  const { t } = useTranslation();
  const c = useController();
  if (typeof c.engine.textToObjects !== 'function') return null;
  return (
    <div className="k-field">
      <button type="button" className="k-btn ghost small" disabled={obj.locked} title={t('lettering.convert.hint')} onClick={() => void convertTextToObjects(c)}>
        <Unlink size={14} aria-hidden /> {t('lettering.actions.textToObjects')}
      </button>
    </div>
  );
}
