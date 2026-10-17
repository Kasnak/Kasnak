// Image file sniffing without decoding: type and pixel size from the header bytes.

export interface ImageSize {
  width: number;
  height: number;
}

/** MIME type from the magic bytes (PNG, JPEG, GIF, BMP, WebP); octet-stream otherwise. */
export function imageMime(b: Uint8Array): string {
  if (b.length >= 8 && b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47) return 'image/png';
  if (b.length >= 3 && b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'image/jpeg';
  if (b.length >= 6 && b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46) return 'image/gif';
  if (b.length >= 2 && b[0] === 0x42 && b[1] === 0x4d) return 'image/bmp';
  if (b.length >= 12 && ascii(b, 0, 4) === 'RIFF' && ascii(b, 8, 4) === 'WEBP') return 'image/webp';
  return 'application/octet-stream';
}

/** Pixel size from the header, or null when the format is unknown or the header is cut short. */
export function imageSize(b: Uint8Array): ImageSize | null {
  const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const ok = (w: number, h: number) => (w > 0 && h > 0 ? { width: w, height: h } : null);
  try {
    switch (imageMime(b)) {
      case 'image/png':
        return ok(dv.getUint32(16), dv.getUint32(20));
      case 'image/gif':
        return ok(dv.getUint16(6, true), dv.getUint16(8, true));
      case 'image/bmp':
        return ok(Math.abs(dv.getInt32(18, true)), Math.abs(dv.getInt32(22, true)));
      case 'image/webp': {
        const chunk = ascii(b, 12, 4);
        if (chunk === 'VP8X') return ok(1 + (dv.getUint32(24, true) & 0xffffff), 1 + (dv.getUint32(27, true) & 0xffffff));
        if (chunk === 'VP8 ') return ok(dv.getUint16(26, true) & 0x3fff, dv.getUint16(28, true) & 0x3fff);
        if (chunk === 'VP8L') {
          const bits = dv.getUint32(21, true);
          return ok((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1);
        }
        return null;
      }
      case 'image/jpeg': {
        let i = 2;
        while (i + 9 < b.length) {
          if (b[i] !== 0xff) return null;
          const marker = b[i + 1];
          const len = dv.getUint16(i + 2);
          // SOF0…SOF15 except DHT (C4), JPG (C8) and DAC (CC)
          if (marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) {
            return ok(dv.getUint16(i + 7), dv.getUint16(i + 5));
          }
          i += 2 + len;
        }
        return null;
      }
      default:
        return null;
    }
  } catch {
    return null;
  }
}

function ascii(b: Uint8Array, at: number, n: number): string {
  return String.fromCharCode(...b.subarray(at, at + n));
}
