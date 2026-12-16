// Reads a Melco EXP machine file: the same bytes an embroidery machine gets.

/** Stitches as [x1, y1, x2, y2, colour block] in 0.1 mm, Y down; bounds in mm; needle drops as machines count them. */
export interface Stitches { st: number[]; x0: number; y0: number; w: number; h: number; drops: number }

export function readExp(b: Uint8Array): Stitches {
  const st: number[] = [];
  const s8 = (i: number) => (b[i] > 127 ? b[i] - 256 : b[i]);
  let x = 0, y = 0, block = 0, up = true, i = 0, drops = 0;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  while (i + 1 < b.length) {
    if (b[i] === 0x80) {
      // 1 = colour change, 4 = jump, 0x80 = trim; each carries its own move
      if (b[i + 1] === 1) block++;
      up = true;
      x += s8(i + 2); y -= s8(i + 3); i += 4;
      continue;
    }
    const px = x, py = y;
    x += s8(i); y -= s8(i + 1); i += 2;
    if (!up) st.push(px, py, x, y, block);
    up = false;
    drops++;
    x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y);
  }
  return { st, x0: x0 / 10, y0: y0 / 10, w: (x1 - x0) / 10, h: (y1 - y0) / 10, drops };
}
