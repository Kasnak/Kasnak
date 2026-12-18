// Length units (CV-07): formatting, parsing, steps.

import { describe, expect, it } from 'vitest';
import {
  formatLength,
  fromUnit,
  inchDecimals,
  inchFraction,
  isInch,
  lengthStep,
  niceLengthStep,
  parseLength,
  parseQuantity,
  roundLength,
  sanitizeLengthUnit,
  stepLength,
  toUnit,
  unitSymbol,
  usesFractions,
} from './units';

const sp = (s: string) => s.replace(/ /g, ' ');

describe('units', () => {
  it('sanitizes the stored preference', () => {
    expect(sanitizeLengthUnit('in')).toBe('in');
    expect(sanitizeLengthUnit('in-frac')).toBe('in-frac');
    expect(sanitizeLengthUnit('feet')).toBe('mm');
    expect(sanitizeLengthUnit(null)).toBe('mm');
  });

  it('converts between mm and inches', () => {
    expect(toUnit(25.4, 'in')).toBeCloseTo(1);
    expect(toUnit(25.4, 'mm')).toBe(25.4);
    expect(fromUnit(2, 'in-frac')).toBeCloseTo(50.8);
    expect(inchDecimals(0)).toBe(2);
    expect(inchDecimals(1)).toBe(3);
    expect(inchDecimals(2)).toBe(4);
    expect(inchDecimals(5)).toBe(4);
  });

  it('centimetres: one more decimal than mm, typed numbers in cm, an explicit unit wins', () => {
    expect(sanitizeLengthUnit('cm')).toBe('cm');
    expect(isInch('cm')).toBe(false);
    expect(unitSymbol('cm')).toBe('cm');
    expect(toUnit(12.5, 'cm')).toBeCloseTo(1.25);
    expect(fromUnit(1.25, 'cm')).toBeCloseTo(12.5);
    expect(formatLength(12.5, 'cm', { decimals: 1 })).toBe('1.25');
    expect(sp(formatLength(12.5, 'cm', { locale: 'tr', decimals: 1, withUnit: true }))).toBe('1,25 cm');
    expect(parseLength('2,5', 'cm')).toBeCloseTo(25);
    expect(parseLength('5 mm', 'cm')).toBe(5);
    expect(parseLength('1 in', 'cm')).toBeCloseTo(25.4);
    expect(stepLength(10, 1, 1, 'cm')).toBe(11);
  });

  it('formats millimetres and decimal inches with the locale', () => {
    expect(formatLength(12.34, 'mm')).toBe('12.3');
    expect(formatLength(12.34, 'mm', { decimals: 2, locale: 'tr' })).toBe('12,34');
    expect(sp(formatLength(12.5, 'mm', { withUnit: true }))).toBe('12.5 mm');
    expect(formatLength(12.7, 'in')).toBe('0.5');
    expect(formatLength(0.4, 'in', { decimals: 2 })).toBe('0.0157');
    expect(sp(formatLength(25.4, 'in', { withUnit: true, fixed: true }))).toBe('1.000 in');
    expect(formatLength(-0.001, 'mm')).toBe('0');
  });

  it('formats inch fractions in lowest terms', () => {
    expect(sp(formatLength(30.1625, 'in-frac'))).toBe('1 3/16');
    expect(formatLength(12.7, 'in-frac')).toBe('1/2');
    expect(formatLength(50.8, 'in-frac')).toBe('2');
    expect(formatLength(0, 'in-frac')).toBe('0');
    expect(sp(formatLength(-38.1, 'in-frac', { withUnit: true }))).toBe('-1 1/2 in');
    expect(inchFraction(1 / 64, 64)).toBe('1/64');
    expect(inchFraction(1 / 64, 16)).toBe('0');
    // a value that is no clean fraction falls back to decimals when a tolerance is given
    expect(formatLength(3, 'in-frac', { denominator: 64, fractionTolerance: 0.05 })).toBe('0.118');
    expect(formatLength(3.175, 'in-frac', { denominator: 64, fractionTolerance: 0.05 })).toBe('1/8');
  });

  it('parses numbers, fractions and explicit units', () => {
    expect(parseQuantity('1,5')).toBe(1.5);
    expect(parseQuantity(' -2 ')).toBe(-2);
    expect(parseQuantity('.5')).toBe(0.5);
    expect(parseQuantity('١٢٫٥')).toBe(12.5); // Arabic-Indic digits (D-116)
    expect(parseQuantity('۳/۱۶')).toBeCloseTo(0.1875);
    expect(parseQuantity('3/16')).toBeCloseTo(0.1875);
    expect(parseQuantity('1 3/16')).toBeCloseTo(1.1875);
    expect(parseQuantity('1-3/16')).toBeCloseTo(1.1875);
    expect(parseQuantity('-1/2')).toBe(-0.5);
    expect(parseQuantity('1/0')).toBeNull();
    expect(parseQuantity('abc')).toBeNull();
    expect(parseQuantity('0x10')).toBeNull();
    expect(parseQuantity('')).toBeNull();

    expect(parseLength('2.5', 'mm')).toBe(2.5);
    expect(parseLength('1/2', 'in-frac')).toBeCloseTo(12.7);
    expect(parseLength('0.5', 'in')).toBeCloseTo(12.7);
    expect(parseLength('5mm', 'in')).toBe(5);
    expect(parseLength('1 cm', 'in')).toBe(10);
    expect(parseLength('1"', 'mm')).toBeCloseTo(25.4);
    expect(parseLength('1 1/4 in', 'mm')).toBeCloseTo(31.75);
    expect(parseLength('2 inç', 'mm')).toBeCloseTo(50.8);
    expect(parseLength('in', 'in')).toBeNull();
    expect(parseLength('  ', 'mm')).toBeNull();
  });

  it('steps in the display unit and snaps to the inch grid', () => {
    expect(lengthStep(0.5, 'mm')).toBe(0.5);
    expect(lengthStep(0.1, 'in') / 25.4).toBeCloseTo(0.005);
    expect(lengthStep(0.5, 'in') / 25.4).toBeCloseTo(0.02);
    expect(lengthStep(0.01, 'in') / 25.4).toBeCloseTo(0.0005);
    expect(lengthStep(0.5, 'in-frac') / 25.4).toBeCloseTo(1 / 32);
    expect(lengthStep(1, 'in-frac') / 25.4).toBeCloseTo(1 / 16);
    expect(lengthStep(0.1, 'in-frac') / 25.4).toBeCloseTo(1 / 64);
    // fine fields (< 0.1 mm step) use decimal inches even in fraction mode
    expect(usesFractions('in-frac', 0.01)).toBe(false);
    expect(lengthStep(0.01, 'in-frac') / 25.4).toBeCloseTo(0.0005);
    // 3 mm up one 1/64 step → exactly 8/64 = 1/8 in
    expect(stepLength(3, 1, 0.1, 'in-frac')).toBeCloseTo(3.175);
    expect(stepLength(3.175, 1, 0.1, 'in-frac')).toBeCloseTo(3.571875);
    expect(stepLength(3.175, -1, 0.1, 'in-frac')).toBeCloseTo(2.778125);
    expect(stepLength(3, 1, 0.1, 'mm')).toBeCloseTo(3.1);
    expect(stepLength(3, 1, 0.1, 'mm', true)).toBeCloseTo(4);
  });

  it('rounds committed values so typed inches survive', () => {
    expect(roundLength(3.175, 'mm', 1)).toBe(3.2);
    expect(roundLength(3.175, 'in-frac', 1)).toBe(3.175);
    expect(roundLength(0.41148, 'in', 2)).toBe(0.4115);
  });

  it('gives nice ruler / grid spacings', () => {
    expect(niceLengthStep(3, 'mm')).toBe(5);
    expect(niceLengthStep(11, 'mm')).toBe(20);
    expect(niceLengthStep(0.3, 'mm')).toBe(0.5);
    expect(niceLengthStep(3, 'in') / 25.4).toBeCloseTo(1 / 8);
    expect(niceLengthStep(0.2, 'in-frac') / 25.4).toBeCloseTo(1 / 64);
    expect(niceLengthStep(20, 'in') / 25.4).toBeCloseTo(1);
    expect(niceLengthStep(40, 'in') / 25.4).toBeCloseTo(2);
    expect(niceLengthStep(0, 'in') / 25.4).toBeCloseTo(1 / 16);
  });
});
