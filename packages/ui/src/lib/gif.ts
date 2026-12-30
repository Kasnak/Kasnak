// Animated GIF (GIF89a). Each picture stores only what has changed, with colours of its own: a sew-out adds a few
// stitches at a time, so the file stays small and the threads keep their colours.

const MAX_COLORS = 255; // and one that means "as before"

/** The 5 bits per channel a colour is counted by. */
const bin = (c: number) => ((c >> 9) & 0x7c00) | ((c >> 6) & 0x3e0) | ((c >> 3) & 0x1f);

/** Median cut: at most 255 colours for these pixels (0xRRGGBB), and which bin gets which colour (from 1 on). */
function palette(pixels: Uint32Array): { colors: number[]; index: Uint8Array } {
  const count = new Uint32Array(32768);
  const sum = new Float64Array(3 * 32768);
  for (const c of pixels) {
    const b = bin(c);
    count[b]++;
    for (let k = 0; k < 3; k++) sum[3 * b + k] += (c >> (16 - 8 * k)) & 255;
  }
  const spread = (bins: number[]) => {
    let best = { by: 0, width: 0 };
    for (const by of [10, 5, 0]) {
      const v = bins.map((b) => (b >> by) & 31);
      const width = Math.max(...v) - Math.min(...v);
      if (width > best.width) best = { by, width };
    }
    return { bins, ...best, weight: best.width * bins.reduce((n, b) => n + count[b], 0) };
  };
  const boxes = [spread([...count.keys()].filter((b) => count[b]))];
  while (boxes.length < MAX_COLORS) {
    const i = boxes.reduce((most, b, at) => (b.weight > boxes[most].weight ? at : most), 0);
    const { bins, by, weight } = boxes[i];
    if (!weight) break; // every box is one colour
    bins.sort((a, b) => ((a >> by) & 31) - ((b >> by) & 31));
    const half = bins.reduce((n, b) => n + count[b], 0) / 2;
    let cut = 0;
    for (let n = 0; n < half && cut < bins.length - 1; cut++) n += count[bins[cut]];
    boxes.splice(i, 1, spread(bins.slice(0, cut)), spread(bins.slice(cut)));
  }
  const index = new Uint8Array(32768);
  const colors = boxes.map(({ bins }, i) => {
    const n = bins.reduce((s, b) => s + count[b], 0);
    for (const b of bins) index[b] = i + 1;
    return [0, 1, 2].reduce((c, k) => (c << 8) | Math.round(bins.reduce((s, b) => s + sum[3 * b + k], 0) / n), 0);
  });
  return { colors, index };
}

/** LZW with 8-bit pixels, in the sub-blocks of a GIF. */
function lzw(pixels: Uint8Array, out: number[]): void {
  const CLEAR = 256;
  const table = new Uint16Array(4096 * 256); // code before + pixel → code
  let next = CLEAR + 2;
  let size = 9;
  let bits = 0;
  let have = 0;
  let block: number[] = [];
  const byte = (b: number) => {
    block.push(b);
    if (block.length < 255) return;
    out.push(255);
    for (const v of block) out.push(v);
    block = [];
  };
  const put = (code: number) => {
    bits |= code << have;
    for (have += size; have >= 8; have -= 8, bits >>>= 8) byte(bits & 255);
  };
  out.push(8);
  put(CLEAR);
  let code = pixels[0];
  for (let i = 1; i < pixels.length; i++) {
    const at = (code << 8) | pixels[i];
    if (table[at]) {
      code = table[at];
      continue;
    }
    put(code);
    code = pixels[i];
    if (next === 4096) {
      put(CLEAR);
      table.fill(0);
      next = CLEAR + 2;
      size = 9;
    } else {
      if (next === 1 << size) size++;
      table[at] = next++;
    }
  }
  put(code);
  put(CLEAR + 1);
  if (have) byte(bits & 255);
  if (block.length) {
    out.push(block.length);
    for (const v of block) out.push(v);
  }
  out.push(0);
}

/** Takes one picture after the other, each shown for `delay` hundredths of a second. It plays again and again. */
export function gifWriter(width: number, height: number, delay: number) {
  const word = (v: number) => [v & 255, v >> 8];
  const parts: number[][] = [[...'GIF89a'].map((c) => c.charCodeAt(0)).concat(word(width), word(height), [0x70, 0, 0], [0x21, 0xff, 11], [...'NETSCAPE2.0'].map((c) => c.charCodeAt(0)), [3, 1, 0, 0, 0])];
  let before: Uint32Array | null = null;
  let last: { part: number[]; delay: number } | null = null;
  return {
    /** `rgba`: the pixels of a canvas. */
    add(rgba: Uint8ClampedArray): void {
      const now = new Uint32Array(width * height);
      let [left, top, right, bottom] = [width, height, -1, -1];
      for (let i = 0; i < now.length; i++) {
        now[i] = (rgba[4 * i] << 16) | (rgba[4 * i + 1] << 8) | rgba[4 * i + 2];
        if (before && now[i] === before[i]) continue;
        const x = i % width;
        if (x < left) left = x;
        if (x > right) right = x;
        const y = (i - x) / width;
        if (y < top) top = y;
        bottom = y;
      }
      if (last && right < 0) {
        last.delay += delay; // nothing new: the picture before stays longer
        [last.part[4], last.part[5]] = word(last.delay);
        return;
      }
      const w = right - left + 1;
      const h = bottom - top + 1;
      const isNew = (i: number) => !before || now[i] !== before[i];
      const changed: number[] = [];
      for (let y = top; y <= bottom; y++) for (let i = y * width + left; i <= y * width + right; i++) if (isNew(i)) changed.push(now[i]);
      const { colors, index } = palette(Uint32Array.from(changed));
      const pixels = new Uint8Array(w * h);
      for (let y = top, at = 0; y <= bottom; y++) for (let i = y * width + left; i <= y * width + right; i++) pixels[at++] = isNew(i) ? index[bin(now[i])] : 0;
      // the colour 0 is see-through; the picture before stays under this one
      const part = [0x21, 0xf9, 4, 0x05, ...word(delay), 0, 0, 0x2c, ...word(left), ...word(top), ...word(w), ...word(h), 0x87];
      for (let c = 0; c < 256; c++) {
        const v = c ? (colors[c - 1] ?? 0) : 0;
        part.push(v >> 16, (v >> 8) & 255, v & 255);
      }
      lzw(pixels, part);
      parts.push(part);
      last = { part, delay };
      before = now;
    },
    end(): Uint8Array {
      const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 1));
      let at = 0;
      for (const p of parts) {
        out.set(p, at);
        at += p.length;
      }
      out[at] = 0x3b;
      return out;
    },
  };
}
