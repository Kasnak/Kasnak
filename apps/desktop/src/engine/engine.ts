// EngineApi over Tauri IPC (desktop edition: every feature, no limits).
//
// Tabs (D-39): the Rust side keeps one engine per document. Every document gets its own
// EngineApi object (all calls carry its `doc` id); host, ai and the shared state are common.

import { listen } from '@tauri-apps/api/event';
import type {
  AiApi,
  AutoDigitizeOptions,
  Command,
  Design,
  DesignStats,
  DocState,
  DocumentChangedEvent,
  EmbInfo,
  EngineApi,
  FabricProfile,
  Features,
  FontList,
  Format,
  HostApi,
  ImageInfo,
  MachineProfile,
  McpApi,
  McpStatus,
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
import { createDesktopHost, type DesktopShared } from './host';
import { call, callBinary } from './ipc';
import {
  DOC_HEADER,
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

interface Common {
  shared: DesktopShared;
  host: HostApi;
  ai: AiApi;
  mcp: McpApi;
}

/** Event the Rust side emits when an MCP tool (or another outside source) changed a document. */
export const DOCUMENT_CHANGED_EVENT = 'kasnak://document-changed';

/** Open document ids, active first. */
async function documentIds(): Promise<string[]> {
  const list = await call<{ documents: string[]; active: string }>('document_list');
  const rest = list.documents.filter((id) => id !== list.active);
  return list.documents.includes(list.active) ? [list.active, ...rest] : rest;
}

function createDesktopMcp(): McpApi {
  return {
    status: () => call<McpStatus>('mcp_status'),
    setEnabled: (enabled: boolean) => call<McpStatus>('mcp_set_enabled', { enabled }),
    regenerateToken: () => call<McpStatus>('mcp_regenerate_token'),
  };
}

interface EmbHeader {
  title: string | null;
  author: string | null;
  subject: string | null;
  comments: string | null;
  hasPreview: boolean;
}

/** The EngineApi of document `doc`. */
function documentEngine(doc: string, common: Common): EngineApi {
  const { shared } = common;
  const withDoc = (args: Record<string, unknown> = {}) => ({ doc, ...args });
  const docHeader = { [DOC_HEADER]: encodeHeaderValue(doc) };

  return {
    platform: 'desktop',
    features: DESKTOP_FEATURES,
    host: common.host,
    ai: common.ai,
    mcp: common.mcp,
    onDocumentChanged(listener: (event: DocumentChangedEvent) => void): () => void {
      let active = true;
      const unlisten = listen<DocumentChangedEvent & { doc: string }>(DOCUMENT_CHANGED_EVENT, (event) => {
        const { doc: target, revision, source, label } = event.payload;
        if (active && target === doc) listener({ revision, source, label });
      });
      return () => {
        active = false;
        void unlisten.then((stop) => stop()).catch(() => undefined);
      };
    },
    // tabs
    documentId: doc,
    listDocuments: async () => (await documentIds()).map((id) => documentEngine(id, common)),
    setSelection: (ids: ObjectId[]) => call<void>('mcp_set_selection', withDoc({ ids })),
    createDocument: async () => documentEngine(await call<string>('create_document'), common),
    activate: async () => {
      await call<void>('activate_document', withDoc());
      shared.activeDoc = doc;
    },
    closeDocument: () => call<void>('close_document', withDoc()),

    // document
    state: () => call<DocState>('state', withDoc()),
    design: () => call<Design>('design', withDoc()),
    newDesign: () => call<DocState>('new_design', withDoc()),
    apply: (command: Command) => call<DocState>('apply', withDoc({ command })),
    undo: () => call<DocState>('undo', withDoc()),
    redo: () => call<DocState>('redo', withDoc()),
    autoSequence: () => call<DocState>('auto_sequence', withDoc()),

    // stitches & analysis
    pattern: async (): Promise<PatternData> => decodePattern(await callBinary('pattern', withDoc())),
    previewPattern: async (command: Command): Promise<PatternData> =>
      decodePattern(await callBinary('preview_pattern', withDoc({ command }))),
    objectStitches: (id: ObjectId) => callBinary('object_stitches', withDoc({ id })),
    objectOutlines: (id: ObjectId) => call<Polyline[]>('object_outlines', withDoc({ id })),
    objectBounds: () => call<Record<ObjectId, Rect>>('object_bounds', withDoc()),
    hitTest: (point: Point, tolerance: number) =>
      call<ObjectId | null>('hit_test', withDoc({ point, tolerance })),
    objectsInRect: (rect: Rect) => call<ObjectId[]>('objects_in_rect', withDoc({ rect })),
    stats: () => call<DesignStats>('stats', withDoc()),
    validate: () => call<Warning[]>('validate', withDoc()),

    // catalogs
    machines: () => call<MachineProfile[]>('machines'),
    fabrics: () => call<FabricProfile[]>('fabrics'),
    threadCharts: () => call<ThreadChart[]>('thread_charts'),
    fonts: () => call<FontList>('fonts'),

    // files
    openFile: (fileName: string, bytes: Uint8Array) =>
      call<ObjectId[]>('open_file', bytes, { ...docHeader, [NAME_HEADER]: encodeHeaderValue(fileName) }),
    saveKas: async (): Promise<Uint8Array> => {
      const buffer = await callBinary('save_kas', withDoc());
      const frame = decodeFrame<{ revision: number }>(buffer);
      const bytes = framePayload(buffer, frame);
      shared.kasRevisions.set(bytes, { doc, revision: frame.header.revision });
      return bytes;
    },
    exportMachine: async (format: Format) =>
      new Uint8Array(await callBinary('export_machine', withDoc({ format }))),
    renderPng: async (options: Partial<RenderOptions>) =>
      new Uint8Array(await callBinary('render_png', withDoc({ options }))),
    importSvg: (svg: string, options: Partial<SvgImportOptions>) =>
      call<ObjectId[]>('import_svg', withDoc({ svg, options })),
    autoDigitize: (image: Uint8Array, options: Partial<AutoDigitizeOptions>) =>
      call<ObjectId[]>('auto_digitize', image, {
        ...docHeader,
        [OPTIONS_HEADER]: encodeHeaderValue(JSON.stringify(options)),
      }),
    analyzeImage: (image: Uint8Array) => call<ImageInfo>('analyze_image', image),
    readEmb: async (bytes: Uint8Array): Promise<EmbInfo> => {
      const buffer = await callBinary('read_emb', bytes);
      const frame = decodeFrame<EmbHeader>(buffer);
      const h = frame.header;
      return {
        title: h.title,
        author: h.author,
        subject: h.subject,
        comments: h.comments,
        previewJpeg: h.hasPreview ? framePayload(buffer, frame) : null,
      };
    },

    // tracing backdrop (D-36)
    putAsset: (bytes: Uint8Array, fileName: string) =>
      call<string>('put_asset', bytes, { ...docHeader, [NAME_HEADER]: encodeHeaderValue(fileName) }),
    getAsset: async (name: string) => new Uint8Array(await callBinary('get_asset', withDoc({ name }))),
    digitizeBackdropRegion: (point: Point, options: Partial<AutoDigitizeOptions> & { tolerance?: number }) =>
      call<ObjectId[]>('digitize_backdrop_region', withDoc({ point, options })),
  };
}

/**
 * Create the desktop engine adapter for the active document (the first one at startup; after
 * a page reload the document the UI had open). Further tabs come from `createDocument()`.
 */
export async function createDesktopEngine(): Promise<EngineApi> {
  const [doc] = await documentIds();
  if (!doc) throw new Error('the engine has no open document');
  const shared: DesktopShared = { kasRevisions: new WeakMap(), activeDoc: doc };
  const common: Common = { shared, host: createDesktopHost(shared), ai: createDesktopAi(), mcp: createDesktopMcp() };
  return documentEngine(doc, common);
}
