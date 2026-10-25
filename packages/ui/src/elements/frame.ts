// AR-17 "Add frame around the selection / design": the chosen parametric frame (@kasnak/elements)
// is built around the content's bounds — round and diagonal frames hug the content's outlines —
// with the margin and border width chosen; shown live through the engine preview, applied as one
// undo step, grouped when it has several parts. Width and stitch stay editable afterwards.

import { getFrame, type FrameStitch } from '@kasnak/elements';
import { newId, type Command, type Design, type Point, type Polyline, type Rect, type Thread } from '@kasnak/engine-api';
import type { TFunction } from 'i18next';
import type { AppState } from '../store/store';
import { pasteCommands } from '../lib/clipboard';
import { unionRects } from '../lib/geometry';

export interface FrameTarget {
  ids: string[];
  rect: Rect;
  /** True when it frames the selection (else the whole design). */
  selection: boolean;
}

/** What the frame goes around: the selection, else every visible stitched object. */
export function frameTarget(s: Pick<AppState, 'design' | 'selection' | 'bounds'>): FrameTarget | null {
  const d = s.design;
  if (!d) return null;
  const selection = s.selection.length > 0;
  const ids = selection ? s.selection.slice() : d.objects.filter((o) => o.visible && !o.guide).map((o) => o.id);
  const rect = unionRects(ids.map((id) => s.bounds[id]).filter(Boolean));
  return rect ? { ids, rect, selection } : null;
}

/** Content points for a tight fit: the objects' outlines (at most ~4000 points), else the box corners. */
export function contentPoints(target: FrameTarget, outlines: Record<string, Polyline[] | undefined>): Point[] {
  const pts: Point[] = [];
  for (const id of target.ids) {
    const lines = outlines[id];
    if (!lines?.length) {
      const r = target.rect;
      return [r.min, { x: r.max.x, y: r.min.y }, r.max, { x: r.min.x, y: r.max.y }];
    }
    for (const l of lines) pts.push(...l.points);
  }
  if (pts.length <= 4000) return pts;
  const step = Math.ceil(pts.length / 4000);
  return pts.filter((_, i) => i % step === 0);
}

export interface FrameChoice {
  frameId: string;
  margin: number;
  border: number;
  stitch: FrameStitch;
  /** A palette index, or a thread to add to the palette. */
  thread: number | Thread;
}

/** The commands adding the frame around `target` (null for an unknown frame). Pure. */
export function frameCommands(d: Design, target: FrameTarget, points: Point[], choice: FrameChoice, t: TFunction): { commands: Command[]; ids: string[]; bounds: Rect } | null {
  const def = getFrame(choice.frameId);
  if (!def) return null;
  const r = target.rect;
  const built = def.build({
    width: r.max.x - r.min.x,
    height: r.max.y - r.min.y,
    centre: { x: (r.min.x + r.max.x) / 2, y: (r.min.y + r.max.y) / 2 },
    margin: choice.margin,
    border: choice.border,
    stitch: choice.stitch,
    points,
    thread: typeof choice.thread === 'number' ? undefined : choice.thread,
  });
  const objects = built.objects.map((o) => ({ ...o, name: t(`elements.parts.${o.name}`, { defaultValue: o.name }) }));
  let commands: Command[];
  if (typeof choice.thread === 'number') {
    const thread = Math.max(0, Math.min(choice.thread, d.palette.length - 1));
    commands = objects.map((object) => ({ type: 'add_object', object: { ...object, thread }, index: null }));
  } else commands = pasteCommands(d, built.threads, objects);
  if (objects.length > 1) {
    commands.push({ type: 'set_groups', groups: [...structuredClone(d.groups ?? []), { id: newId(), name: t('elements.parts.Frame'), parent: null, members: objects.map((o) => o.id) }] });
  }
  return { commands, ids: objects.map((o) => o.id), bounds: built.bounds };
}
