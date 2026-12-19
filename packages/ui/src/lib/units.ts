// Length units (CV-07). The engine always works in millimetres (D-11); the UI shows and accepts
// lengths in the user's unit: millimetres, centimetres, decimal inches or inch fractions. Pure helpers shared
// by number fields (NumberInput), rulers, the grid, the status bar and on-canvas readouts.
//
//   formatLength(12.7, 'in')            → "0.5"
//   formatLength(12.7, 'in-frac', { withUnit: true }) → "1/2 in"
//   parseLength('1 3/16', 'in-frac')    → 30.1625   (mm)
//   parseLength('5 mm', 'in')           → 5         (an explicit unit always wins)
//
// The preference itself is the store field `lengthUnit` (host setting `ui.units`); React code
// reads it with `useLengthUnit()` from components/common/useLengthUnit.ts.

export type LengthUnit = 'mm' | 'cm' | 'in' | 'in-frac';

export const LENGTH_UNITS: readonly LengthUnit[] = ['mm', 'cm', 'in', 'in-frac'];
export const DEFAULT_LENGTH_UNIT: LengthUnit = 'mm';
/** Host setting key of the preference. */
export const LENGTH_UNIT_SETTING = 'ui.units';
export const MM_PER_INCH = 25.4;
/** Finest inch fraction used anywhere (1/64 in ≈ 0.4 mm). */
export const MAX_DENOMINATOR = 64;
/** Fields whose millimetre step is finer than this show decimal inches even in fraction mode. */
export const FINE_STEP_MM = 0.1;

const NBSP = ' ';

/** A stored value made safe (unknown values → millimetres). */
export function sanitizeLengthUnit(v: unknown): LengthUnit {
  return typeof v === 'string' && (LENGTH_UNITS as readonly string[]).includes(v) ? (v as LengthUnit) : DEFAULT_LENGTH_UNIT;
}

export function isInch(unit: LengthUnit): boolean {
  return unit === 'in' || unit === 'in-frac';
}

/** Millimetres per one display unit. */
function mmPer(unit: LengthUnit): number {
  return isInch(unit) ? MM_PER_INCH : unit === 'cm' ? 10 : 1;
}

/** Millimetres → the display unit's number (mm, cm or inches). */
export function toUnit(mm: number, unit: LengthUnit): number {
  return mm / mmPer(unit);
}

/** A number in the display unit (mm, cm or inches) → millimetres. */
export function fromUnit(value: number, unit: LengthUnit): number {
  return value * mmPer(unit);
}

/** Unit symbol shown next to values: "mm", "cm" or "in" (callers may translate it: `units.<symbol>`). */
export function unitSymbol(unit: LengthUnit): 'mm' | 'cm' | 'in' {
  return unit === 'in-frac' ? 'in' : unit;
}

/** Decimal places for inches given a field's millimetre precision (0 → 2, 1 → 3, 2+ → 4). */
export function inchDecimals(mmDecimals: number): number {
  return Math.min(4, Math.max(2, Math.round(mmDecimals) + 2));
}

/** Does a field with this millimetre step show fractions (fraction mode, not a fine field)? */
export function usesFractions(unit: LengthUnit, stepMm: number = FINE_STEP_MM): boolean {
  return unit === 'in-frac' && stepMm >= FINE_STEP_MM - 1e-9;
}

export interface FormatLengthOptions {
  /** BCP 47 locale for the decimal separator. Default 'en'. */
  locale?: string;
  /** Precision in millimetres (decimal places); centimetres one more, inches `inchDecimals(decimals)`. Default 1. */
  decimals?: number;
  /** Append the unit symbol ("12.5 mm", "1 3/16 in"). Default false. */
  withUnit?: boolean;
  /** Inch fractions: largest denominator (a power of two ≤ 64). Default 16. */
  denominator?: number;
  /**
   * Inch fractions: when the nearest fraction is further than this from the value (mm), show
   * decimal inches instead. Default: always a fraction (rounded to `denominator`).
   */
  fractionTolerance?: number;
  /** Keep trailing zeros ("1.50"). Default false. */
  fixed?: boolean;
}

function gcd(a: number, b: number): number {
  return b === 0 ? a : gcd(b, a % b);
}

/** "1 3/16", "3/16", "2", "-1/2" (no unit). `null` when no fraction within `tolerance` inches. */
export function inchFraction(inches: number, denominator = 16, tolerance = Infinity): string | null {
  const den = Math.max(1, Math.min(MAX_DENOMINATOR, Math.round(denominator)));
  const sign = inches < 0 ? -1 : 1;
  const n = Math.round(Math.abs(inches) * den);
  if (Math.abs(n / den - Math.abs(inches)) > tolerance + 1e-12) return null;
  if (n === 0) return '0';
  const whole = Math.floor(n / den);
  const rem = n % den;
  const g = rem ? gcd(rem, den) : 1;
  const frac = rem ? `${rem / g}/${den / g}` : '';
  const body = whole && frac ? `${whole}${NBSP}${frac}` : whole ? String(whole) : frac;
  return sign < 0 ? `-${body}` : body;
}

/** A length (mm) as text in `unit`. */
export function formatLength(mm: number, unit: LengthUnit, opts: FormatLengthOptions = {}): string {
  const decimals = opts.decimals ?? 1;
  const locale = opts.locale ?? 'en';
  const suffix = opts.withUnit ? `${NBSP}${unitSymbol(unit)}` : '';
  if (!Number.isFinite(mm)) return `–${suffix}`;
  if (unit === 'in-frac') {
    const tol = opts.fractionTolerance === undefined ? Infinity : opts.fractionTolerance / MM_PER_INCH;
    const f = inchFraction(mm / MM_PER_INCH, opts.denominator ?? 16, tol);
    if (f !== null) return f + suffix;
  }
  const value = toUnit(mm, unit);
  const places = isInch(unit) ? inchDecimals(decimals) : Math.max(0, decimals + (unit === 'cm' ? 1 : 0));
  const text = new Intl.NumberFormat(locale, {
    maximumFractionDigits: places,
    minimumFractionDigits: opts.fixed ? places : 0,
    useGrouping: false,
  }).format(value);
  // Intl may print "-0"
  return (text === '-0' ? '0' : text) + suffix;
}

/** Arabic-Indic and Persian digits and the Arabic decimal / group marks → ASCII, so numbers typed on an Arabic keyboard read too (D-116). */
export function latinDigits(text: string): string {
  return text.replace(/[\u0660-\u0669\u06f0-\u06f9]/g, (d) => String(d.charCodeAt(0) & 0xf)).replace(/\u066b/g, '.').replace(/\u066c/g, '');
}

/**
 * A plain number ("1.5", "1,5", "-2", ".5") or a fraction ("3/16", "1 3/16", "1-3/16").
 * `null` when the text is not a number.
 */
export function parseQuantity(text: string): number | null {
  const t = latinDigits(text).trim().replace(/−/g, '-');
  const frac = /^([+-]?)\s*(?:(\d+)(?:\s+|-))?(\d+)\s*\/\s*(\d+)$/.exec(t);
  if (frac) {
    const den = Number(frac[4]);
    if (den === 0) return null;
    const v = (frac[2] ? Number(frac[2]) : 0) + Number(frac[3]) / den;
    return frac[1] === '-' ? -v : v;
  }
  const plain = t.replace(/\s/g, '').replace(',', '.');
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(plain)) return null;
  const v = Number(plain);
  return Number.isFinite(v) ? v : null;
}

/**
 * Text typed into a length field → millimetres (`null` = not a length). Numbers are read in
 * `unit`; an explicit unit wins: "5mm", "0.5 cm", "1/2 in", "1 1/4\"", "2 inç".
 */
export function parseLength(text: string, unit: LengthUnit): number | null {
  let s = latinDigits(text).trim().toLowerCase();
  if (!s) return null;
  let explicit: 'mm' | 'cm' | 'in' | null = null;
  const m = /(mm|cm|inches|inch|inç|in|"|″|”)$/.exec(s);
  if (m) {
    explicit = m[1] === 'mm' ? 'mm' : m[1] === 'cm' ? 'cm' : 'in';
    s = s.slice(0, m.index).trim();
  }
  const v = parseQuantity(s);
  if (v === null) return null;
  if (explicit === 'cm') return v * 10;
  if (explicit === 'mm') return v;
  return explicit === 'in' ? v * MM_PER_INCH : fromUnit(v, unit);
}

/** 1-2-5 series value ≥ x (x > 0). */
function nice125(x: number): number {
  const p = 10 ** Math.floor(Math.log10(x));
  for (const m of [1, 2, 5, 10]) if (m * p >= x - 1e-12) return m * p;
  return 10 * p;
}

/**
 * Arrow-key / scrub step (mm) in the display unit for a field whose millimetre step is
 * `stepMm`: millimetres unchanged; decimal inches a 1-2-5 inch step (0.1 mm → 0.005 in); inch
 * fractions the power-of-two fraction ≥ the step (0.5 mm → 1/32 in, 1 mm → 1/16 in).
 */
export function lengthStep(stepMm: number, unit: LengthUnit): number {
  if (!isInch(unit) || stepMm <= 0) return stepMm;
  const inches = stepMm / MM_PER_INCH;
  if (usesFractions(unit, stepMm)) {
    let den = MAX_DENOMINATOR;
    while (den > 1 && 1 / den < inches - 1e-12) den /= 2;
    return (1 / den) * MM_PER_INCH;
  }
  return nice125(inches) * MM_PER_INCH;
}

/**
 * One arrow-key step from `mm` (dir ±1, `big` = ×10) in the display unit. Inches snap to the
 * step grid, so 3 mm stepped up in fractions gives exactly 1/8 in.
 */
export function stepLength(mm: number, dir: number, stepMm: number, unit: LengthUnit, big = false): number {
  const step = lengthStep(stepMm, unit) * (big ? 10 : 1);
  if (!isInch(unit) || step <= 0) return mm + dir * step;
  const q = mm / step;
  const n = dir > 0 ? Math.floor(q + 1e-9) + 1 : dir < 0 ? Math.ceil(q - 1e-9) - 1 : Math.round(q);
  return n * step;
}

/**
 * Round a committed length (mm). Millimetres keep the field's `decimals`; inch modes keep two
 * more so typed inches survive (1/8 in stays 3.175 mm instead of becoming 3.2 mm).
 */
export function roundLength(mm: number, unit: LengthUnit, decimals: number): number {
  const places = isInch(unit) ? decimals + 2 : decimals;
  const f = 10 ** Math.max(0, places);
  return Math.round(mm * f) / f;
}

/**
 * Smallest "nice" spacing (mm) that is at least `minMm`, for ruler ticks and grids: millimetres
 * follow 1-2-5 (…, 0.5, 1, 2, 5, 10, 20 …); inches use 1/64 … 1/8, 1/4, 1/2, then 1, 2, 5, 10 ….
 */
export function niceLengthStep(minMm: number, unit: LengthUnit): number {
  if (!(minMm > 0)) return isInch(unit) ? MM_PER_INCH / 16 : 1;
  if (!isInch(unit)) return nice125(minMm);
  const inches = minMm / MM_PER_INCH;
  if (inches <= 1) {
    let den = MAX_DENOMINATOR;
    while (den > 1 && 1 / den < inches - 1e-12) den /= 2;
    return (1 / den) * MM_PER_INCH;
  }
  return nice125(inches) * MM_PER_INCH;
}
