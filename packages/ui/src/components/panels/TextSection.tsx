// Lettering properties: text (+ symbols, LT-16), font (picker with previews, LT-02), size (+ the
// font's recommended range, LT-15), alignment, baseline, spacing, layout (vertical LT-19, letter
// order LT-14), glyph stitch, angle, weight, letters (LT-10), effects (LT-17), personalisation
// (LT-22) and convert to objects (LT-18). ui-lettering (K4) owns this file.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AlignCenter, AlignLeft, AlignRight, Bold, Check, Italic } from 'lucide-react';
import type { Baseline, GlyphStitch, KObject, TextAlign, TextSpec } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { coarsePointer } from '../../app/device';
import { FieldRow, NumberField, Section, Segmented, Select } from '../common/controls';
import type { Mutator } from './useObjectEdit';
import { cmdLabel } from '../../app/labels';
import { withAngle } from '../../lib/objects';
import { AngleControl } from './AngleControl';
import { FontPicker } from '../../lettering/FontPicker';
import { CharPicker } from '../../lettering/CharPicker';
import { remapOverrides } from '../../lettering/glyphs';
import { ConvertRow, EffectsDisclosure, LayoutRows, LettersRow, MissingChars, PersonalisationRows, SizeRange } from '../../lettering/TextExtras';
import { GLYPH_STITCH_ICONS } from '../../lettering/controls';
import { fontKey, fontName, isNewText, SMALL_FONT, smallFontForNewText, useFontInfo } from '../../lettering/fonts';
import { followsText, scriptLineSpacing, useScriptFont } from '../../lettering/scripts';
import { formatNum } from '../../lib/format';

/** Lettering stitches in the picker (D-64: 'outline' = hollow letters, both edges run twice). */
const GLYPH_STITCHES: GlyphStitch[] = ['auto', 'satin', 'fill', 'run', 'outline'];

export { prettyFontName } from '../../lettering/fonts';

/** New text, keeping per-letter adjustments on the same letters (LT-10). */
function withText(text: string): Mutator {
  return (o) => {
    if (o.shape.type !== 'text') return o;
    const shape = { ...o.shape, text } as TextSpec & { type: 'text' };
    const g = remapOverrides(o.shape.text, text, o.shape.glyph_overrides);
    if (g) shape.glyph_overrides = g;
    else delete shape.glyph_overrides;
    return { ...o, shape };
  };
}

export function TextSection({
  obj,
  preview,
  commit,
  cancel,
}: {
  obj: KObject;
  preview: (m: Mutator) => void;
  commit: (m: Mutator, label: string) => void;
  cancel: () => void;
}) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const focusField = useApp((s) => s.focusField);
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  const [text, setText] = useState(spec?.text ?? '');
  const hasKeyboard = useApp((s) => s.hasKeyboard);
  const [typing, setTyping] = useState(false);
  const areaRef = useRef<HTMLTextAreaElement>(null);
  const typingTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const fontInfo = useFontInfo(c, spec?.font ?? null);
  const smallInfo = useFontInfo(c, SMALL_FONT);
  /** Last cursor / selection in the text field (symbols are inserted there). */
  const caret = useRef<{ a: number; b: number } | null>(null);

  useEffect(() => {
    if (document.activeElement !== areaRef.current) setText(spec?.text ?? '');
  }, [spec?.text]);

  useEffect(() => {
    if (focusField === 'text' && areaRef.current) {
      areaRef.current.focus();
      areaRef.current.select();
      c.store.setState({ focusField: null });
    }
  }, [focusField, c]);

  // New text typed in Chinese, Japanese, Korean, Arabic, Hebrew, Thai or Hindi gets a font that has those
  // characters. Those characters have more strokes: the text grows to the smallest height the font sews well.
  // Right-to-left text keeps the centre alignment of new text: aligned right at the hoop centre it would
  // reach out of the hoop on the left (D-117).
  const typedFont = useScriptFont(c, text);
  const typedInfo = useFontInfo(c, typedFont);
  useEffect(() => {
    const newFont = !!spec && !!typedFont && fontKey(spec.font) !== fontKey(typedFont);
    if (!spec || !typedFont || typedInfo === undefined || !isNewText(c, obj.id) || !followsText(spec.font) || !newFont) return;
    if (typingTimer.current) clearTimeout(typingTimer.current);
    commit((o) => {
      const n = withText(text)(o);
      if (n.shape.type !== 'text') return n;
      const spacing = scriptLineSpacing(typedFont);
      const lines = spacing && spacing > n.shape.line_spacing ? { line_spacing: spacing } : {};
      return { ...n, shape: { ...n.shape, font: typedFont, height_mm: Math.max(n.shape.height_mm, typedInfo?.min_height_mm ?? 0), ...lines } };
    }, cmdLabel('cmd.text'));
    c.toast('info', t('lettering.missing.switched', { font: fontName(typedFont) }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [typedFont, typedInfo]);

  if (!spec) return null;
  const set = (patch: Partial<TextSpec>): Mutator => (o) => (o.shape.type === 'text' ? { ...o, shape: { ...o.shape, ...patch } } : o);
  const label = cmdLabel('cmd.text');
  const baseline = spec.baseline;
  const radius = baseline.type === 'arc' || baseline.type === 'circle' ? baseline.radius : 40;
  const edit = { obj, preview, commit, cancel };

  const rememberCaret = () => {
    const el = areaRef.current;
    if (el) caret.current = { a: el.selectionStart ?? el.value.length, b: el.selectionEnd ?? el.value.length };
  };

  const commitText = () => {
    if (typingTimer.current) clearTimeout(typingTimer.current);
    if (text !== spec.text) commit(withText(text), label);
    else cancel();
  };

  /** LT-16: put a character at the cursor (one undo step), keep typing there. */
  const insert = (ch: string) => {
    const at = caret.current ?? { a: text.length, b: text.length };
    const next = text.slice(0, at.a) + ch + text.slice(at.b);
    const pos = at.a + ch.length;
    caret.current = { a: pos, b: pos };
    setText(next);
    if (typingTimer.current) clearTimeout(typingTimer.current);
    commit(withText(next), cmdLabel('lettering.cmd.insertChar', { char: ch }));
  };

  return (
    <Section title={t('text.title')}>
      <div className="k-field">
        <div className="k-lt-text-label">
          <label className="k-field-label" htmlFor={`text-${obj.id}`}>
            {t('text.text')}
          </label>
          {typing && coarsePointer() && (
            <button type="button" className="k-btn primary small" onClick={() => areaRef.current?.blur()}>
              <Check size={14} aria-hidden /> {t('decor.tool.done')}
            </button>
          )}
          <CharPicker font={spec.font} onInsert={insert} />
        </div>
        <textarea
          id={`text-${obj.id}`}
          ref={areaRef}
          className="k-textarea"
          dir="auto"
          autoCorrect="off" // a phone must not change a customer's name
          spellCheck={false}
          rows={Math.min(4, Math.max(1, text.split('\n').length))}
          value={text}
          onChange={(e) => {
            const v = e.target.value;
            setText(v);
            rememberCaret();
            if (typingTimer.current) clearTimeout(typingTimer.current);
            typingTimer.current = setTimeout(() => preview(withText(v)), 250);
          }}
          onSelect={rememberCaret}
          onKeyUp={rememberCaret}
          onFocus={() => setTyping(true)}
          onBlur={() => {
            setTyping(false);
            rememberCaret();
            commitText();
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              commitText();
            }
            if (e.key === 'Escape') {
              setText(spec.text);
              cancel();
              (e.target as HTMLTextAreaElement).blur();
            }
          }}
        />
        {hasKeyboard && <div className="k-field-hint">{t('text.textHint')}</div>}
      </div>
      <FieldRow label={t('text.font')} stacked>
        <FontPicker obj={obj} preview={preview} cancel={cancel} />
      </FieldRow>
      <MissingChars obj={obj} commit={commit} />
      {spec.font.source === 'system' && (
        <div className="k-field-row k-font-style">
          <button
            type="button"
            className={`k-icon-btn${spec.font.bold ? ' active' : ''}`}
            aria-pressed={spec.font.bold}
            aria-label={t('text.bold')}
            title={t('text.bold')}
            onClick={() => spec.font.source === 'system' && commit(set({ font: { ...spec.font, bold: !spec.font.bold } }), label)}
          >
            <Bold size={15} />
          </button>
          <button
            type="button"
            className={`k-icon-btn${spec.font.italic ? ' active' : ''}`}
            aria-pressed={spec.font.italic}
            aria-label={t('text.italic')}
            title={t('text.italic')}
            onClick={() => spec.font.source === 'system' && commit(set({ font: { ...spec.font, italic: !spec.font.italic } }), label)}
          >
            <Italic size={15} />
          </button>
        </div>
      )}
      <NumberField
        label={t('text.height')}
        hint={spec.height_mm < 6 ? t('text.smallHint') : undefined}
        value={spec.height_mm}
        min={3}
        max={120}
        step={0.5}
        decimals={1}
        unit={t('units.mm')}
        slider
        onPreview={(v) => preview(set({ height_mm: v }))}
        onCommit={(v) => {
          // New text typed below the default font's range starts in the small-text font.
          const font = smallFontForNewText(c, obj, v, fontInfo, smallInfo);
          commit(set(font ? { height_mm: v, font } : { height_mm: v }), label);
          if (font && fontInfo) c.toast('info', t('lettering.size.switchedSmall', { min: formatNum(fontInfo.min_height_mm, i18n.language) }));
        }}
        onCancel={cancel}
      />
      <SizeRange obj={obj} commit={commit} />
      <FieldRow label={t('text.align')}>
        <Segmented<TextAlign>
          ariaLabel={t('text.align')}
          value={spec.align}
          options={[
            { value: 'left', label: <AlignLeft size={15} />, title: t('text.alignLeft') },
            { value: 'center', label: <AlignCenter size={15} />, title: t('text.alignCenter') },
            { value: 'right', label: <AlignRight size={15} />, title: t('text.alignRight') },
          ]}
          onChange={(v) => commit(set({ align: v }), label)}
        />
      </FieldRow>
      <FieldRow label={t('text.baseline')} stacked>
        <Segmented<'straight' | 'arc' | 'circle'>
          ariaLabel={t('text.baseline')}
          value={baseline.type === 'path' ? 'straight' : baseline.type}
          options={[
            { value: 'straight', label: t('text.straight') },
            { value: 'arc', label: t('text.arc') },
            { value: 'circle', label: t('text.circle') },
          ]}
          onChange={(v) => {
            const b: Baseline = v === 'straight' ? { type: 'straight' } : v === 'arc' ? { type: 'arc', radius, clockwise: true } : { type: 'circle', radius };
            commit(set({ baseline: b }), label);
          }}
        />
      </FieldRow>
      {(baseline.type === 'arc' || baseline.type === 'circle') && (
        <NumberField
          label={t('text.radius')}
          value={radius}
          min={5}
          max={200}
          step={0.5}
          decimals={1}
          unit={t('units.mm')}
          slider
          onPreview={(v) => preview(set({ baseline: { ...baseline, radius: v } as Baseline }))}
          onCommit={(v) => commit(set({ baseline: { ...baseline, radius: v } as Baseline }), label)}
          onCancel={cancel}
        />
      )}
      {baseline.type === 'arc' && (
        <FieldRow label={t('text.arcDirection')}>
          <Segmented<'up' | 'down'>
            ariaLabel={t('text.arcDirection')}
            value={baseline.clockwise ? 'up' : 'down'}
            options={[
              { value: 'up', label: t('text.arcUp') },
              { value: 'down', label: t('text.arcDown') },
            ]}
            onChange={(v) => commit(set({ baseline: { ...baseline, clockwise: v === 'up' } }), label)}
          />
        </FieldRow>
      )}
      <NumberField
        label={t('text.letterSpacing')}
        value={spec.letter_spacing}
        min={-5}
        max={20}
        step={0.1}
        decimals={1}
        unit={t('units.mm')}
        onPreview={(v) => preview(set({ letter_spacing: v }))}
        onCommit={(v) => commit(set({ letter_spacing: v }), label)}
        onCancel={cancel}
      />
      {(spec.text.includes('\n') || spec.vertical) && (
        <NumberField
          label={t('text.lineSpacing')}
          value={spec.line_spacing}
          min={0.6}
          max={3}
          step={0.05}
          decimals={2}
          unit="×"
          onPreview={(v) => preview(set({ line_spacing: v }))}
          onCommit={(v) => commit(set({ line_spacing: v }), label)}
          onCancel={cancel}
        />
      )}
      <LettersRow obj={obj} />
      <FieldRow label={t('text.glyphStitch')}>
        {/* ui-k45 (D-64): "Outline" (hollow letters) and a picture of the chosen stitch */}
        <div className="k-lt-glyph-pick">
          <span className="k-lt-glyph-ico">{GLYPH_STITCH_ICONS[spec.glyph_stitch] ?? null}</span>
          <Select
            ariaLabel={t('text.glyphStitch')}
            value={spec.glyph_stitch}
            options={GLYPH_STITCHES.map((g) => ({ value: g, label: t(`text.glyph.${g}`) }))}
            onChange={(v) => commit(set({ glyph_stitch: v }), label)}
          />
        </div>
      </FieldRow>
      {spec.glyph_stitch === 'outline' && <p className="k-field-hint">{t('text.glyphOutlineHint')}</p>}
      <AngleControl
        angle={spec.angle_deg ?? null}
        allowAuto
        hint={spec.angle_deg == null ? t('angle.autoHintText') : t('angle.handleHint')}
        onPreview={(a) => preview((o) => withAngle(o, a))}
        onCommit={(a) => commit((o) => withAngle(o, a), cmdLabel('cmd.stitchAngle'))}
        onCancel={cancel}
      />
      <NumberField
        label={t('text.weight')}
        hint={t('text.weightHint')}
        value={spec.weight}
        min={0.5}
        max={2}
        step={0.05}
        decimals={2}
        unit="×"
        slider
        onPreview={(v) => preview(set({ weight: v }))}
        onCommit={(v) => commit(set({ weight: v }), label)}
        onCancel={cancel}
      />
      <LayoutRows obj={obj} commit={commit} />
      <EffectsDisclosure {...edit} />
      <PersonalisationRows obj={obj} />
      <ConvertRow obj={obj} />
    </Section>
  );
}
