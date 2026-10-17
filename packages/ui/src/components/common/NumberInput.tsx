// Numeric input with live preview and a single commit (Enter / blur / idle after arrow keys).
// Accepts both "." and "," as decimal separator (Turkish uses a comma).

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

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
  const s = text.trim().replace(/\s/g, '').replace(',', '.');
  if (s === '' || s === '-' || s === '.') return null;
  const v = Number(s);
  return Number.isFinite(v) ? v : null;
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
  onPreview,
  onCommit,
  onCancel,
}: NumberInputProps) {
  const { i18n } = useTranslation();
  const fmt = (v: number) =>
    new Intl.NumberFormat(i18n.language, { maximumFractionDigits: decimals, useGrouping: false }).format(v);
  const [text, setText] = useState(fmt(value));
  const editing = useRef(false);
  const dirty = useRef(false);
  const pending = useRef<number | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (!editing.current) setText(fmt(value));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value, i18n.language]);

  useEffect(() => () => {
    if (timer.current) clearTimeout(timer.current);
  }, []);

  const commit = (v: number | null) => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    pending.current = null;
    if (v === null) {
      setText(fmt(value));
      dirty.current = false;
      onCancel?.();
      return;
    }
    const c = clampStep(v, min, max, decimals);
    setText(fmt(c));
    // `value` may already show a live preview, so commit whenever the user changed something.
    if (dirty.current) onCommit(c);
    else onCancel?.();
    dirty.current = false;
  };

  const nudge = (dir: number, big: boolean) => {
    const base = pending.current ?? parseNumber(text) ?? value;
    const v = clampStep(base + dir * step * (big ? 10 : 1), min, max, decimals);
    pending.current = v;
    dirty.current = true;
    setText(fmt(v));
    onPreview?.(v);
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => commit(pending.current), 700);
  };

  return (
    <span className={`k-number${disabled ? ' disabled' : ''}`}>
      <input
        id={id}
        type="text"
        inputMode="decimal"
        aria-label={ariaLabel}
        role="spinbutton"
        aria-valuenow={value}
        aria-valuemin={min}
        aria-valuemax={max}
        disabled={disabled}
        value={text}
        onFocus={(e) => {
          editing.current = true;
          e.currentTarget.select();
        }}
        onBlur={() => {
          editing.current = false;
          commit(pending.current ?? parseNumber(text));
        }}
        onChange={(e) => {
          setText(e.target.value);
          dirty.current = true;
          const v = parseNumber(e.target.value);
          if (v !== null && (min === undefined || v >= min) && (max === undefined || v <= max)) onPreview?.(v);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            commit(pending.current ?? parseNumber(text));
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
      {unit && <span className="k-number-unit">{unit}</span>}
    </span>
  );
}
