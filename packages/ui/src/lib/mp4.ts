// An MP4 file from the browser's own H.264 encoder (WebCodecs): one video track, all pictures equally long.
// The boxes follow ISO/IEC 14496-12 (the file) and 14496-15 (`avcC`). `moov` comes first, so a player can start early.

const u16 = (...n: number[]) => n.flatMap((v) => [(v >>> 8) & 255, v & 255]);
const u32 = (...n: number[]) => n.flatMap((v) => [(v >>> 24) & 255, (v >>> 16) & 255, (v >>> 8) & 255, v & 255]);
const text = (s: string) => [...s].map((c) => c.charCodeAt(0));

function join(parts: ArrayLike<number>[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}
const box = (type: string, ...parts: ArrayLike<number>[]) => join([u32(8 + parts.reduce((n, p) => n + p.length, 0)), text(type), ...parts]);

/** Colour names of WebCodecs → the numbers of ISO/IEC 23091-2; without them players guess, and threads change colour. */
const COLOR: Record<string, number> = { rgb: 0, bt709: 1, bt470bg: 5, smpte170m: 6, 'iec61966-2-1': 13 };

export interface Mp4Track {
  width: number;
  height: number;
  fps: number;
  /** The `avcC` record: `decoderConfig.description` of the encoder. */
  avcC: Uint8Array;
  color?: VideoColorSpaceInit;
  samples: { data: Uint8Array; key: boolean }[];
}

export function mp4File({ width, height, fps, avcC, color, samples }: Mp4Track): Uint8Array {
  const n = samples.length;
  const matrix = u32(0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000);
  const named = (name: string | null | undefined) => COLOR[name ?? ''] ?? 2; // 2 = not said
  const colr = box('colr', text('nclx'), u16(named(color?.primaries), named(color?.transfer), named(color?.matrix)), [color?.fullRange ? 128 : 0]);
  const avc1 = box('avc1', u32(0), u16(0, 1), u32(0, 0, 0, 0), u16(width, height), u32(0x480000, 0x480000, 0), u16(1), new Uint8Array(32), u16(24, 0xffff), box('avcC', avcC), colr);
  const moov = (offset: number) => {
    const stbl = box(
      'stbl',
      box('stsd', u32(0, 1), avc1),
      box('stts', u32(0, 1, n, 1)),
      box('stss', u32(0, samples.filter((s) => s.key).length), u32(...samples.flatMap((s, i) => (s.key ? [i + 1] : [])))),
      box('stsc', u32(0, 1, 1, n, 1)),
      box('stsz', u32(0, 0, n), u32(...samples.map((s) => s.data.length))),
      box('stco', u32(0, 1, offset)),
    );
    const minf = box('minf', box('vmhd', u32(1, 0, 0)), box('dinf', box('dref', u32(0, 1), box('url ', u32(1)))), stbl);
    const mdia = box('mdia', box('mdhd', u32(0, 0, 0, fps, n), u16(0x55c4, 0)), box('hdlr', u32(0, 0), text('vide'), u32(0, 0, 0), [0]), minf);
    return box(
      'moov',
      box('mvhd', u32(0, 0, 0, fps, n, 0x10000), u16(0x100, 0), u32(0, 0), matrix, u32(0, 0, 0, 0, 0, 0, 2)),
      box('trak', box('tkhd', u32(3, 0, 0, 1, 0, n, 0, 0), u16(0, 0, 0, 0), matrix, u32(width * 0x10000, height * 0x10000)), mdia),
    );
  };
  const ftyp = box('ftyp', text('isom'), u32(0x200), text('isomiso2avc1mp41'));
  const start = ftyp.length + moov(0).length + 8; // the offset does not change the length
  return join([ftyp, moov(start), box('mdat', ...samples.map((s) => s.data))]);
}

/** Takes one picture after the other; `add` waits until the encoder has room, so none is lost. */
export function mp4Writer(config: VideoEncoderConfig, fps: number) {
  const samples: Mp4Track['samples'] = [];
  let decoder: VideoDecoderConfig | undefined;
  let failed: unknown;
  let count = 0;
  let full = false;
  const encoder = new VideoEncoder({
    output: (chunk, meta) => {
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      samples.push({ data, key: chunk.type === 'key' });
      decoder ??= meta?.decoderConfig;
    },
    error: (e) => (failed = e),
  });
  encoder.configure(config);
  return {
    async add(canvas: HTMLCanvasElement): Promise<void> {
      const frame = new VideoFrame(canvas, { timestamp: Math.round((count * 1e6) / fps), duration: Math.round(1e6 / fps) });
      full = !!frame.colorSpace.fullRange;
      encoder.encode(frame, { keyFrame: count++ % (fps * 2) === 0 });
      frame.close();
      while (!failed && encoder.encodeQueueSize > 2) await new Promise((r) => setTimeout(r, 4));
      if (failed) throw failed;
    },
    async end(): Promise<Uint8Array> {
      await encoder.flush();
      const d = decoder?.description;
      if (failed || !d || samples.length !== count) throw failed ?? new Error('the encoder gave no video');
      const avcC = ArrayBuffer.isView(d) ? new Uint8Array(d.buffer, d.byteOffset, d.byteLength) : new Uint8Array(d);
      const c = decoder?.colorSpace;
      // an iPhone calls its video full range although it is not; its pictures say nothing about their colours
      const color = { primaries: c?.primaries, transfer: c?.transfer, matrix: c?.matrix, fullRange: full && c?.fullRange };
      return mp4File({ width: config.width, height: config.height, fps, avcC, color, samples });
    },
    close(): void {
      if (encoder.state !== 'closed') encoder.close();
    },
  };
}

/** Settings with which this device really makes a video of this size (it says yes to more than it can do); null = none. */
export async function mp4Config(width: number, height: number, fps: number): Promise<VideoEncoderConfig | null> {
  if (typeof VideoEncoder === 'undefined') return null;
  const canvas = Object.assign(document.createElement('canvas'), { width, height });
  canvas.getContext('2d')?.fillRect(0, 0, width, height);
  for (const hardwareAcceleration of ['no-preference', 'prefer-software'] as const) {
    // Constrained Baseline 4.0: every phone plays it, and its pictures come out in the order they went in.
    const config: VideoEncoderConfig = { codec: 'avc1.42E028', width, height, framerate: fps, bitrate: width * height * 8, hardwareAcceleration };
    let writer: ReturnType<typeof mp4Writer> | undefined;
    try {
      writer = mp4Writer(config, fps);
      const late = new Promise<never>((_, fail) => setTimeout(() => fail(new Error('the encoder does not answer')), 5000));
      await Promise.race([writer.add(canvas).then(() => writer!.end()), late]);
      return config;
    } catch {
      /* the next one */
    } finally {
      writer?.close();
    }
  }
  return null;
}
