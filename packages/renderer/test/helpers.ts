import { CMD_COLOR_CHANGE, CMD_END, CMD_JUMP, CMD_STITCH, CMD_STOP, CMD_TRIM, encodeStitchBuffer } from '../src/buffer';

export interface Cmd {
  x: number;
  y: number;
  kind: number;
  block?: number;
}

export const S = (x: number, y: number, block = 0): Cmd => ({ x, y, kind: CMD_STITCH, block });
export const J = (x: number, y: number, block = 0): Cmd => ({ x, y, kind: CMD_JUMP, block });
export const T = (block = 0): Cmd => ({ x: 0, y: 0, kind: CMD_TRIM, block });
export const C = (block = 0): Cmd => ({ x: 0, y: 0, kind: CMD_COLOR_CHANGE, block });
export const P = (block = 0): Cmd => ({ x: 0, y: 0, kind: CMD_STOP, block });
export const E = (block = 0): Cmd => ({ x: 0, y: 0, kind: CMD_END, block });

export const enc = (cmds: Cmd[]): ArrayBuffer => encodeStitchBuffer(cmds);

/** Segment coordinates as plain arrays for readable assertions. */
export function segs(list: { count: number; coords: Float32Array }): number[][] {
  const out: number[][] = [];
  for (let i = 0; i < list.count; i++) out.push(Array.from(list.coords.subarray(i * 4, i * 4 + 4)));
  return out;
}
