import type { Features } from '@kasnak/engine-api';

/** What Kasnak Web (lite) can do (PLAN.md §10, Q-08). */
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
