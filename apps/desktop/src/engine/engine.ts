// EngineApi over Tauri IPC (desktop edition: every feature, no limits).

import type {
  AutoDigitizeOptions,
  Command,
  Design,
  DesignStats,
  DocState,
  EngineApi,
  FabricProfile,
  Features,
  FontList,
  Format,
  ImageInfo,
  MachineProfile,
  ObjectId,
  PatternData,
  Point,
  Polyline,
  Rect,
  RenderOptions,
  SvgImportOptions,
  ThreadChart,
  Warning,
} from '@kasnak/engine-api';
import { createDesktopAi } from './ai';
import { createDesktopHost, type KasRevisions } from './host';
import { call, callBinary } from './ipc';
import {
  NAME_HEADER,
  OPTIONS_HEADER,
  decodeFrame,
  decodePattern,
  encodeHeaderValue,
  framePayload,
} from './frame';

export const DESKTOP_FEATURES: Features = Object.freeze({
  ai: true,
  autoDigitize: true,
  systemFonts: true,
  realisticRender: true,
  advancedStitches: true,
  productionSheet: true,
  maxStitches: null,
  maxObjects: null,
});

/** Create the desktop engine adapter. Cheap; the engine itself lives in the Rust process. */
export function createDesktopEngine(): EngineApi {
  const kasRevisions: KasRevisions = new WeakMap();

  return {
    platform: 'desktop',
    features: DESKTOP_FEATURES,
    host: createDesktopHost(kasRevisions),
    ai: createDesktopAi(),

    // document
    state: () => call<DocState>('state'),
    design: () => call<Design>('design'),
    newDesign: () => call<DocState>('new_design'),
    apply: (command: Command) => call<DocState>('apply', { command }),
    undo: () => call<DocState>('undo'),
    redo: () => call<DocState>('redo'),
    autoSequence: () => call<DocState>('auto_sequence'),

    // stitches & analysis
    pattern: async (): Promise<PatternData> => decodePattern(await callBinary('pattern')),
    previewPattern: async (command: Command): Promise<PatternData> =>
      decodePattern(await callBinary('preview_pattern', { command })),
    objectStitches: (id: ObjectId) => callBinary('object_stitches', { id }),
    objectOutlines: (id: ObjectId) => call<Polyline[]>('object_outlines', { id }),
    objectBounds: () => call<Record<ObjectId, Rect>>('object_bounds'),
    hitTest: (point: Point, tolerance: number) => call<ObjectId | null>('hit_test', { point, tolerance }),
    objectsInRect: (rect: Rect) => call<ObjectId[]>('objects_in_rect', { rect }),
    stats: () => call<DesignStats>('stats'),
    validate: () => call<Warning[]>('validate'),

    // catalogs
    machines: () => call<MachineProfile[]>('machines'),
    fabrics: () => call<FabricProfile[]>('fabrics'),
    threadCharts: () => call<ThreadChart[]>('thread_charts'),
    fonts: () => call<FontList>('fonts'),

    // files
    openFile: (fileName: string, bytes: Uint8Array) =>
      call<ObjectId[]>('open_file', bytes, { [NAME_HEADER]: encodeHeaderValue(fileName) }),
    saveKas: async (): Promise<Uint8Array> => {
      const buffer = await callBinary('save_kas');
      const frame = decodeFrame<{ revision: number }>(buffer);
      const bytes = framePayload(buffer, frame);
      kasRevisions.set(bytes, frame.header.revision);
      return bytes;
    },
    exportMachine: async (format: Format) => new Uint8Array(await callBinary('export_machine', { format })),
    renderPng: async (options: Partial<RenderOptions>) =>
      new Uint8Array(await callBinary('render_png', { options })),
    importSvg: (svg: string, options: Partial<SvgImportOptions>) =>
      call<ObjectId[]>('import_svg', { svg, options }),
    autoDigitize: (image: Uint8Array, options: Partial<AutoDigitizeOptions>) =>
      call<ObjectId[]>('auto_digitize', image, {
        [OPTIONS_HEADER]: encodeHeaderValue(JSON.stringify(options)),
      }),
    analyzeImage: (image: Uint8Array) => call<ImageInfo>('analyze_image', image),
  };
}
