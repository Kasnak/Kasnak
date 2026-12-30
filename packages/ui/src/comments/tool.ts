// The Comment tool: a click on the canvas pins a new comment there (on an object = attached to it)
// and opens its popover. Pins themselves take clicks and drags with any tool (CommentsLayer.tsx).

import type { CanvasPointer, Tool, ToolContext } from '../tools/types';
import { startDraft } from './commands';
import { reach } from '../lib/fingers';

/** Pointer travel (screen px) that makes a press a drag, not a click. */
const CLICK_PX = 4;

export function createCommentTool(ctx: ToolContext): Tool {
  let down: CanvasPointer | null = null;
  return {
    id: 'comment',
    cursor: 'crosshair',
    down(e) {
      down = e.button === 0 ? e : null;
    },
    up(e) {
      const d = down;
      down = null;
      if (!d || Math.hypot(e.screen.x - d.screen.x, e.screen.y - d.screen.y) > reach(CLICK_PX)) return;
      void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => startDraft(ctx.controller, e.world, id));
    },
    cancel() {
      down = null;
    },
    hint: () => 'comments.hint',
  };
}
