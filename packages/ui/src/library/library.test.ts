// ui-library (K3): pure logic — filters, fit, search, sort, virtual grid, selection, CSV, paths,
// thumbnails queue, import options, backup merge, templates, USB targets.

import { describe, expect, it, vi } from 'vitest';
import {
  activeFilterCount,
  csvSeparator,
  defaultPage,
  DEFAULT_FILTERS,
  filterEntries,
  fitsHoop,
  folderName,
  folderOf,
  formatsIn,
  fromBase64,
  gridWindow,
  isUnder,
  joinPath,
  libraryCsv,
  normalizeText,
  rangeSelect,
  safeFolder,
  samePath,
  sanitizeFilters,
  scrollToRow,
  sortEntries,
  toBase64,
  CSV_COLUMNS,
  type CsvColumn,
} from './model';
import { fakeEntries, fakeEntry } from './fakeLibrary';
import { ThumbnailCache } from './thumbs';
import { changesFile, describeOptions, engineOptions, isKnownUnreadable, KEEP_AS_IS, reportHasNews, reportSummary, sanitizeImportPrefs } from './importOptions';
import { createI18n } from '../i18n';
import { BACKUP_ASSETS, BackupError, parseBackup } from './backup';
import { sanitizeTemplates } from './templates';
import { sanitizeUsbTargets } from './usb';
import { sanitizeLibraryPrefs } from './state';

const headers = Object.fromEntries(CSV_COLUMNS.map((c) => [c, c.toUpperCase()])) as Record<CsvColumn, string>;

describe('fits my hoop (LB-02)', () => {
  it('rectangles, turned 90°, oval hoops', () => {
    const hoop = { width: 130, height: 180 };
    expect(fitsHoop(120, 170, hoop, false)).toBe(true);
    expect(fitsHoop(170, 120, hoop, false)).toBe(false);
    expect(fitsHoop(170, 120, hoop, true)).toBe(true);
    expect(fitsHoop(130, 180, hoop, false)).toBe(true); // exactly the field
    expect(fitsHoop(131, 180, hoop, true)).toBe(false);
    // oval 100 × 100: a 70 × 70 box has corners at r = 49.5 → fits; 72 × 72 → corners at 50.9 → no
    const oval = { width: 100, height: 100, shape: 'oval' as const };
    expect(fitsHoop(70, 70, oval, false)).toBe(true);
    expect(fitsHoop(72, 72, oval, false)).toBe(false);
    expect(fitsHoop(98, 10, oval, false)).toBe(true);
    expect(fitsHoop(10, 98, { width: 100, height: 60, shape: 'oval' }, false)).toBe(false);
    expect(fitsHoop(10, 98, { width: 100, height: 60, shape: 'oval' }, true)).toBe(true);
    expect(fitsHoop(10, 10, { width: 0, height: 0 }, true)).toBe(false);
  });
});

describe('search and filters (LB-02)', () => {
  const entries = [
    fakeEntry('C:\\Designs\\Çiçek bahçesi.pes', { width_mm: 90, height_mm: 90, stitch_count: 8000, color_count: 3, threads: [{ color: '#1f3a93', name: 'Navy', brand: 'Madeira', code: '1243' }] }),
    fakeEntry('C:\\Designs\\Roses\\Rose big.dst', { width_mm: 200, height_mm: 120, stitch_count: 52000, color_count: 9 }),
    fakeEntry('C:\\Designs\\Roses\\Rose small.kas', { width_mm: 60, height_mm: 40, stitch_count: 4000, color_count: 1 }),
    fakeEntry('D:\\Other\\Logo.jef', { width_mm: null, height_mm: null, stitch_count: null, color_count: null, error: 'bad file' }),
  ];
  it('normalises accents and the Turkish dotless i', () => {
    expect(normalizeText('ÇİÇEK Işık')).toBe('cicek isik');
    expect(filterEntries(entries, 'cicek', DEFAULT_FILTERS, null).map((e) => e.name)).toEqual(['Çiçek bahçesi']);
    expect(filterEntries(entries, 'ÇİÇEK', DEFAULT_FILTERS, null)).toHaveLength(1);
  });
  it('matches folder, format and thread names / codes; all words must match', () => {
    expect(filterEntries(entries, 'roses', DEFAULT_FILTERS, null)).toHaveLength(2);
    expect(filterEntries(entries, 'rose dst', DEFAULT_FILTERS, null).map((e) => e.name)).toEqual(['Rose big']);
    expect(filterEntries(entries, 'navy', DEFAULT_FILTERS, null)).toHaveLength(1);
    expect(filterEntries(entries, '1243', DEFAULT_FILTERS, null)).toHaveLength(1);
    expect(filterEntries(entries, '  ', DEFAULT_FILTERS, null)).toHaveLength(4);
  });
  it('formats, colours, stitches, folder and hoop', () => {
    const f = (patch: Partial<typeof DEFAULT_FILTERS>, hoop: { width: number; height: number } | null = null) => filterEntries(entries, '', { ...DEFAULT_FILTERS, ...patch }, hoop).map((e) => e.name);
    expect(f({ formats: ['pes', 'kas'] })).toEqual(['Çiçek bahçesi', 'Rose small']);
    expect(f({ colors: '1' })).toEqual(['Rose small']);
    expect(f({ colors: '3' })).toEqual(['Çiçek bahçesi', 'Rose small']);
    expect(f({ colors: 'many' })).toEqual(['Rose big']);
    expect(f({ stitches: '5000' })).toEqual(['Rose small']);
    expect(f({ stitches: 'more' })).toEqual(['Rose big']);
    expect(f({ folder: 'C:\\Designs\\Roses\\' })).toEqual(['Rose big', 'Rose small']);
    // unknown sizes never "fit"
    expect(f({}, { width: 100, height: 100 })).toEqual(['Çiçek bahçesi', 'Rose small']);
    expect(f({ rotate: false }, { width: 210, height: 110 })).toEqual(['Çiçek bahçesi', 'Rose small']);
    expect(f({ rotate: true }, { width: 130, height: 210 })).toEqual(['Çiçek bahçesi', 'Rose big', 'Rose small']);
    expect(activeFilterCount({ ...DEFAULT_FILTERS, formats: ['pes'], colors: '3' })).toBe(2);
  });
  it('sorts with unknown values last and stable names', () => {
    expect(sortEntries(entries, 'stitches', false).map((e) => e.name)).toEqual(['Rose small', 'Çiçek bahçesi', 'Rose big', 'Logo']);
    expect(sortEntries(entries, 'stitches', true).map((e) => e.name)).toEqual(['Rose big', 'Çiçek bahçesi', 'Rose small', 'Logo']);
    expect(sortEntries(entries, 'size', false)[0].name).toBe('Rose small');
    expect(sortEntries(entries, 'format', false).map((e) => e.ext)).toEqual(['dst', 'jef', 'kas', 'pes']);
    expect(sortEntries(entries, 'name', false).map((e) => e.name)).toEqual(['Çiçek bahçesi', 'Logo', 'Rose big', 'Rose small']);
    // numeric collation: "Design 2" before "Design 10"
    const named = [fakeEntry('C:\\a\\Design 10.pes'), fakeEntry('C:\\a\\Design 2.pes')];
    expect(sortEntries(named, 'name', false).map((e) => e.name)).toEqual(['Design 2', 'Design 10']);
    expect(formatsIn(entries).map((x) => x.ext).sort()).toEqual(['dst', 'jef', 'kas', 'pes']);
  });
  it('sanitises stored filters and prefs', () => {
    expect(sanitizeFilters({ formats: ['pes', 'PES', 7, 'x'.repeat(20)], colors: 'lots', rotate: 'yes', stitches: '20000' })).toEqual({ ...DEFAULT_FILTERS, formats: ['pes'], stitches: '20000' });
    expect(sanitizeFilters(null)).toBe(DEFAULT_FILTERS);
    const p = sanitizeLibraryPrefs({ width: 5000, tile: 'xl', layout: 'list', sort: 'stitches', desc: true });
    expect(p).toMatchObject({ width: 640, tile: 'm', layout: 'list', sort: 'stitches', desc: true });
  });
  it('filters 10,000 designs in well under a frame', () => {
    const many = fakeEntries(10_000);
    filterEntries(many, 'design 12', DEFAULT_FILTERS, null); // warm the search cache
    const t0 = performance.now();
    const hits = filterEntries(many, 'design 12', { ...DEFAULT_FILTERS, formats: ['pes', 'dst'], colors: '6' }, { width: 130, height: 180 });
    const sorted = sortEntries(many, 'stitches', true);
    const ms = performance.now() - t0;
    expect(hits.length).toBeGreaterThan(0);
    expect(sorted).toHaveLength(10_000);
    expect(ms).toBeLessThan(250);
  });
});

describe('virtual grid', () => {
  it('computes columns, stretched tiles and the visible rows', () => {
    const w = gridWindow({ width: 1000, height: 600, scrollTop: 0, count: 10_000, minTile: 148, gap: 10, pad: 10, caption: 50 });
    expect(w.cols).toBe(6); // (980 + 10) / 158
    expect(w.tile).toBeCloseTo((980 - 50) / 6);
    expect(w.rows).toBe(Math.ceil(10_000 / 6));
    expect(w.first).toBe(0);
    // ~3 rows on screen + overscan 2
    expect(w.last).toBeLessThan(8);
    const down = gridWindow({ width: 1000, height: 600, scrollTop: 50_000, count: 10_000, minTile: 148, gap: 10, pad: 10, caption: 50 });
    expect(down.first).toBeGreaterThan(200);
    expect((down.last - down.first + 1) * down.cols).toBeLessThan(80); // never thousands of tiles
    const list = gridWindow({ width: 800, height: 400, scrollTop: 0, count: 3, minTile: 0, gap: 10, pad: 10, caption: 0, fixedRow: 44 });
    expect(list.cols).toBe(1);
    expect(list.last).toBe(2);
    expect(gridWindow({ width: 300, height: 300, scrollTop: 0, count: 0, minTile: 100, gap: 10, pad: 10, caption: 50 }).last).toBe(-1);
    expect(gridWindow({ width: 50, height: 300, scrollTop: 0, count: 5, minTile: 100, gap: 10, pad: 10, caption: 50 }).cols).toBe(1);
  });
  it('scrolls a row into view only when needed', () => {
    expect(scrollToRow(0, 100, 10, 0, 300)).toBeNull();
    expect(scrollToRow(5, 100, 10, 0, 300)).toBe(10 + 600 - 300 + 10);
    expect(scrollToRow(1, 100, 10, 500, 300)).toBe(100);
  });
  it('range selection', () => {
    const order = ['a', 'b', 'c', 'd'];
    expect(rangeSelect(order, 'b', 'd')).toEqual(['b', 'c', 'd']);
    expect(rangeSelect(order, 'd', 'b')).toEqual(['b', 'c', 'd']);
    expect(rangeSelect(order, null, 'c')).toEqual(['c']);
    expect(rangeSelect(order, 'gone', 'c')).toEqual(['c']);
    expect(rangeSelect(order, 'a', 'zz')).toEqual([]);
  });
});

describe('CSV list (LB-05)', () => {
  const e = fakeEntry('C:\\Designs\\=SUM(A1).pes', {
    width_mm: 98.25,
    height_mm: 50,
    stitch_count: 12345,
    color_count: 2,
    threads: [
      { color: '#000000', name: 'Black', brand: 'Madeira', code: '1000' },
      { color: '#ffffff', name: 'White, bright' },
    ],
  });
  it('English: commas, BOM, quoted fields, formula guard', () => {
    const csv = libraryCsv([e], { headers, separator: ',' });
    expect(csv.startsWith('\ufeffNAME,FORMAT,WIDTH')).toBe(true);
    const row = csv.split('\r\n')[1];
    expect(row.startsWith("'=SUM(A1),PES,98.3,50,12345,2,")).toBe(true);
    expect(row).toContain('"Black (Madeira 1000) / White, bright"');
    expect(csv.endsWith('\r\n')).toBe(true);
  });
  it('Turkish: semicolons and decimal commas', () => {
    expect(csvSeparator('tr')).toBe(';');
    expect(csvSeparator('en')).toBe(',');
    const row = libraryCsv([e], { headers, separator: ';' }).split('\r\n')[1];
    expect(row.startsWith("'=SUM(A1);PES;98,3;50;12345;2;")).toBe(true);
  });
  it('page size by locale', () => {
    expect(defaultPage('en-US')).toBe('letter');
    expect(defaultPage('en-GB')).toBe('a4');
    expect(defaultPage('tr')).toBe('a4');
  });
});

describe('paths', () => {
  it('folder parts, same path, inside, join, safe folder', () => {
    expect(folderOf('C:\\a\\b.dst')).toBe('C:\\a');
    expect(folderName('C:\\Designs\\Roses\\a.dst')).toBe('Roses');
    expect(samePath('E:\\', 'e:')).toBe(true);
    expect(samePath('/Volumes/STICK/', '/Volumes/STICK')).toBe(true);
    expect(samePath('/Volumes/stick', '/Volumes/STICK')).toBe(false);
    expect(isUnder('C:\\Designs\\Roses\\a.pes', 'c:\\designs')).toBe(true);
    expect(isUnder('C:\\Designs2\\a.pes', 'C:\\Designs')).toBe(false);
    expect(joinPath('E:\\', 'Embroidery/PES', 'rose.pes')).toBe('E:\\Embroidery\\PES\\rose.pes');
    expect(joinPath('E:', '', 'rose.pes')).toBe('E:\\rose.pes');
    expect(joinPath('/Volumes/STICK', '', 'rose.pes')).toBe('/Volumes/STICK/rose.pes');
    expect(joinPath('E:\\', '')).toBe('E:\\');
    expect(safeFolder('../a/./b<>:|?*/..//c ')).toBe('a/b/c');
  });
  it('base64 round trip', () => {
    const bytes = Uint8Array.from({ length: 70_000 }, (_, i) => (i * 7) & 255);
    expect(fromBase64(toBase64(bytes))).toEqual(bytes);
  });
});

describe('lazy thumbnails', () => {
  it('limits concurrency, serves the newest request first, drops requests that left the screen', async () => {
    const started: string[] = [];
    const resolvers = new Map<string, (b: Uint8Array | null) => void>();
    const cache = new ThumbnailCache(
      (path) =>
        new Promise((r) => {
          started.push(path);
          resolvers.set(path, r);
        }),
      100,
      2,
    );
    const e = (n: number) => fakeEntry(`C:\\d\\${n}.pes`);
    const p = (n: number) => `C:\\d\\${n}.pes`;
    const got: (string | null)[] = [];
    // first screen: tiles 1–4 (one render pass = one batch); 2 at once, in order
    const releases = [1, 2, 3, 4].map((n) => cache.request(e(n), (u) => got.push(u)));
    await Promise.resolve();
    expect(started).toEqual([p(1), p(2)]);
    expect(cache.pending).toBe(2);
    // fast scroll: tiles 5, 6 come on screen, tile 3 leaves before its turn (never loaded)
    [5, 6].forEach((n) => cache.request(e(n), (u) => got.push(u)));
    releases[2]();
    await Promise.resolve();
    expect(cache.pending).toBe(3);
    resolvers.get(p(1))!(new Uint8Array([0x89, 0x50]));
    await vi.waitFor(() => expect(started).toHaveLength(3));
    expect(started[2]).toBe(p(5)); // what is on screen now goes first
    resolvers.get(p(2))!(null);
    await vi.waitFor(() => expect(started).toHaveLength(4));
    expect(started[3]).toBe(p(6));
    resolvers.get(p(5))!(new Uint8Array([0xff, 0xd8]));
    await vi.waitFor(() => expect(started).toHaveLength(5));
    expect(started[4]).toBe(p(4));
    expect(started).not.toContain(p(3));
    // cached thumbnails answer at once
    expect(cache.peek(ThumbnailCache.key(e(2)))).toBeNull();
    expect(typeof cache.peek(ThumbnailCache.key(e(1)))).toBe('string');
    expect(got.filter((u) => u === null)).toHaveLength(1);
  });
  it('evicts the oldest thumbnails that are not on screen', async () => {
    const cache = new ThumbnailCache(async () => new Uint8Array([1]), 3, 4);
    const e = (n: number) => fakeEntry(`C:\\d\\${n}.pes`);
    const keep = cache.request(e(0), () => undefined);
    for (let i = 1; i <= 6; i++) {
      let done = false;
      const release = cache.request(e(i), () => (done = true));
      await vi.waitFor(() => expect(done).toBe(true));
      release(); // scrolled away
    }
    expect(cache.size).toBeLessThanOrEqual(3);
    expect(cache.peek(ThumbnailCache.key(e(1)))).toBeUndefined(); // oldest unused evicted
    expect(cache.peek(ThumbnailCache.key(e(0)))).not.toBeUndefined(); // still on screen
    keep();
  });
});

describe('import options (IO-07)', () => {
  it('sanitises, sends only what changes the file, describes the choice', () => {
    expect(sanitizeImportPrefs({ asked: true, options: { min_stitch: 9, merge_same_color: true, thread_chart: '', lenient: 'yes' } })).toEqual({
      asked: true,
      options: { min_stitch: 3, merge_same_color: true, thread_chart: null, lenient: false },
    });
    expect(sanitizeImportPrefs('x')).toEqual({ asked: false, options: KEEP_AS_IS });
    expect(changesFile(KEEP_AS_IS)).toBe(false);
    expect(engineOptions(KEEP_AS_IS)).toBeUndefined();
    const o = { min_stitch: 0.3, merge_same_color: true, thread_chart: 'madeira', lenient: false };
    expect(engineOptions(o)).toEqual({ min_stitch: 0.3, merge_same_color: true, thread_chart: 'madeira' });
    // a chart that no longer exists is left out
    expect(engineOptions(o, [{ id: 'other', name: 'Other', threads: [] } as never])).toEqual({ min_stitch: 0.3, merge_same_color: true });
    const t = ((k: string, a?: Record<string, unknown>) => `${k}${a ? JSON.stringify(a) : ''}`) as never;
    expect(describeOptions(t, o, [{ id: 'madeira', name: 'Madeira Rayon', threads: [] } as never], 'en')).toEqual([
      'library.import.chipMin{"mm":"0.3"}',
      'library.import.chipMerge',
      'library.import.chipChart{"chart":"Madeira Rayon"}',
    ]);
  });
});

describe('import report (IO-07)', () => {
  const t = createI18n('en').t;
  it('summarises what changed; nothing to say for a clean file', () => {
    const r = { removed_stitches: 1312, merged_blocks: 2, mapped_threads: 5, max_delta_e: 3.46, warnings: ['a', 'b'] };
    expect(reportSummary(t, r, 'Madeira Rayon', 'en')).toEqual([
      'Removed 1,312 tiny stitches',
      'merged 2 colour blocks',
      'matched 5 colours to Madeira Rayon (largest difference ΔE 3.5)',
      '2 warnings',
    ]);
    expect(reportSummary(t, { ...r, removed_stitches: 1, merged_blocks: 0, mapped_threads: 0, warnings: [] }, null, 'en')).toEqual(['Removed 1 tiny stitch']);
    expect(reportHasNews({ removed_stitches: 0, merged_blocks: 0, mapped_threads: 0, max_delta_e: 0, warnings: [] })).toBe(false);
  });
  it('knows embroidery formats the engine does not read', () => {
    expect(isKnownUnreadable('a.HUS')).toBe(true);
    expect(isKnownUnreadable('a.vip')).toBe(true);
    expect(isKnownUnreadable('a.tap')).toBe(false); // read since OU-02
    expect(isKnownUnreadable('a.txt')).toBe(false);
  });
});

describe('library backup (LB-09)', () => {
  const enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));
  it('parses only known, valid assets; refuses other files', () => {
    const b = parseBackup(
      enc({
        format: 'kasnak-library',
        version: 1,
        created: '2026-10-18T10:00:00Z',
        items: { 'ui.fabrics': [{ id: 'user-x', name: 'Towel', spacing_factor: 9, pull_comp_add: 0.2, underlay: 'strong', notes: '' }], 'ui.secret': 1, 'ui.quickStrip': 'nope' },
      }),
    );
    expect(Object.keys(b.items)).toEqual(['ui.fabrics']);
    expect((b.items['ui.fabrics'] as { spacing_factor: number }[])[0].spacing_factor).toBe(1.6); // clamped
    expect(() => parseBackup(enc({ format: 'other', version: 1, items: {} }))).toThrow(BackupError);
    expect(() => parseBackup(new TextEncoder().encode('not json'))).toThrow(BackupError);
    try {
      parseBackup(enc({ format: 'kasnak-library', version: 99, items: {} }));
    } catch (e) {
      expect((e as BackupError).code).toBe('newer');
    }
  });
  it('merges lists by id, maps by key, quick strip as a union; counts what is new', () => {
    const asset = (key: string) => BACKUP_ASSETS.find((a) => a.key === key)!;
    const charts = asset('ui.userCharts');
    const cur = [
      { id: 'user-stash', name: 'My stash', threads: [] },
      { id: 'user-a', name: 'A', threads: [] },
    ];
    const inc = [
      { id: 'user-a', name: 'A2', threads: [] },
      { id: 'user-b', name: 'B', threads: [] },
    ];
    expect(charts.diff(cur, inc)).toEqual({ added: 1, updated: 1 });
    expect((charts.merge(cur, inc) as { name: string }[]).map((x) => x.name)).toEqual(['My stash', 'A2', 'B']);
    const sets = asset('ui.exportSets');
    expect(sets.merge({ m1: { formats: ['pes'] } }, { m2: { formats: ['dst'] } })).toEqual({ m1: { formats: ['pes'] }, m2: { formats: ['dst'] } });
    const strip = asset('ui.quickStrip');
    expect(strip.merge(['a.b', 'c.d'], ['c.d', 'e.f'])).toEqual(['a.b', 'c.d', 'e.f']);
    expect(strip.diff(['a.b'], ['a.b', 'x.y'])).toEqual({ added: 1, updated: 0 });
    const hoops = asset('ui.hoops');
    const merged = hoops.merge(
      { mine: [{ id: 'user-1', name: 'Mine', width: 100, height: 100 }], favourites: ['h1'], favouritesOnly: true },
      { mine: [{ id: 'user-2', name: 'Other', width: 200, height: 140 }], favourites: ['h2'], favouritesOnly: false },
    ) as { mine: { id: string }[]; favourites: string[]; favouritesOnly: boolean };
    expect(merged.mine.map((h) => h.id)).toEqual(['user-1', 'user-2']);
    expect(merged.favourites).toEqual(['h1', 'h2']);
    expect(merged.favouritesOnly).toBe(true);
    const report = asset('ui.reportSettings');
    expect(report.merge({ company: 'Mine', logo: 'data:x', sections: { worksheet: { notes: true } } }, { company: '', logo: null, page: 'letter', sections: { approval: { picture: true } } })).toEqual({
      company: 'Mine',
      logo: 'data:x',
      page: 'letter',
      sections: { worksheet: { notes: true }, approval: { picture: true } },
    });
  });
  it('covers every user asset of the K3 contract', () => {
    expect(BACKUP_ASSETS.map((a) => a.key).sort()).toEqual(
      [
        'ui.exportSets', 'ui.fabrics', 'ui.hoops', 'ui.importOptions', 'ui.machines', 'ui.needleLoads', 'ui.newDefaults', 'ui.quickStrip', 'ui.reportSettings', 'ui.shortcuts', 'ui.templates', 'ui.userCharts',
        // ui-elements (K4): my elements, elements on keys, monogram styles
        'ui.elements', 'ui.elementKeys', 'ui.monogramStyles',
        // ui-decor (K5): stitch styles and my motifs
        'ui.decor',
      ].sort(),
    );
  });
});

describe('templates and USB targets', () => {
  it('drop broken templates and targets', () => {
    const ok = { id: 'tpl-1', name: ' Badge ', created: '2026-10-18', kas: btoa('{}'), preview: 'data:image/png;base64,AAAA', width_mm: 50, height_mm: 40, colors: 3 };
    const list = sanitizeTemplates([ok, { ...ok }, { id: 'bad id!', kas: 'x' }, { ...ok, id: 'tpl-2', kas: 'not base64 ✗' }, { ...ok, id: 'tpl-3', preview: 'javascript:alert(1)' }]);
    expect(list.map((t) => t.id)).toEqual(['tpl-1', 'tpl-3']);
    expect(list[0].name).toBe('Badge');
    expect(list[1].preview).toBeNull();
    const targets = sanitizeUsbTargets({ m1: { drive: 'E:\\', label: 'STICK', folder: '../x/', format: 'pes' }, m2: { drive: 'F:\\', format: 'zip' }, m3: 'x' });
    expect(targets).toEqual({ m1: { drive: 'E:\\', label: 'STICK', folder: 'x', format: 'pes' } });
  });
});
