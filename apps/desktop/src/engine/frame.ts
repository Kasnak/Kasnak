// Binary IPC helpers for the desktop adapter (pure: no Tauri imports, unit-tested).
//
// Frame layout (see apps/desktop/src-tauri/src/framing.rs and docs/desktop.md):
//   offset 0   'KSF1' magic
//   offset 4   u32 LE  N = header length (multiple of 4)
//   offset 8   N bytes UTF-8 JSON header (space padded)
//   offset 8+N payload (stitch records: 12 bytes each, 4-byte aligned)

import type { ColorPreview, DensityGrid, NamedFile, PatternData, Point, Thread } from '@kasnak/engine-api';

/** 'KSF1' read as a little-endian u32. */
export const FRAME_MAGIC = 0x3146534b;
export const STITCH_RECORD_BYTES = 12;

/** Request header carrying a percent-encoded file name or path. */
export const NAME_HEADER = 'x-kasnak-name';
/** Request header carrying percent-encoded JSON options. */
export const OPTIONS_HEADER = 'x-kasnak-options';
/** Request header carrying a document id (raw-body requests) or an autosave docKey. */
export const DOC_HEADER = 'x-kasnak-doc';

export interface Frame<H> {
  header: H;
  /** Byte offset of the payload inside the frame buffer. */
  payloadOffset: number;
  payloadLength: number;
}

const textDecoder = new TextDecoder();

/** Parse a frame produced by the Rust side. Throws on malformed input. */
export function decodeFrame<H>(buffer: ArrayBuffer): Frame<H> {
  if (buffer.byteLength < 8) {
    throw new Error(`invalid IPC frame: ${buffer.byteLength} bytes`);
  }
  const view = new DataView(buffer);
  if (view.getUint32(0, true) !== FRAME_MAGIC) {
    throw new Error('invalid IPC frame: bad magic');
  }
  const headerLength = view.getUint32(4, true);
  const payloadOffset = 8 + headerLength;
  if (payloadOffset > buffer.byteLength) {
    throw new Error('invalid IPC frame: header exceeds buffer');
  }
  const header = JSON.parse(textDecoder.decode(new Uint8Array(buffer, 8, headerLength))) as H;
  return { header, payloadOffset, payloadLength: buffer.byteLength - payloadOffset };
}

/** Build a frame (the layout of `framing::frame` in Rust) for raw-body requests. */
export function encodeFrame(header: unknown, payloads: Uint8Array[] = []): Uint8Array {
  const json = new TextEncoder().encode(JSON.stringify(header));
  const headerLength = Math.ceil(json.length / 4) * 4;
  const payloadLength = payloads.reduce((n, p) => n + p.byteLength, 0);
  const out = new Uint8Array(8 + headerLength + payloadLength);
  const view = new DataView(out.buffer);
  view.setUint32(0, FRAME_MAGIC, true);
  view.setUint32(4, headerLength, true);
  out.fill(0x20, 8, 8 + headerLength);
  out.set(json, 8);
  let offset = 8 + headerLength;
  for (const p of payloads) {
    out.set(p, offset);
    offset += p.byteLength;
  }
  return out;
}

/** Copy of a frame's payload as a standalone Uint8Array (no header bytes reachable via .buffer). */
export function framePayload(buffer: ArrayBuffer, frame: Frame<unknown>): Uint8Array {
  return new Uint8Array(buffer.slice(frame.payloadOffset));
}

interface PatternHeader {
  revision: number;
  threads: Thread[];
  commands?: number;
}

/** Decode a `pattern` / `preview_pattern` response into the EngineApi `PatternData`. */
export function decodePattern(buffer: ArrayBuffer): PatternData {
  const frame = decodeFrame<PatternHeader>(buffer);
  if (frame.payloadLength % STITCH_RECORD_BYTES !== 0) {
    throw new Error(`invalid stitch buffer: ${frame.payloadLength} bytes is not a multiple of 12`);
  }
  const count = frame.payloadLength / STITCH_RECORD_BYTES;
  if (frame.header.commands !== undefined && frame.header.commands !== count) {
    throw new Error(`invalid stitch buffer: expected ${frame.header.commands} commands, got ${count}`);
  }
  return {
    revision: frame.header.revision,
    threads: frame.header.threads ?? [],
    buffer: buffer.slice(frame.payloadOffset),
  };
}

interface DensityHeader {
  origin: Point;
  cell: number;
  cols: number;
  rows: number;
}

/** Decode a `density_grid` response: `{origin, cell, cols, rows}` + `cols × rows` layer bytes. */
export function decodeDensityGrid(buffer: ArrayBuffer): DensityGrid {
  const frame = decodeFrame<DensityHeader>(buffer);
  const { origin, cell, cols, rows } = frame.header;
  if (frame.payloadLength !== cols * rows) {
    throw new Error(`invalid density grid: ${frame.payloadLength} bytes for ${cols} × ${rows} cells`);
  }
  return { origin, cell, cols, rows, layers: framePayload(buffer, frame) };
}

interface ColorPreviewHeader {
  width_px: number;
  height_px: number;
  palette: string[];
  thread_names: string[];
}

/** Decode a `preview_colors` response: `{width_px, height_px, palette, thread_names}` + PNG. */
export function decodeColorPreview(buffer: ArrayBuffer): ColorPreview {
  const frame = decodeFrame<ColorPreviewHeader>(buffer);
  const h = frame.header;
  return {
    png: framePayload(buffer, frame),
    width_px: h.width_px,
    height_px: h.height_px,
    palette: h.palette ?? [],
    thread_names: h.thread_names ?? [],
  };
}

/**
 * Decode a files frame (`export_roster`, `export_hoopings`): header `{ files: [{ name, length }] }`,
 * payload = the files' bytes one after the other. Each file gets its own standalone bytes.
 */
export function decodeNamedFiles(buffer: ArrayBuffer): NamedFile[] {
  const frame = decodeFrame<{ files: { name: string; length: number }[] }>(buffer);
  let at = frame.payloadOffset;
  const end = frame.payloadOffset + frame.payloadLength;
  return (frame.header.files ?? []).map((f) => {
    if (!(f.length >= 0) || at + f.length > end) throw new Error('invalid files frame: lengths exceed the payload');
    const bytes = new Uint8Array(buffer.slice(at, at + f.length));
    at += f.length;
    return { name: f.name, bytes };
  });
}

/**
 * Normalise a binary IPC result to an ArrayBuffer. Tauri delivers raw responses as
 * ArrayBuffer; the postMessage fallback may deliver a typed array or a number array.
 */
export function toArrayBuffer(value: unknown): ArrayBuffer {
  if (value instanceof ArrayBuffer) return value;
  if (ArrayBuffer.isView(value)) {
    const bytes = new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    return bytes.slice().buffer;
  }
  if (Array.isArray(value)) return Uint8Array.from(value as number[]).buffer;
  throw new Error(`expected binary IPC response, got ${value === null ? 'null' : typeof value}`);
}

const textEncoder = new TextEncoder();

/**
 * A JSON request sent as a raw body (UTF-8 bytes): the Rust side parses it straight into typed
 * arguments, skipping Tauri's intermediate `serde_json::Value` (much faster for large paths).
 * `NaN` / `±Infinity` become `null` (JSON has no such numbers).
 */
export function jsonBody(value: unknown): Uint8Array {
  return textEncoder.encode(JSON.stringify(value));
}

/** Header-safe (ASCII) encoding of any string; decoded by `percent_decode` in Rust. */
export function encodeHeaderValue(value: string): string {
  return encodeURIComponent(value);
}

/** Last path component of a Windows or POSIX path. */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] ?? path;
}

/** Append `.ext` when the chosen file name has no extension. */
export function ensureExtension(path: string, extension: string | undefined): string {
  if (!extension || extension === '*') return path;
  return /\.[^\\/.]+$/.test(baseName(path)) ? path : `${path}.${extension}`;
}
