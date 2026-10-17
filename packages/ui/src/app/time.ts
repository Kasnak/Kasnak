import type { TFunction } from 'i18next';
import { splitDuration } from '../lib/format';

/** "1 h 05 min", "12 min", "40 s" in the current language. */
export function durationText(t: TFunction, seconds: number): string {
  const { h, m, s } = splitDuration(seconds);
  if (h > 0) return t('time.hm', { h, m: String(m).padStart(2, '0') });
  if (m > 0) return t('time.m', { m: s >= 30 ? m + 1 : m });
  return t('time.s', { s });
}
