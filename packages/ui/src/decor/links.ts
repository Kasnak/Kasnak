// ui-decor (K5): linked copies — commands (AR-18 mirror symmetry, AR-19 wreath / kaleidoscope,
// AR-20 array; D-59). The UI makes the copy objects and the `Link` in one batch; the engine keeps
// the copies in sync with the source after every command (so editing the source updates them in the
// same undo step) and prunes links of deleted objects. Changing a link's kind or count adds or
// removes copy objects in the same batch. "Unlink" removes the link; the copies stay as they are.
//
// Edits of copies (`withLinkFollowers`, run on every command by the controller): the engine would
// overwrite a copy edited directly, so
//   - an edit of the source together with its copies (e.g. hide all, change the density of all) is
//     left alone — the copies keep their own name / visibility / lock / connector, the rest follows;
//   - moving / scaling / turning the source and all its copies together moves the link with them
//     (mirror and wreath centres, array spacing); when the new placement cannot be expressed by the
//     link (e.g. a mirror pair turned by 30°) the copies are unlinked instead and keep what the
//     user did;
//   - editing only a copy unlinks that copy (its slot becomes the nil id, the others keep their
//     places), with a toast.

import type { Affine, Command, Design, KObject, Link, LinkKind, ObjectId, Point, Rect } from '@kasnak/engine-api';
import { newId } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { applyAffine, IDENTITY_AFFINE, invert, multiply, unionRects } from '../lib/geometry';
import type { Controller } from '../store/controller';
import { copyCount, copyFrom, linkOf, linkPlacements, liveCopies, nearlyEqual, NIL_ID } from './linkGeometry';
import { openLinksPanel } from './functions';

export type LinkType = LinkKind['type'];

/** Copies a new link may make at most (keeps the canvas responsive). */
export const LINK_UI_MAX = 200;
export const WREATH_MIN = 2;
export const WREATH_MAX = 72;
export const ARRAY_MAX = 30;
/** Gap between array cells by default (mm). */
export const ARRAY_GAP = 5;

/** Objects a link can be made from: unlocked, not text-only placeholders of another link. */
export function canLink(o: KObject, design: Design | null): boolean {
  if (o.locked) return false;
  const l = linkOf(design, o.id);
  return !l || l.role === 'source';
}

/** Union of the objects' bounds (world mm). */
function boundsOf(bounds: Record<ObjectId, Rect>, ids: ObjectId[]): Rect | null {
  return unionRects(ids.map((id) => bounds[id]).filter((r): r is Rect => !!r));
}

/** Sensible first parameters for a new link of `type` around the selection (D-47: fewest steps). */
export function defaultLinkKind(type: LinkType, sel: Rect | null): LinkKind {
  const r = sel ?? { min: { x: -10, y: -10 }, max: { x: 10, y: 10 } };
  const cx = (r.min.x + r.max.x) / 2;
  const w = r.max.x - r.min.x;
  const h = r.max.y - r.min.y;
  switch (type) {
    case 'mirror': {
      // Drawn on one side of the hoop centre: mirror across the centre line; else beside itself. Both ways: "Both"
      // across the shape's own middle would sew it twice in one place.
      const line = (min: number, max: number) => (max <= 1e-6 || min >= -1e-6 ? 0 : Math.round(max * 10) / 10);
      return { type: 'mirror', axis: 'horizontal', centre: { x: line(r.min.x, r.max.x), y: line(r.min.y, r.max.y) } };
    }
    case 'wreath': {
      // Off the hoop centre: around the hoop centre; on it: around a point below the selection.
      const onCentre = r.min.x < 0 && r.max.x > 0 && r.min.y < 0 && r.max.y > 0;
      const centre = onCentre ? { x: Math.round(cx * 10) / 10, y: Math.round((r.max.y + Math.max(10, h)) * 10) / 10 } : { x: 0, y: 0 };
      return { type: 'wreath', count: 6, centre, kaleidoscope: false };
    }
    case 'array':
      return { type: 'array', rows: 2, cols: 2, dx: Math.round((w + ARRAY_GAP) * 10) / 10, dy: Math.round((h + ARRAY_GAP) * 10) / 10 };
  }
}

/** Name of copy `k` (1-based) of `source`. */
function copyName(c: Controller, source: KObject, k: number): string {
  const base = source.name || c.t(`stitch.${source.stitch.type}`);
  return c.t('decor.link.copyName', { name: base, n: k });
}

/** New copy objects for slots `from..to-1` of a link of `kind` (placed like the engine would). */
function makeCopies(c: Controller, source: KObject, kind: LinkKind, from: number, to: number, syncThread = true): KObject[] {
  const placements = linkPlacements(kind, source);
  const out: KObject[] = [];
  for (let k = from; k < to && k < placements.length; k++) {
    const blank: KObject = { ...structuredClone(source), id: newId(), name: copyName(c, source, k + 1) };
    delete blank.connector;
    out.push(copyFrom(source, placements[k], blank, syncThread));
  }
  return out;
}

/** Sewing-order index after which new copies of `link` go (after its last live copy, else the source). */
function insertIndex(d: Design, link: Pick<Link, 'source' | 'copies'>): number {
  const ids = [link.source, ...link.copies.filter((x) => x !== NIL_ID)];
  return Math.max(...ids.map((id) => d.objects.findIndex((o) => o.id === id))) + 1;
}

/**
 * Commands that make `kind` links for every source in `ids` (copies right after each source),
 * or turn an existing link of a source into `kind`. Null when nothing applies.
 */
export function buildCreateLinks(c: Controller, d: Design, ids: ObjectId[], kind: LinkKind): Command[] | null {
  const links = [...(d.links ?? [])];
  const adds: { obj: KObject; after: ObjectId }[] = [];
  const removes: ObjectId[] = [];
  let changed = false;
  for (const id of ids) {
    const source = d.objects.find((o) => o.id === id);
    if (!source || !canLink(source, d)) continue;
    const existing = links.findIndex((l) => l.source === id);
    if (existing >= 0) {
      const r = relink(c, d, links[existing], kind);
      links[existing] = r.link;
      adds.push(...r.adds.map((obj) => ({ obj, after: r.after })));
      removes.push(...r.removes);
      changed = true;
      continue;
    }
    const copies = makeCopies(c, source, kind, 0, Math.min(copyCount(kind), LINK_UI_MAX));
    if (!copies.length) continue;
    links.push({ id: newId(), source: id, copies: copies.map((o) => o.id), kind, sync_thread: true });
    let after = id;
    for (const obj of copies) {
      adds.push({ obj, after });
      after = obj.id;
    }
    changed = true;
  }
  if (!changed) return null;
  return [...insertAfter(d, adds), ...(removes.length ? [{ type: 'remove_objects' as const, ids: removes }] : []), { type: 'set_links', links }];
}

/** add_object commands placing each new object right after `after` (in order). */
function insertAfter(d: Design, adds: { obj: KObject; after: ObjectId }[]): Command[] {
  const order = d.objects.map((o) => o.id);
  const cmds: Command[] = [];
  for (const { obj, after } of adds) {
    const i = order.indexOf(after);
    const index = i < 0 ? order.length : i + 1;
    order.splice(index, 0, obj.id);
    cmds.push({ type: 'add_object', object: obj, index });
  }
  return cmds;
}

/** `link` turned into `kind`: copies added at the end or the surplus ones removed. */
function relink(c: Controller, d: Design, link: Link, kind: LinkKind): { link: Link; adds: KObject[]; removes: ObjectId[]; after: ObjectId } {
  const source = d.objects.find((o) => o.id === link.source)!;
  const want = Math.min(copyCount(kind), LINK_UI_MAX);
  const have = link.copies.length;
  const after = d.objects[insertIndex(d, link) - 1]?.id ?? link.source;
  if (want >= have) {
    const adds = makeCopies(c, source, kind, have, want, link.sync_thread !== false);
    return { link: { ...link, kind, copies: [...link.copies, ...adds.map((o) => o.id)] }, adds, removes: [], after };
  }
  const removes = link.copies.slice(want).filter((x) => x !== NIL_ID);
  return { link: { ...link, kind, copies: link.copies.slice(0, want) }, adds: [], removes, after };
}

/** The batch that changes link `linkId` to `kind` (copies added / removed); null when nothing changes. */
export function buildSetLinkKind(c: Controller, d: Design, linkId: string, kind: LinkKind, label = 'decor.cmd.editLink'): Command | null {
  const i = (d.links ?? []).findIndex((l) => l.id === linkId);
  if (i < 0) return null;
  const link = d.links![i];
  if (JSON.stringify(link.kind) === JSON.stringify(kind)) return null;
  const r = relink(c, d, link, kind);
  const links = d.links!.map((l, j) => (j === i ? r.link : l));
  const cmds: Command[] = [...insertAfter(d, r.adds.map((obj, k) => ({ obj, after: k === 0 ? r.after : r.adds[k - 1].id }))), ...(r.removes.length ? [{ type: 'remove_objects' as const, ids: r.removes }] : []), { type: 'set_links', links }];
  return c.batch(cmds, cmdLabel(label));
}

/**
 * Make links of `type` for the selection (one undo step). ui-fixes (owner report 2026-10-26): only
 * the sources stay selected (selecting the copies too switched the panel to the multi-selection
 * view, which showed the make buttons again instead of the link's settings), and the linked-copies
 * function opens with the new link's values.
 */
export async function createLinks(c: Controller, type: LinkType, kind?: LinkKind): Promise<boolean> {
  const s = c.store.getState();
  const d = s.design;
  if (!d) return false;
  const ids = d.objects.filter((o) => s.selection.includes(o.id) && canLink(o, d)).map((o) => o.id);
  if (!ids.length) {
    c.toast('info', c.t(s.selection.length ? 'decor.link.notSource' : 'decor.link.selectFirst'));
    return false;
  }
  const k = kind ?? defaultLinkKind(type, boundsOf(s.bounds, ids));
  const ok = await c.exec((design) => {
    const cmds = buildCreateLinks(c, design, ids, k);
    if (!cmds) return null;
    return c.batch(cmds, cmdLabel(`decor.cmd.${type}`));
  });
  if (ok) {
    c.select(ids, { exact: true });
    openLinksPanel(c);
  }
  return ok;
}

/** Change a link's parameters (one undo step). */
export function setLinkKind(c: Controller, linkId: string, kind: LinkKind): Promise<boolean> {
  return c.exec((d) => buildSetLinkKind(c, d, linkId, kind));
}

/** Preview a link's parameters (live, nothing committed). */
export function previewLinkKind(c: Controller, linkId: string, kind: LinkKind, sourceMove?: Point | null): void {
  c.previewBuild((d) => {
    const parts: Command[] = [];
    const k = buildSetLinkKind(c, d, linkId, kind, '');
    if (k && k.type === 'batch') parts.push(...k.commands);
    const move = sourceMove ? buildMoveSource(d, linkId, sourceMove) : null;
    if (move) parts.push(move);
    return parts.length ? { type: 'batch', commands: parts, label: '' } : null;
  });
}

/** update_object moving the link's source by `delta` (a wreath's radius handle). */
function buildMoveSource(d: Design, linkId: string, delta: Point): Command | null {
  const link = d.links?.find((l) => l.id === linkId);
  const src = link ? d.objects.find((o) => o.id === link.source) : undefined;
  if (!src || (Math.abs(delta.x) < 1e-9 && Math.abs(delta.y) < 1e-9)) return null;
  const m: Affine = [1, 0, 0, 1, delta.x, delta.y];
  const t = multiply(m, src.transform ?? IDENTITY_AFFINE);
  const obj: KObject = { ...src, transform: t };
  if (src.entry) obj.entry = applyAffine(m, src.entry);
  if (src.exit) obj.exit = applyAffine(m, src.exit);
  if (src.pins) obj.pins = src.pins.map((p) => ({ ...p, at: applyAffine(m, p.at) }));
  return { type: 'update_object', object: obj };
}

/** Commit a handle drag: new parameters and / or the source moved (one undo step). */
export function commitLinkDrag(c: Controller, linkId: string, kind: LinkKind, sourceMove: Point | null, label: string): Promise<boolean> {
  return c.exec((d) => {
    const parts: Command[] = [];
    const k = buildSetLinkKind(c, d, linkId, kind, '');
    if (k && k.type === 'batch') parts.push(...k.commands);
    const move = sourceMove ? buildMoveSource(d, linkId, sourceMove) : null;
    if (move) parts.push(move);
    return c.batch(parts, cmdLabel(label));
  });
}

/** Copies follow the source's thread (or keep their own). */
export function setSyncThread(c: Controller, linkId: string, on: boolean): Promise<boolean> {
  return c.exec((d) => {
    const links = d.links ?? [];
    if (!links.some((l) => l.id === linkId && (l.sync_thread !== false) !== on)) return null;
    return c.batch([{ type: 'set_links', links: links.map((l) => (l.id === linkId ? { ...l, sync_thread: on } : l)) }], cmdLabel('decor.cmd.syncThread'));
  });
}

/** Unlink: the copies become independent objects (they stay where they are). */
export function unlinkLinks(c: Controller, linkIds: string[]): Promise<boolean> {
  return c.exec((d) => {
    const links = d.links ?? [];
    if (!links.some((l) => linkIds.includes(l.id))) return null;
    return c.batch([{ type: 'set_links', links: links.filter((l) => !linkIds.includes(l.id)) }], cmdLabel('decor.cmd.unlink'));
  });
}

/** Links of the selected objects (sources or copies). */
export function selectedLinkIds(d: Design | null, selection: ObjectId[]): string[] {
  const out = new Set<string>();
  for (const id of selection) {
    const l = linkOf(d, id);
    if (l) out.add(l.link.id);
  }
  return [...out];
}

/**
 * Remove the copies of a link (and the link). ui-fixes (owner report 2026-10-26): the source stays
 * selected (it used to clear the selection, closing the linked-copies function and switching the
 * panel to the design view).
 */
export function removeCopies(c: Controller, linkId: string): Promise<boolean> {
  const source = c.store.getState().design?.links?.find((l) => l.id === linkId)?.source;
  return c.exec((d) => {
    const link = d.links?.find((l) => l.id === linkId);
    if (!link) return null;
    return c.batch(
      [
        { type: 'set_links', links: d.links!.filter((l) => l.id !== linkId) },
        { type: 'remove_objects', ids: liveCopies(link) },
      ],
      cmdLabel('decor.cmd.removeCopies'),
    );
  }, { select: source ? [source] : [] });
}

/** ui-fn (arrange/digitize): links whose source is among `ids`. */
export function sourceLinks(d: Design | null, ids: ObjectId[]): Link[] {
  return (d?.links ?? []).filter((l) => ids.includes(l.source));
}

/**
 * ui-fn (arrange/digitize), owner report 2026-10-27 ("how do I back out of Çelenk / Ayna?"): "None"
 * in the kind buttons and "Remove decoration" — the copies and the links of the selected sources
 * go, the sources stay selected; one undo step, a toast offers Undo.
 */
export async function removeDecoration(c: Controller, ids?: ObjectId[]): Promise<boolean> {
  const sel = ids ?? c.store.getState().selection;
  if (!sourceLinks(c.store.getState().design, sel).length) return false;
  const ok = await c.exec(
    (d) => {
      const drop = sourceLinks(d, sel);
      if (!drop.length) return null;
      const dropIds = new Set(drop.map((l) => l.id));
      const copies = drop.flatMap(liveCopies);
      const cmds: Command[] = [{ type: 'set_links', links: (d.links ?? []).filter((l) => !dropIds.has(l.id)) }];
      if (copies.length) cmds.push({ type: 'remove_objects', ids: copies });
      return c.batch(cmds, cmdLabel('decor.backOut.cmd'));
    },
    { select: [...sel] },
  );
  if (ok) c.toast('success', c.t('decor.backOut.removed'), { label: c.t('menu.undo'), run: () => void c.undo() });
  return ok;
}

/** Select the source and all copies of a link. */
export function selectLinked(c: Controller, linkId: string): void {
  const link = c.store.getState().design?.links?.find((l) => l.id === linkId);
  if (link) c.select([link.source, ...liveCopies(link)], { exact: true });
}

// ----- edits of linked objects (run by the controller on every command) ---------------------------

function flatten(cmd: Command, out: Command[]): void {
  if (cmd.type === 'batch') for (const sub of cmd.commands) flatten(sub, out);
  else out.push(cmd);
}

/** `kind` carried along by the world transform `m` (null when the link cannot express it). */
function movedKind(kind: LinkKind, m: Affine): LinkKind | null {
  switch (kind.type) {
    case 'mirror':
      return { ...kind, centre: applyAffine(m, kind.centre) };
    case 'wreath':
      return { ...kind, centre: applyAffine(m, kind.centre) };
    case 'array':
      if (Math.abs(m[1]) > 1e-9 || Math.abs(m[2]) > 1e-9) return null;
      return { ...kind, dx: kind.dx * m[0], dy: kind.dy * m[3] };
  }
}

const SYNCED_IGNORED = ['name', 'visible', 'locked', 'connector'] as const;

/** `o` without the fields a copy keeps for itself. */
function syncedPart(o: KObject, syncThread: boolean): Record<string, unknown> {
  const r: Record<string, unknown> = { ...o };
  for (const k of SYNCED_IGNORED) delete r[k];
  if (!syncThread) delete r.thread;
  delete r.id;
  return r;
}

/**
 * The command plus what keeps the design's links valid (see the module comment). `onUnlink` is
 * told how many copies were unlinked (for a toast).
 */
export function withLinkFollowers(design: Design, cmd: Command | null, onUnlink?: (count: number) => void): Command | null {
  if (!cmd || !design.links?.length) return cmd;
  const flat: Command[] = [];
  flatten(cmd, flat);
  const updates = new Map<ObjectId, KObject>();
  for (const x of flat) if (x.type === 'update_object') updates.set(x.object.id, x.object);
  if (!updates.size) return cmd;
  // The command may already set links itself (e.g. our own link commands): leave it alone.
  if (flat.some((x) => x.type === 'set_links')) return cmd;
  const byId = new Map(design.objects.map((o) => [o.id, o]));
  let links = design.links;
  let changed = false;
  let unlinked = 0;
  links = links.map((l) => {
    const touchedCopies = l.copies.filter((id) => id !== NIL_ID && updates.has(id));
    if (!touchedCopies.length) return l;
    const sync = l.sync_thread !== false;
    const oldSource = byId.get(l.source);
    if (!oldSource) return l;
    const newSource = updates.get(l.source);
    if (newSource) {
      // Source and copies together: a rigid move of the whole link moves the link along.
      const oldT = oldSource.transform ?? IDENTITY_AFFINE;
      const newT = newSource.transform ?? IDENTITY_AFFINE;
      const inv = invert(oldT);
      const m = inv ? multiply(newT, inv) : null;
      const moved = !!m && !nearlyEqual(m, IDENTITY_AFFINE, 1e-9);
      if (!moved) return l; // a settings edit of all: the copies follow the source
      const kind = movedKind(l.kind, m!);
      if (kind) {
        const placements = linkPlacements(kind, newSource);
        const fits = l.copies.every((id, k) => {
          if (id === NIL_ID) return true;
          const cur = updates.get(id) ?? byId.get(id);
          if (!cur || !placements[k]) return false;
          // the copy's transform is the source's then its placement (copyFrom without the clone)
          return nearlyEqual(multiply(placements[k], newSource.transform ?? IDENTITY_AFFINE), cur.transform ?? IDENTITY_AFFINE, 1e-6);
        });
        if (fits) {
          changed = true;
          return { ...l, kind };
        }
      }
      // Not expressible (e.g. a mirror pair turned): the copies keep what the user did.
      changed = true;
      unlinked += liveCopies(l).length;
      return null;
    }
    // Copies edited on their own: unlink the ones the engine would overwrite. A new thread only
    // (a rainbow wreath) keeps the link: the copies then keep their own threads.
    const placements = linkPlacements(l.kind, oldSource);
    let ownThreads = !sync;
    const copies = l.copies.map((id, k) => {
      if (id === NIL_ID || !updates.has(id) || !placements[k]) return id;
      const next = updates.get(id)!;
      const expected = copyFrom(oldSource, placements[k], next, sync);
      if (nearlyEqual(syncedPart(expected, sync), syncedPart(next, sync), 1e-6)) return id;
      if (sync && nearlyEqual(syncedPart(expected, false), syncedPart(next, false), 1e-6)) {
        ownThreads = true;
        return id;
      }
      unlinked++;
      return NIL_ID;
    });
    if (copies.every((id, k) => id === l.copies[k]) && ownThreads === !sync) return l;
    changed = true;
    return ownThreads ? { ...l, copies, sync_thread: false } : { ...l, copies };
  }).filter((l): l is Link => !!l && l.copies.some((id) => id !== NIL_ID));
  if (!changed) return cmd;
  if (unlinked) onUnlink?.(unlinked);
  const setLinks: Command = { type: 'set_links', links };
  return cmd.type === 'batch' ? { ...cmd, commands: [...cmd.commands, setLinks] } : { type: 'batch', commands: [cmd, setLinks], label: 'Edit object' };
}

// ----- handle geometry (canvas) -------------------------------------------------------------------

/** Where a wreath's count knob sits: on the first copy's anchor ray, at the radius. */
export function wreathPoint(centre: Point, anchor: Point, k: number, count: number): Point {
  const a = (2 * Math.PI * k) / Math.max(1, count);
  const dx = anchor.x - centre.x;
  const dy = anchor.y - centre.y;
  return { x: centre.x + dx * Math.cos(a) - dy * Math.sin(a), y: centre.y + dx * Math.sin(a) + dy * Math.cos(a) };
}

/** Wreath count for a knob dragged to `p` (the angle between the source and the first copy). */
export function wreathCountAt(centre: Point, anchor: Point, p: Point): number {
  const a0 = Math.atan2(anchor.y - centre.y, anchor.x - centre.x);
  let a = Math.atan2(p.y - centre.y, p.x - centre.x) - a0;
  while (a <= 0) a += 2 * Math.PI;
  while (a > 2 * Math.PI) a -= 2 * Math.PI;
  return Math.max(WREATH_MIN, Math.min(WREATH_MAX, Math.round((2 * Math.PI) / a)));
}
