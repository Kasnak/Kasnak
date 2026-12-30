// EngineApi over Tauri IPC (desktop edition: every feature, no limits).
//
// Tabs (D-39): the Rust side keeps one engine per document. Every document gets its own
// EngineApi object (all calls carry its `doc` id); host, ai and the shared state are common.

import { listen } from '@tauri-apps/api/event';
import type {
  AiApi,
  AutoDigitizeOptions,
  BoolOp,
  ColorPreview,
  Command,
  ConversionRow,
  CutInfo,
  DensityGrid,
  Design,
  DesignStats,
  DocState,
  DocumentChangedEvent,
  EmbInfo,
  EngineApi,
  ExportOptions,
  FabricProfile,
  Features,
  FontInfo,
  FontList,
  FontRef,
  Format,
  GeometryApi,
  GlyphPlacement,
  Hooping,
  HoopingPlan,
  HoopingSettings,
  HostApi,
  ImageInfo,
  ImportReport,
  ImportedChart,
  JoinStyle,
  MachineImportOptions,
  MachineProfile,
  McpApi,
  McpStatus,
  Motif,
  MotifInfo,
  ObjectId,
  Path,
  PatternData,
  Point,
  Polyline,
  Rect,
  RenderOptions,
  ReportRequest,
  SimplifyOptions,
  SimplifyResult,
  ConvertStitchesResult,
  StitchMetrics,
  SvgImportOptions,
  SwatchOptions,
  ThreadChart,
  VectorExportOptions,
  Warning,
} from '@kasnak/engine-api';
import { createDesktopAi } from './ai';
import { MOBILE, createDesktopHost, createMobileHost, type DesktopShared } from './host';
import { call, callBinary } from './ipc';
import {
  DOC_HEADER,
  NAME_HEADER,
  OPTIONS_HEADER,
  decodeColorPreview,
  decodeDensityGrid,
  decodeNamedFiles,
  encodeFrame,
  decodeFrame,
  decodePattern,
  encodeHeaderValue,
  framePayload,
  jsonBody,
} from './frame';

/**
 * Everything, no limits. Optional EngineApi members are offered by presence: the desktop has
 * all of them, including `geometry`, `densityGrid` and `previewColors` (D-46).
 */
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
  /** null on phones and tablets (D-121). */
  ai: AiApi | null;
  mcp: McpApi | null;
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

/**
 * Shaping calls (D-46). Pure: only `outline` reads a document. The others send their arguments
 * as one JSON raw body (`jsonBody`), parsed by Rust straight into typed structs. Numbers that
 * JSON cannot carry (NaN, ±Infinity) arrive as null and the engine rejects them with its own
 * message.
 */
function desktopGeometry(doc: string): GeometryApi {
  return {
    outline: (ids: ObjectId[]) => call<Path>('geometry_outline', { doc, ids }),
    boolean: (op: BoolOp, a: Path, b: Path) => call<Path>('geometry_boolean', jsonBody({ op, a, b })),
    offset: (path: Path, distance: number, join?: JoinStyle) =>
      call<Path>('geometry_offset', jsonBody({ path, distance, join: join ?? null })),
    simplify: (path: Path, tolerance: number) => call<Path>('geometry_simplify', jsonBody({ path, tolerance })),
    breakApart: (path: Path) => call<Path[]>('geometry_break_apart', jsonBody({ path })),
    divide: (paths: Path[], overlap: number) => call<Path[]>('geometry_divide', jsonBody({ paths, overlap })),
    knife: (path: Path, line: Point[], overlap: number) =>
      call<Path[]>('geometry_knife', jsonBody({ path, line, overlap })),
  };
}

/** The EngineApi of document `doc`. */
function documentEngine(doc: string, common: Common): EngineApi {
  const { shared } = common;
  const withDoc = (args: Record<string, unknown> = {}) => ({ doc, ...args });
  const docHeader = { [DOC_HEADER]: encodeHeaderValue(doc) };

  return {
    platform: common.mcp ? 'desktop' : 'mobile',
    features: common.ai ? DESKTOP_FEATURES : { ...DESKTOP_FEATURES, ai: false },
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
    setSelection: common.mcp ? (ids: ObjectId[]) => call<void>('mcp_set_selection', withDoc({ ids })) : undefined,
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
    topPattern: async (command?: Command | null): Promise<PatternData> =>
      decodePattern(await callBinary('top_pattern', withDoc({ command: command ?? null }))),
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
    openFile: (fileName: string, bytes: Uint8Array, options?: MachineImportOptions) =>
      call<ObjectId[]>('open_file', bytes, {
        ...docHeader,
        [NAME_HEADER]: encodeHeaderValue(fileName),
        ...(options ? { [OPTIONS_HEADER]: encodeHeaderValue(JSON.stringify(options)) } : {}),
      }),
    saveKas: async (): Promise<Uint8Array> => {
      const buffer = await callBinary('save_kas', withDoc());
      const frame = decodeFrame<{ revision: number }>(buffer);
      const bytes = framePayload(buffer, frame);
      shared.kasRevisions.set(bytes, { doc, revision: frame.header.revision });
      return bytes;
    },
    exportMachine: async (format: Format, options?: ExportOptions) =>
      new Uint8Array(await callBinary('export_machine', withDoc({ format, options: options ?? null }))),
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

    // waves K1 / K2 (D-46)
    geometry: desktopGeometry(doc),
    densityGrid: async (cell: number): Promise<DensityGrid> =>
      decodeDensityGrid(await callBinary('density_grid', withDoc({ cell }))),
    previewColors: async (image: Uint8Array, options: Partial<AutoDigitizeOptions>): Promise<ColorPreview> =>
      decodeColorPreview(
        await callBinary('preview_colors', image, {
          [OPTIONS_HEADER]: encodeHeaderValue(JSON.stringify(options ?? {})),
        }),
      ),

    // wave K3 (D-49…D-53)
    report: async (request: ReportRequest): Promise<Uint8Array> =>
      new Uint8Array(await callBinary('report', encodeReportRequest(request), docHeader)),
    exportVector: async (options: VectorExportOptions): Promise<Uint8Array> =>
      new Uint8Array(await callBinary('export_vector', withDoc({ options }))),
    importVector: (fileName: string, bytes: Uint8Array, options: Partial<SvgImportOptions>) =>
      call<ObjectId[]>('import_vector', bytes, {
        ...docHeader,
        [NAME_HEADER]: encodeHeaderValue(fileName),
        [OPTIONS_HEADER]: encodeHeaderValue(JSON.stringify(options ?? {})),
      }),
    // Session-wide on the desktop: every open document and every document opened later.
    setUserCharts: (charts: ThreadChart[]) => call<void>('set_user_charts', { charts }),
    upgradeDefaults: () => call<DocState>('upgrade_defaults', withDoc()),
    reduceThreadStacks: (ids: ObjectId[]) => call<DocState>('reduce_thread_stacks', withDoc({ ids })),
    lastImportReport: () => call<ImportReport | null>('last_import_report', withDoc()),
    parseThreadChart: (fileName: string, bytes: Uint8Array) =>
      call<ImportedChart>('parse_thread_chart', bytes, { [NAME_HEADER]: encodeHeaderValue(fileName) }),
    conversionTable: (fromId: string, toId: string) => call<ConversionRow[]>('conversion_table', { fromId, toId }),

    // waves K4 / K5 (D-54…D-61)
    fontInfo: (font: FontRef) => call<FontInfo>('font_info', withDoc({ font })),
    textToObjects: (id: ObjectId) => call<DocState>('text_to_objects', withDoc({ id })),
    breakIntoColumns: (id: ObjectId) => call<DocState>('break_into_columns', withDoc({ id })),
    convertFont: async (fileName: string, bytes: Uint8Array) => {
      const buffer = await callBinary('convert_font', bytes, { [NAME_HEADER]: encodeHeaderValue(fileName) });
      const frame = decodeFrame<{ name: string; notes: string[] }>(buffer);
      return { kasfont: framePayload(buffer, frame), name: frame.header.name, notes: frame.header.notes ?? [] };
    },
    exportRoster: async (format: Format, options: { combined: boolean; colorway?: number | null }) =>
      decodeNamedFiles(await callBinary('export_roster', withDoc({ format, options }))),
    hoopingPlan: (preview?: { hoopings?: Hooping[]; settings?: HoopingSettings }) =>
      call<HoopingPlan>('hooping_plan', withDoc({ preview: preview ?? null })),
    hoopingPattern: async (index: number): Promise<PatternData> =>
      decodePattern(await callBinary('hooping_pattern', withDoc({ index }))),
    glyphLayout: (id: ObjectId) => call<GlyphPlacement[]>('glyph_layout', withDoc({ id })),
    exportHoopings: async (format: Format, options?: ExportOptions) =>
      decodeNamedFiles(await callBinary('export_hoopings', withDoc({ format, options: options ?? null }))),
    splitObjectAt: (id: ObjectId, point: Point) => call<DocState>('split_object_at', withDoc({ id, point })),
    batchApplique: (ids: ObjectId[]) => call<DocState>('batch_applique', withDoc({ ids })),
    builtinMotifs: () => (motifs ??= call<MotifInfo[]>('builtin_motifs').catch((e: unknown) => {
      motifs = null;
      throw e;
    })),
    motifFromObject: (id: ObjectId) => call<Motif>('motif_from_object', withDoc({ id })),

    // wave Z (D-66)
    simplifyDesign: (options: SimplifyOptions) => call<SimplifyResult>('simplify_design', withDoc({ options })),
    convertStitches: (ids: ObjectId[]) => call<ConvertStitchesResult>('convert_stitches', withDoc({ ids })),
    makeSwatches: (id: ObjectId, options: SwatchOptions) => call<Command[]>('make_swatches', withDoc({ id, options })),
    measure: () => call<StitchMetrics>('measure', withDoc()),
    cuts: () => call<CutInfo[]>('cuts', withDoc()),
  };
}

/** Built-in motifs never change during a run: asked once. */
let motifs: Promise<MotifInfo[]> | null = null;

/**
 * The `report` request body: a frame whose header is `{ request, logo, mockup }` (byte lengths, null =
 * none) and whose payload is the logo bytes followed by the mock-up bytes. The images never travel
 * as JSON number arrays.
 */
export function encodeReportRequest(request: ReportRequest): Uint8Array {
  const { logo, mockup_png: mockup, ...rest } = request;
  return encodeFrame(
    { request: rest, logo: logo ? logo.byteLength : null, mockup: mockup ? mockup.byteLength : null },
    [logo ?? new Uint8Array(), mockup ?? new Uint8Array()],
  );
}

/**
 * Create the desktop engine adapter for the active document (the first one at startup; after
 * a page reload the document the UI had open). Further tabs come from `createDocument()`.
 */
export async function createDesktopEngine(mobile = MOBILE): Promise<EngineApi> {
  const [doc] = await documentIds();
  if (!doc) throw new Error('the engine has no open document');
  const shared: DesktopShared = { kasRevisions: new WeakMap(), activeDoc: doc };
  const common: Common = mobile
    ? { shared, host: createMobileHost(shared), ai: null, mcp: null }
    : { shared, host: createDesktopHost(shared), ai: createDesktopAi(), mcp: createDesktopMcp() };
  return documentEngine(doc, common);
}
