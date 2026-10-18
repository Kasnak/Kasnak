// True-size display (CV-12): calibrate once by holding a bank card (ISO/IEC 7810 ID-1,
// 85.60 × 53.98 mm) to the screen and resizing the drawn card until it matches. The result (CSS
// px per mm) is kept per device in localStorage and makes "100 %" zoom real millimetres
// (lib/view `setScreenPxPerMm`).

import { DEFAULT_PX_PER_MM, setScreenPxPerMm } from '../lib/view';

export const CARD_MM = { width: 85.6, height: 53.98 } as const;
export const TRUE_SIZE_KEY = 'kasnak.screenPxPerMm';
/** Plausible range (≈ 40 … 400 dpi). */
const MIN = 1.5;
const MAX = 16;

export const validPxPerMm = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v) && v >= MIN && v <= MAX;

/** The saved calibration of this device, or null. */
export function savedPxPerMm(): number | null {
  try {
    const raw = globalThis.localStorage?.getItem(TRUE_SIZE_KEY);
    const v = raw ? Number(raw) : NaN;
    return validPxPerMm(v) ? v : null;
  } catch {
    return null;
  }
}

/** Use the saved calibration (called once at start-up). */
export function applySavedCalibration(): void {
  setScreenPxPerMm(savedPxPerMm());
}

/** Save and use a calibration (null = back to the 96 dpi default). */
export function saveCalibration(pxPerMm: number | null): void {
  const v = pxPerMm !== null && validPxPerMm(pxPerMm) ? pxPerMm : null;
  try {
    if (v === null) globalThis.localStorage?.removeItem(TRUE_SIZE_KEY);
    else globalThis.localStorage?.setItem(TRUE_SIZE_KEY, String(v));
  } catch {
    /* private mode: this session only */
  }
  setScreenPxPerMm(v);
}

export { DEFAULT_PX_PER_MM };
