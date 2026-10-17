// "Digitize region" click mode (D-36, desktop): click a colour area of the tracing image and the
// engine turns just that region into embroidery objects (one undo step).

import { backdropContains } from '../lib/backdrop';
import type { Tool, ToolContext } from './types';

export function createRegionTool(ctx: ToolContext): Tool {
  let busy = false;
  return {
    id: 'region',
    cursor: 'crosshair',
    hint: () => 'hints.region',
    down(e) {
      if (e.button !== 0 || busy) return;
      const b = ctx.state().design?.backdrop;
      if (!b || !b.visible) {
        ctx.controller.toast('info', ctx.t('backdrop.none'));
        return;
      }
      if (!backdropContains(b, e.world)) {
        ctx.controller.toast('info', ctx.t('tools.regionOutside'));
        return;
      }
      busy = true;
      void ctx.controller.digitizeRegion(e.world).finally(() => {
        busy = false;
      });
    },
    cancel() {
      /* nothing in progress to undo */
    },
  };
}
