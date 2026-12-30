// Test pictures of our own, drawn here: no photos or artwork of others in the repository.
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';

const dir = mkdtempSync(join(tmpdir(), 'kasnak-pictures-'));

function png(w, h, colorAt) {
  const rows = Buffer.alloc(h * (1 + w * 3));
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) rows.set(colorAt(x, y), y * (1 + w * 3) + 1 + x * 3);
  const chunk = (type, data) => {
    const b = Buffer.alloc(12 + data.length);
    b.writeUInt32BE(data.length);
    b.write(type, 4, 'latin1');
    data.copy(b, 8);
    b.writeUInt32BE(crc32(b.subarray(4, 8 + data.length)), 8 + data.length);
    return b;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w);
  head.writeUInt32BE(h, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), chunk('IHDR', head), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]);
}

/** A green leaf on a red disc on white; returns the file's path. */
export function drawPicture(name) {
  const file = join(dir, name);
  writeFileSync(file, png(480, 480, (x, y) => {
    const [dx, dy] = [(x - 240) / 240, (y - 240) / 240];
    if (Math.hypot(dx - 0.35, dy) < 0.75 && Math.hypot(dx + 0.35, dy) < 0.75 && Math.hypot(dx, dy) < 0.62) return [30, 130, 60];
    return Math.hypot(dx, dy) < 0.85 ? [200, 40, 40] : [255, 255, 255];
  }));
  return file;
}
