// Personalisation mode (LT-23), engine side: one template design in the page's document, the
// name list stored in it (`set_roster`), per-name numbers and previews computed in a scratch
// document (never shown as a tab), export through `exportRoster`.

import {
  FORMATS,
  type Design,
  type EngineApi,
  type Format,
  type NamedFile,
  type PatternData,
  type Roster,
} from '@kasnak/engine-api';
import { fieldsOf, makeFieldsCommand, rosterOf, rowCommand, rowKey, storedRoster, type Field } from './model';

/** Numbers of one name: from the scratch document's planned pattern and stats. */
export interface RowStats {
  stitches: number;
  seconds: number;
  /** Error name ('LimitError' for designs over the web limits) and message, when it fails. */
  error?: { name: string; message: string };
}

/** A template the editor saved (host setting `ui.templates`, see docs/ui.md §17). */
export interface StoredTemplate {
  id: string;
  name: string;
  kas: string;
  preview: string | null;
}

export const TEMPLATES_SETTING = 'ui.templates';

function errorOf(e: unknown): { name: string; message: string } {
  if (e instanceof Error) return { name: e.name || 'Error', message: e.message };
  return { name: 'Error', message: String(e) };
}

export class PersonaliseSession {
  design: Design | null = null;
  fileName = '';
  roster: Roster = { columns: [], rows: [] };
  fields: Field[] = [];
  private scratch: Promise<EngineApi | null> | null = null;
  private queue: Promise<unknown> = Promise.resolve();
  private readonly stats = new Map<string, RowStats>();
  private generation = 0;

  constructor(readonly engine: EngineApi) {}

  /** Open a `.kas` template: replaces the page's document. */
  async open(fileName: string, bytes: Uint8Array): Promise<void> {
    const name = /\.kas$/i.test(fileName) ? fileName : `${fileName || 'design'}.kas`;
    await this.engine.openFile(name, bytes);
    this.fileName = name;
    await this.reload();
  }

  /** Re-read the design and start a fresh scratch copy (after the fields changed). */
  async reload(): Promise<void> {
    this.design = await this.engine.design();
    this.fields = fieldsOf(this.design);
    this.roster = rosterOf(this.design);
    this.generation++;
    this.stats.clear();
    const old = this.scratch;
    this.scratch = null;
    if (old) void old.then((d) => d?.closeDocument?.()).catch(() => undefined);
  }

  /** Turn the design's plain texts into name fields (one undo step). */
  async makeFields(): Promise<boolean> {
    if (!this.design) return false;
    const cmd = makeFieldsCommand(this.design);
    if (!cmd) return false;
    await this.engine.apply(cmd);
    await this.reload();
    return true;
  }

  /** Store the list in the design (empty rows dropped). */
  async saveRoster(roster: Roster): Promise<void> {
    this.roster = roster;
    const stored = storedRoster(roster);
    const current = this.design?.roster ?? null;
    if (JSON.stringify(stored) === JSON.stringify(current)) return;
    await this.engine.apply({ type: 'set_roster', roster: stored });
    if (this.design) this.design = { ...this.design, roster: stored };
  }

  /** Cached numbers of row `row`, if known. */
  cachedStats(row: number): RowStats | undefined {
    return this.stats.get(rowKey(this.roster, row));
  }

  /** The scratch document holding a copy of the template (created on first use). */
  private scratchDoc(): Promise<EngineApi | null> {
    if (this.scratch) return this.scratch;
    const create = this.engine.createDocument;
    this.scratch = (async () => {
      if (!create) return null;
      const doc = await create.call(this.engine);
      const kas = await this.engine.saveKas();
      await doc.openFile(this.fileName || 'template.kas', kas);
      return doc;
    })().catch(() => null);
    return this.scratch;
  }

  /** Run `job` after the jobs before it (the scratch document does one name at a time). */
  private enqueue<T>(job: () => Promise<T>): Promise<T> {
    const run = this.queue.then(job, job);
    this.queue = run.catch(() => undefined);
    return run;
  }

  /**
   * Plan row `row` in the scratch document: its pattern (for the preview) and its numbers. Without
   * scratch documents the page's document previews the row (stitch count only).
   */
  rowResult(row: number): Promise<{ pattern: PatternData | null; stats: RowStats }> {
    const design = this.design;
    const roster = this.roster;
    const generation = this.generation;
    return this.enqueue(async () => {
      if (!design) return { pattern: null, stats: { stitches: 0, seconds: 0 } };
      const cmd = rowCommand(design, roster, row);
      const key = rowKey(roster, row);
      const doc = await this.scratchDoc();
      let pattern: PatternData | null = null;
      let stats: RowStats;
      try {
        if (doc) {
          if (cmd) await doc.apply(cmd);
          try {
            const [s, p] = await Promise.all([doc.stats(), doc.pattern()]);
            pattern = p;
            stats = { stitches: s.stitch_count, seconds: s.estimated_seconds };
          } finally {
            if (cmd) await doc.undo();
          }
        } else {
          pattern = cmd ? await this.engine.previewPattern(cmd) : await this.engine.pattern();
          stats = { stitches: countStitches(pattern.buffer), seconds: NaN };
        }
      } catch (e) {
        stats = { stitches: 0, seconds: 0, error: errorOf(e) };
      }
      if (generation === this.generation) this.stats.set(key, stats);
      return { pattern, stats };
    });
  }

  /** Machine formats to offer: the design's machine's writable formats (preferred first), else all. */
  async formats(): Promise<Format[]> {
    const writable = FORMATS.map((f) => f.id);
    try {
      const machines = await this.engine.machines();
      const m = machines.find((x) => x.id === this.design?.settings.machine);
      const own = (m?.formats ?? []).map((f) => f.toLowerCase()).filter((f): f is Format => writable.includes(f as Format));
      return own.length ? [...own, ...writable.filter((f) => !own.includes(f))] : writable;
    } catch {
      return writable;
    }
  }

  /** The roster files (one per name, or one with stops between the names). */
  async export(format: Format, combined: boolean): Promise<NamedFile[]> {
    const exportRoster = this.engine.exportRoster;
    if (!exportRoster) throw new Error('This engine cannot export name lists.');
    await this.saveRoster(this.roster);
    return exportRoster.call(this.engine, format, { combined });
  }

  /** Templates the editor saved in this browser. */
  async templates(): Promise<StoredTemplate[]> {
    try {
      const list = await this.engine.host.loadSetting<StoredTemplate[]>(TEMPLATES_SETTING);
      return Array.isArray(list) ? list.filter((x) => x && typeof x.kas === 'string' && typeof x.name === 'string') : [];
    } catch {
      return [];
    }
  }

  /** Free the scratch document. */
  async dispose(): Promise<void> {
    const s = this.scratch;
    this.scratch = null;
    const doc = await s?.catch(() => null);
    await doc?.closeDocument?.().catch(() => undefined);
  }
}

/** Needle drops in a 12-byte stitch buffer (kind 0). */
export function countStitches(buffer: ArrayBuffer): number {
  const u = new Uint32Array(buffer, 0, Math.floor(buffer.byteLength / 12) * 3);
  let n = 0;
  for (let i = 2; i < u.length; i += 3) if ((u[i] & 0xff) === 0) n++;
  return n;
}
