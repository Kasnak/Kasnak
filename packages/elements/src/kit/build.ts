// Element builder: the artwork recipes call `column`, `fill`, `satinLine`, `run` with thread keys;
// the builder collects threads in order of first use, gives stable ids, centres the artwork on
// (0, 0) and measures it.

import type { KObject, Path, Point } from '@kasnak/engine-api';
import type { ElementCategory, ElementDef, LocalizedName, OrnamentRole } from '../types';
import { THREADS, plainThread, type ThreadKey } from '../threads';
import { idSeq } from './ids';
import { bakeAffine, columnShape, fillStitch, makeObject, objectsBox, runStitch, satinLineStitch, satinStitch, translate } from './objects';
import { polyPath, smoothPath } from './path';
import type { ColumnRails } from './shapes';
import { boxCentre, boxHeight, boxWidth, r3 } from './vec';

export const LICENSE = 'AGPL-3.0-or-later';

export interface Builder {
  /** Satin column between rails. */
  column(name: string, thread: ThreadKey, rails: ColumnRails): void;
  /** Tatami fill of a closed outline (points = corners, or a path). */
  fill(name: string, thread: ThreadKey, outline: Point[] | Path, angle: number, smooth?: boolean): void;
  /** Satin line of `width` along a path (closed = border loop). */
  satinLine(name: string, thread: ThreadKey, path: Path, width: number): void;
  /** Running (1) or triple (3) run along a path. */
  run(name: string, thread: ThreadKey, path: Path, repeats?: 1 | 3): void;
}

export interface ElementSpec {
  id: string;
  name: LocalizedName;
  category: ElementCategory;
  tags: string[];
  role?: OrnamentRole;
  /** 'around' ornaments: free area inside, in drawing coordinates (before centring). */
  innerAt?: { centre: Point; width: number; height: number };
  draw(b: Builder): void;
}

export function defineElement(spec: ElementSpec): ElementDef {
  const keys: ThreadKey[] = [];
  const objects: KObject[] = [];
  const nextId = idSeq(`kasnak-element:${spec.id}`);
  const thread = (k: ThreadKey) => {
    let i = keys.indexOf(k);
    if (i < 0) {
      keys.push(k);
      i = keys.length - 1;
    }
    return i;
  };
  const b: Builder = {
    column: (name, k, rails) => objects.push(makeObject(nextId(), name, thread(k), columnShape(rails), satinStitch())),
    fill: (name, k, outline, angle, smooth = false) => {
      const path = Array.isArray(outline) ? (smooth ? smoothPath(outline, true) : polyPath(outline, true)) : outline;
      objects.push(makeObject(nextId(), name, thread(k), { type: 'path', path }, fillStitch(angle)));
    },
    satinLine: (name, k, path, width) =>
      objects.push(makeObject(nextId(), name, thread(k), { type: 'path', path }, satinLineStitch(width, path.subpaths.every((s) => s.closed)))),
    run: (name, k, path, repeats = 1) => objects.push(makeObject(nextId(), name, thread(k), { type: 'path', path }, runStitch(repeats))),
  };
  spec.draw(b);
  const box = objectsBox(objects);
  if (!box) throw new Error(`element ${spec.id} has no geometry`);
  const c = boxCentre(box);
  const centred = objects.map((o) => bakeAffine(o, translate(-c.x, -c.y)));
  const def: ElementDef = {
    id: `kasnak.${spec.id}`,
    name: spec.name,
    category: spec.category,
    tags: spec.tags,
    threads: keys.map((k) => plainThread(THREADS[k])),
    objects: centred,
    size: { width: r3(boxWidth(box)), height: r3(boxHeight(box)) },
    license: LICENSE,
  };
  if (spec.role) def.role = spec.role;
  if (spec.innerAt) {
    const { centre, width, height } = spec.innerAt;
    def.inner = { width: r3(width), height: r3(height), dy: r3(centre.y - c.y) };
  }
  return def;
}
