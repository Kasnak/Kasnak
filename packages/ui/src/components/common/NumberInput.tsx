// Numeric input with live preview and a single commit (Enter / blur / idle after arrow keys).
// Accepts both "." and "," as decimal separator (Turkish uses a comma).
//
// Lengths (CV-07): a field whose unit is millimetres (`unit` = "mm", or `length`) shows and accepts
// the user's unit preference — mm, cm, decimal inches or inch fractions — while every prop and callback
// stays in millimetres (the engine works in mm, D-11). Typed units win ("5mm", "1/2 in").
// Multi-selections pass `mixed` to show an empty field with a "Mixed" placeholder.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { FINE_STEP_MM, formatLength, latinDigits, parseLength, roundLength, stepLength, toUnit, unitSymbol, usesFractions, type LengthUnit } from '../../lib/units';
import { useLengthUnit } from './useLengthUnit';

/** Largest range (mm) of a field that stays in mm when the unit is centimetres (stitch settings). */
const CM_FINE_MAX_MM = 25;

export interface NumberInputProps {
  value: number;
  min?: number;
  max?: number;
  step?: number;
  decimals?: number;
  unit?: string;
  ariaLabel: string;
  disabled?: boolean;
  id?: string;
  /** The value is a length in mm shown in the user's unit. Default: when `unit` is millimetres. */
  length?: boolean;
  /** Several objects with different values: the field is empty and says "Mixed". */
  mixed?: boolean;
  onPreview?: (v: number) => void;
  onCommit: (v: number) => void;
  /** Called when editing is abandoned (Esc) so the caller can drop its preview. */
  onCancel?: () => void;
}

export function clampStep(v: number, min?: number, max?: number, decimals = 2): number {
  let x = v;
  if (min !== undefined) x = Math.max(min, x);
  if (max !== undefined) x = Math.min(max, x);
  const f = 10 ** decimals;
  return Math.round(x * f) / f;
}

export function parseNumber(text: string): number | null {
  const s = latinDigits(text).trim().replace(/\s/g, '').replace(',', '.');
  if (s === '' || s === '-' || s === '.') return null;
  const v = Number(s);
  return Number.isFinite(v) ? v : null;
}

/** Is `unit` the millimetre unit (any language)? */
function isMmUnit(unit: string | undefined, mmText: string): boolean {
  return unit !== undefined && (unit === 'mm' || unit === mmText);
}

export function NumberInput({
  value,
  min,
  max,
  step = 0.1,
  decimals = 2,
  unit,
  ariaLabel,
  disabled,
  id,
  length,
  mixed = false,
  onPreview,
  onCommit,
  onCancel,
}: NumberInputProps) {
  const { t, i18n } = useTranslation();
  const pref = useLengthUnit();
  const isLength = length ?? isMmUnit(unit, t('units.mm'));
  // In centimetres, stitch settings (fine steps or a small range: spacing, length, compensation,
  // satin width) stay in millimetres: "0,04 cm" is no unit an embroiderer reads.
  const cmFine = pref === 'cm' && (step < FINE_STEP_MM - 1e-9 || (max !== undefined && max <= CM_FINE_MAX_MM));
  const lu: LengthUnit = isLength && !cmFine ? pref : 'mm';
  // shown in another unit than the props' millimetres (cm or inches)
  const conv = lu !== 'mm';
  // Fine fields (density, compensation) show decimal inches even in fraction mode.
  const shownUnit: LengthUnit = lu === 'in-frac' && !usesFractions(lu, step) ? 'in' : lu;
  // The iPhone's number pad has no minus and no fraction bar.
  const wholeKeyboard = /iPhone/.test(navigator.userAgent) && (min === undefined || min < 0 || shownUnit === 'in-frac');
  const unitText = conv ? t(`units.${unitSymbol(lu)}`) : unit;
  const locale = i18n.language;

  const fmt = (v: number) =>
    conv
      ? formatLength(v, shownUnit, { locale, decimals, denominator: 64, fractionTolerance: 0.5 * 10 ** -decimals })
      : new Intl.NumberFormat(locale, { maximumFractionDigits: decimals, useGrouping: false }).format(v);
  const parse = (s: string) => (isLength ? parseLength(s, shownUnit) : parseNumber(s));
  const clamp = (v: number) => {
    if (!conv) return clampStep(v, min, max, decimals);
    let x = v;
    if (min !== undefined) x = Math.max(min, x);
    if (max !== undefined) x = Math.min(max, x);
    return roundLength(x, lu, decimals);
  };

  const [text, setText] = useState(mixed ? '' : fmt(value));
  const editing = useRef(false);
  const dirty = useRef(false);
  const pending = useRef<number | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (!editing.current) setText(mixed ? '' : fmt(value));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value, locale, lu, mixed]);

  useEffect(() => () => {
    if (timer.current) clearTimeout(timer.current);
  }, []);

  const commit = (v: number | null) => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    pending.current = null;
    if (v === null) {
      setText(mixed ? '' : fmt(value));
      dirty.current = false;
      onCancel?.();
      return;
    }
    const c = clamp(v);
    setText(fmt(c));
    // `value` may already show a live preview, so commit whenever the user changed something.
    if (dirty.current) onCommit(c);
    else onCancel?.();
    dirty.current = false;
  };

  const nudge = (dir: number, big: boolean) => {
    const base = pending.current ?? parse(text) ?? value;
    const raw = isLength ? stepLength(base, dir, step, shownUnit, big) : base + dir * step * (big ? 10 : 1);
    const v = clamp(raw);
    pending.current = v;
    dirty.current = true;
    setText(fmt(v));
    onPreview?.(v);
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => commit(pending.current), 700);
  };

  const shown = (v: number | undefined) => (v === undefined ? undefined : conv ? Math.round(toUnit(v, lu) * 10000) / 10000 : v);

  return (
    <span className={`k-number${disabled ? ' disabled' : ''}${mixed ? ' mixed' : ''}`}>
      <input
        id={id}
        type="text"
        inputMode={wholeKeyboard ? 'text' : 'decimal'}
        aria-label={ariaLabel}
        role="spinbutton"
        aria-valuenow={mixed ? undefined : shown(value)}
        aria-valuetext={mixed ? t('props.mixed') : unitText ? `${fmt(value)} ${unitText}` : undefined}
        aria-valuemin={shown(min)}
        aria-valuemax={shown(max)}
        placeholder={mixed ? t('props.mixed') : undefined}
        disabled={disabled}
        value={text}
        onFocus={(e) => {
          editing.current = true;
          e.currentTarget.select();
        }}
        onBlur={() => {
          editing.current = false;
          commit(pending.current ?? parse(text));
        }}
        onChange={(e) => {
          setText(e.target.value);
          dirty.current = true;
          const v = parse(e.target.value);
          if (v !== null && (min === undefined || v >= min) && (max === undefined || v <= max)) onPreview?.(v);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            commit(pending.current ?? parse(text));
            (e.target as HTMLInputElement).select();
          } else if (e.key === 'Escape') {
            e.preventDefault();
            e.stopPropagation();
            pending.current = null;
            commit(null);
            (e.target as HTMLInputElement).blur();
          } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
            e.preventDefault();
            nudge(e.key === 'ArrowUp' ? 1 : -1, e.shiftKey);
          }
        }}
      />
      {unitText && <span className="k-number-unit">{unitText}</span>}
    </span>
  );
}
