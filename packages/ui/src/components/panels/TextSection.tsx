// Lettering properties: text, font, size, spacing, alignment, baseline, glyph stitch, weight.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AlignCenter, AlignLeft, AlignRight, Bold, Italic } from 'lucide-react';
import type { Baseline, FontRef, KObject, TextAlign, TextSpec } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { FieldRow, NumberField, Section, Segmented, Select } from '../common/controls';
import type { Mutator } from './useObjectEdit';
import { cmdLabel } from '../../app/labels';
import { withAngle } from '../../lib/objects';
import { AngleControl } from './AngleControl';

export function prettyFontName(name: string): string {
  return name
    .split(/[-_]/)
    .map((w) => (w ? w[0].toUpperCase() + w.slice(1) : w))
    .join(' ');
}

function fontKey(f: FontRef): string {
  switch (f.source) {
    case 'builtin':
      return `b:${f.name}`;
    case 'system':
      return `s:${f.family}`;
    case 'embedded':
      return `e:${f.asset}`;
  }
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
  const { t } = useTranslation();
  const c = useController();
  const fonts = useApp((s) => s.fonts);
  const focusField = useApp((s) => s.focusField);
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  const [text, setText] = useState(spec?.text ?? '');
  const areaRef = useRef<HTMLTextAreaElement>(null);
  const typingTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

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

  if (!spec) return null;
  const set = (patch: Partial<TextSpec>): Mutator => (o) => (o.shape.type === 'text' ? { ...o, shape: { ...o.shape, ...patch } } : o);
  const label = cmdLabel('cmd.text');
  const baseline = spec.baseline;
  const radius = baseline.type === 'arc' || baseline.type === 'circle' ? baseline.radius : 40;

  const fontOptions = [
    ...fonts.builtin.map((f) => ({ value: `b:${f}`, label: prettyFontName(f), group: t('text.builtinFonts') })),
    ...fonts.system.map((f) => ({ value: `s:${f}`, label: f, group: t('text.systemFonts') })),
  ];
  const cur = fontKey(spec.font);
  if (!fontOptions.some((o) => o.value === cur)) {
    fontOptions.unshift({
      value: cur,
      label: spec.font.source === 'builtin' ? prettyFontName(spec.font.name) : spec.font.source === 'system' ? spec.font.family : spec.font.asset,
      group: t('text.currentFont'),
    });
  }

  const commitText = () => {
    if (typingTimer.current) clearTimeout(typingTimer.current);
    if (text !== spec.text) commit(set({ text }), label);
    else cancel();
  };

  return (
    <Section title={t('text.title')}>
      <div className="k-field">
        <label className="k-field-label" htmlFor={`text-${obj.id}`}>
          {t('text.text')}
        </label>
        <textarea
          id={`text-${obj.id}`}
          ref={areaRef}
          className="k-textarea"
          rows={Math.min(4, Math.max(1, text.split('\n').length))}
          value={text}
          onChange={(e) => {
            const v = e.target.value;
            setText(v);
            if (typingTimer.current) clearTimeout(typingTimer.current);
            typingTimer.current = setTimeout(() => preview(set({ text: v })), 250);
          }}
          onBlur={commitText}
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
        <div className="k-field-hint">{t('text.textHint')}</div>
      </div>
      <FieldRow label={t('text.font')}>
        <Select
          ariaLabel={t('text.font')}
          value={cur}
          options={fontOptions}
          onChange={(v) => {
            const font: FontRef = v.startsWith('s:')
              ? { source: 'system', family: v.slice(2), bold: false, italic: false }
              : { source: 'builtin', name: v.slice(2) };
            commit(set({ font }), label);
          }}
        />
      </FieldRow>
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
        onCommit={(v) => commit(set({ height_mm: v }), label)}
        onCancel={cancel}
      />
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
      {spec.text.includes('\n') && (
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
      <FieldRow label={t('text.glyphStitch')}>
        <Select
          ariaLabel={t('text.glyphStitch')}
          value={spec.glyph_stitch}
          options={(['auto', 'satin', 'fill', 'run'] as const).map((g) => ({ value: g, label: t(`text.glyph.${g}`) }))}
          onChange={(v) => commit(set({ glyph_stitch: v }), label)}
        />
      </FieldRow>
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
    </Section>
  );
}
