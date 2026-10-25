// Decoder of the pattern frame produced by crates/kasnak-wasm (`frame_pattern`):
//
//   0   u32  magic "KPAT"          (little-endian throughout)
//   4   u32  frame version (1)
//   8   u32  revision, low 32 bits
//   12  u32  revision, high 32 bits
//   16  u32  command count N
//   20  u32  byte length T of the threads JSON
//   24  N*12 stitch buffer ([f32 x, f32 y, u32 kind | block << 8], docs/contracts.md)
//   ..  T    UTF-8 JSON array of Thread

import type { DensityGrid, EmbInfo, NamedFile, PatternData, Thread } from '@kasnak/engine-api';

export const PATTERN_MAGIC = 0x5441504b; // "KPAT" as a little-endian u32
export const PATTERN_FRAME_VERSION = 1;
export const PATTERN_HEADER_LEN = 24;
export const BYTES_PER_COMMAND = 12;

const utf8 = new TextDecoder();

/** Decode a frame into `PatternData` (the stitch buffer is copied into its own ArrayBuffer). */
export function decodePatternFrame(bytes: Uint8Array): PatternData {
  if (bytes.byteLength < PATTERN_HEADER_LEN) throw new Error('bad pattern frame: too short');
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (view.getUint32(0, true) !== PATTERN_MAGIC) throw new Error('bad pattern frame: magic');
  const version = view.getUint32(4, true);
  if (version !== PATTERN_FRAME_VERSION) throw new Error(`bad pattern frame: version ${version}`);
  const revision = view.getUint32(8, true) + view.getUint32(12, true) * 2 ** 32;
  const count = view.getUint32(16, true);
  const threadsLen = view.getUint32(20, true);
  const cmdEnd = PATTERN_HEADER_LEN + count * BYTES_PER_COMMAND;
  if (cmdEnd + threadsLen !== bytes.byteLength) throw new Error('bad pattern frame: length mismatch');
  const buffer = bytes.slice(PATTERN_HEADER_LEN, cmdEnd).buffer;
  const threads = JSON.parse(utf8.decode(bytes.subarray(cmdEnd))) as Thread[];
  return { revision, buffer, threads };
}

/**
 * Decode `WasmEngine.readEmb()`: u32 LE metadata-JSON length, the JSON (`title`, `author`,
 * `subject`, `comments`, …), then the preview JPEG (empty = none).
 */
export function decodeEmbFrame(bytes: Uint8Array): EmbInfo {
  if (bytes.byteLength < 4) throw new Error('bad EMB frame: too short');
  const len = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(0, true);
  if (4 + len > bytes.byteLength) throw new Error('bad EMB frame: length');
  const meta = JSON.parse(utf8.decode(bytes.subarray(4, 4 + len))) as Record<string, string | null>;
  const jpeg = bytes.slice(4 + len);
  return {
    title: meta.title ?? null,
    author: meta.author ?? null,
    subject: meta.subject ?? null,
    comments: meta.comments ?? null,
    previewJpeg: jpeg.byteLength > 0 ? jpeg : null,
  };
}

/**
 * Decode `WasmEngine.densityGrid()`: u32 LE header-JSON length, the JSON (`origin`, `cell`,
 * `cols`, `rows`), then `cols × rows` layer bytes (row-major). The layers are copied into their
 * own buffer (transferable to the main thread).
 */
export function decodeDensityFrame(bytes: Uint8Array): DensityGrid {
  if (bytes.byteLength < 4) throw new Error('bad density frame: too short');
  const len = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(0, true);
  if (4 + len > bytes.byteLength) throw new Error('bad density frame: length');
  const h = JSON.parse(utf8.decode(bytes.subarray(4, 4 + len))) as Omit<DensityGrid, 'layers'>;
  const layers = bytes.slice(4 + len);
  if (layers.byteLength !== h.cols * h.rows) {
    throw new Error(`bad density frame: ${layers.byteLength} bytes for ${h.cols} × ${h.rows} cells`);
  }
  return { origin: h.origin, cell: h.cell, cols: h.cols, rows: h.rows, layers };
}

/** Split a `u32 LE header length | JSON header | bytes` frame (`convertFont`, file lists). */
export function decodeJsonFrame<H>(bytes: Uint8Array): { header: H; payload: Uint8Array } {
  if (bytes.byteLength < 4) throw new Error('bad frame: too short');
  const len = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(0, true);
  if (4 + len > bytes.byteLength) throw new Error('bad frame: length');
  return { header: JSON.parse(utf8.decode(bytes.subarray(4, 4 + len))) as H, payload: bytes.subarray(4 + len) };
}

/** Decode a files frame (`exportRoster`, `exportHoopings`): each file gets its own standalone bytes. */
export function decodeFilesFrame(bytes: Uint8Array): NamedFile[] {
  const { header, payload } = decodeJsonFrame<{ files: { name: string; length: number }[] }>(bytes);
  let at = 0;
  return (header.files ?? []).map((f) => {
    if (!(f.length >= 0) || at + f.length > payload.byteLength) throw new Error('bad files frame: lengths exceed the payload');
    const out = { name: f.name, bytes: payload.slice(at, at + f.length) };
    at += f.length;
    return out;
  });
}

/** Build a files frame (the inverse of `decodeFilesFrame`; used by tests). */
export function encodeFilesFrame(files: NamedFile[]): Uint8Array {
  const header = new TextEncoder().encode(JSON.stringify({ files: files.map((f) => ({ name: f.name, length: f.bytes.byteLength })) }));
  const total = files.reduce((n, f) => n + f.bytes.byteLength, 0);
  const out = new Uint8Array(4 + header.byteLength + total);
  new DataView(out.buffer).setUint32(0, header.byteLength, true);
  out.set(header, 4);
  let at = 4 + header.byteLength;
  for (const f of files) {
    out.set(f.bytes, at);
    at += f.bytes.byteLength;
  }
  return out;
}

/** Build a density frame (the inverse of `decodeDensityFrame`; used by tests). */
export function encodeDensityFrame(grid: DensityGrid): Uint8Array {
  const { layers, ...header } = grid;
  const json = new TextEncoder().encode(JSON.stringify(header));
  const out = new Uint8Array(4 + json.byteLength + layers.byteLength);
  new DataView(out.buffer).setUint32(0, json.byteLength, true);
  out.set(json, 4);
  out.set(layers, 4 + json.byteLength);
  return out;
}

/** Build a frame (the inverse of `decodePatternFrame`; used by tests and tools). */
export function encodePatternFrame(data: PatternData): Uint8Array {
  const threads = new TextEncoder().encode(JSON.stringify(data.threads));
  const cmd = new Uint8Array(data.buffer);
  if (cmd.byteLength % BYTES_PER_COMMAND !== 0) throw new Error('stitch buffer is not 12 bytes/command');
  const out = new Uint8Array(PATTERN_HEADER_LEN + cmd.byteLength + threads.byteLength);
  const view = new DataView(out.buffer);
  view.setUint32(0, PATTERN_MAGIC, true);
  view.setUint32(4, PATTERN_FRAME_VERSION, true);
  view.setUint32(8, data.revision % 2 ** 32, true);
  view.setUint32(12, Math.floor(data.revision / 2 ** 32), true);
  view.setUint32(16, cmd.byteLength / BYTES_PER_COMMAND, true);
  view.setUint32(20, threads.byteLength, true);
  out.set(cmd, PATTERN_HEADER_LEN);
  out.set(threads, PATTERN_HEADER_LEN + cmd.byteLength);
  return out;
}
