// The few places where ui-production (K3) plugs into the controller (store/controller.ts, blocks
// marked "ui-production (K3)"). Everything here is cheap when the feature is not in use: no
// colourway shown, no colourways / needle map in the design, no stored defaults.

import type { Command, EngineApi, PatternData } from '@kasnak/engine-api';
import type { AppState } from '../store/store';
import { colorwayViewCommand } from './colorways';

export { withPaletteFollowers } from './palette';
export { withColorwayView, setFabricColour } from './colorways';
export { applyStitchDefault, applyObjectDefaults } from './newDefaults';
export { machineExportOptions, renderOptionsWithColorway, recordExport } from './exports';
export { afterAutoDigitize } from './aiImprove';

/** The pattern the canvas shows: the main palette, or the active colourway's (CO-08). */
export function viewPattern(s: Pick<AppState, 'design' | 'productionDoc'>, engine: EngineApi): Promise<PatternData> {
  const cmd: Command | null = colorwayViewCommand(s);
  return cmd ? engine.previewPattern(cmd) : engine.pattern();
}
