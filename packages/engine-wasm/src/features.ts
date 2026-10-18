import type { Features } from '@kasnak/engine-api';

/**
 * What Kasnak Web (lite) can do (PLAN.md §10, Q-08, D-23). Optional EngineApi members are
 * offered by presence: the web adapter has `geometry` and `densityGrid` (D-46) but no
 * `previewColors` / `digitizeBackdropRegion` (the image dialog needs `autoDigitize`).
 */
export const WEB_FEATURES: Readonly<Features> = Object.freeze({
  ai: false,
  autoDigitize: false,
  systemFonts: false,
  realisticRender: false,
  advancedStitches: false,
  productionSheet: false,
  maxStitches: 30_000,
  maxObjects: 50,
});

/** URL of the desktop download page shown in "Get the desktop app (free)" calls to action. */
export const DESKTOP_APP_URL = 'https://github.com/kasnak/kasnak/releases';
