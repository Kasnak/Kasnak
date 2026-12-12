// The pen group (IN-04 / IN-17): the pen and its point tools (add, delete, convert point) share the
// tool bar's pen button and the `pen` tool id; which one is active is kept here. Leaving the pen
// tool returns the group to the pen itself (draw/pointTools.ts).

import { createStore } from 'zustand/vanilla';
import type { Controller } from '../store/controller';

export type PenMode = 'draw' | 'add' | 'delete' | 'convert';

export const penMode = createStore<{ mode: PenMode }>(() => ({ mode: 'draw' }));

/** Make one of the pen group's tools the active tool. */
export function choosePenTool(c: Controller, mode: PenMode): void {
  penMode.setState({ mode });
  c.setTool('pen');
}
