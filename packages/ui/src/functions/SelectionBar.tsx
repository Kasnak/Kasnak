// ui-fixes (owner report 2026-10-26): the small bar above the selection where design functions
// start — Mirror · Wreath · Array (linked copies; the active kind pressed), "Linked copy" on a copy,
// Motif (from a line), Envelope; for several objects also Branch, Redwork, Unbranch and Batch
// appliqués. Only what applies to the selection is shown; the bar hides while dragging, during a
// marquee, in the simulator and with other tools.
// ui-fn (arrange/digitize), owner report 2026-10-27: None comes before Mirror · Wreath · Array (pressed
// on an object without copies; on a source it removes the decoration, one step), and Remove
// branching shows for one object of a unit too (it takes the unit apart).
//
// It follows the selection on pan, zoom and edits by writing a CSS transform on its element from a
// store subscription (no React render, no re-layout per frame): centred above the selection's
// rotate knob, below the selection when there is no room above, never under the function panel.
//
// ui-fn (arrange/digitize), audit: in the sewing simulator the bar offers what applies at the needle
// instead — **Split here** (engine `splitObjectAt`; not text) and **Pins** (trim / stop / tie-off
// here, decor/pins.ts) for the unlocked object being sewn — above the needle while the simulator is
// paused (hidden while it plays). Same commands as the simulator's "At the needle" row.
//
// Quick zone (quickbar/QuickZone.tsx), in front of the decorations: stitch type, thread, Edit points,
// Simplify, Duplicate and More (the palette for the selection); Settings › Canvas turns it off. The
// bar stays within BAR_MAX px (640: the full Quick zone fits a typical selection): when the full bar does not fit, Edit points / Simplify / Duplicate move
// into More (measured before paint, again when the selection, the language or the room changes).

import { useLayoutEffect, useRef, useState, type KeyboardEvent as RKeyboardEvent, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { GitBranch, Layers, Link2, MapPin, OctagonPause, Rainbow, Route, Scissors, Spline, Split, Unlink } from 'lucide-react';
import type { KObject } from '@kasnak/engine-api';
import type { AppState } from '../store/store';
import { useApp, useAppShallow, useAppStore, useController } from '../app/context';
import { ROTATE_OFFSET_PX, selectionBox } from '../tools/handles';
import { worldToScreen } from '../lib/view';
import { languageDir } from '../i18n';
import { linkOf } from '../decor/linkGeometry';
import { canLink, createLinks, defaultLinkKind, removeDecoration, setLinkKind } from '../decor/links';
import { LinkKindButtons } from '../decor/LinkPanel';
import { canMakeMotifs, isMotifLine, openLinksPanel, openMotifPanel } from '../decor/functions';
import { useDecor } from '../decor/state';
import { branchSelection, isRedworkLine, removeBranching, selectionInUnit } from '../decor/branches';
import { batchAppliques, canBatch } from '../decor/applique';
import { canEnvelope } from '../lettering/envelope';
import { openEnvelopePanel } from '../lettering/EnvelopePanel';
import { useFunctionPanel } from './functionPanel';
import { objectAt } from '../lib/sim';
import { needleTarget, pinAtNeedle, splitAtNeedle, type PinKind } from '../decor/pins';
import { useActions } from '../app/useActions';
import { coarsePointer } from '../app/device';
import { QUICK_OVERFLOW, QuickZone, quickItems, useQuickZoneOn } from '../quickbar/QuickZone';

/** Gap between the bar and the selection's handles (screen px). */
const GAP = 10;
const EDGE = 8;
/** The widest the selection bar gets (screen px). */
const BAR_MAX = 640;

/** Where the bar goes for a selection box `a..z` (screen px), clear of the function panel `inset` px wide on the right (`rtl`: on the left, D-116). */
export function barPosition(a: { x: number; y: number }, z: { x: number; y: number }, bar: { w: number; h: number }, view: { width: number; height: number }, inset = 0, rtl = false): { x: number; y: number } {
  const left = rtl ? inset : 0;
  const right = view.width - (rtl ? 0 : inset);
  const x = Math.max(left + EDGE, Math.min(right - bar.w - EDGE, (a.x + z.x) / 2 - bar.w / 2));
  let y = a.y - ROTATE_OFFSET_PX - GAP - bar.h;
  if (y < EDGE) y = z.y + GAP + 6; // no room above: below the selection
  if (y + bar.h > view.height - EDGE) y = EDGE; // no room either: the top edge
  return { x: Math.round(x), y: Math.round(y) };
}

/** What the function drawer covers of the canvas; on touch screens it takes the place of the properties. */
const useDrawerWidth = () => useFunctionPanel((s) => (s.current && !s.collapsed && !coarsePointer() ? s.width : 0));

export function SelectionBar() {
  const sim = useApp((s) => s.simulator.open);
  return sim ? <NeedleBar /> : <ObjectBar />;
}

function ObjectBar() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const tool = useApp((s) => s.tool);
  const sim = useApp((s) => s.simulator.open);
  // while objects are clicked in their order, the bar would lie on the next one
  const busy = useApp((s) => s.dragTransform !== null || s.toolPreview !== null || s.pointPick !== null || s.arrangeDoc.clickOrder !== null);
  const design = useApp((s) => s.design);
  const objects = useAppShallow((s) => (s.design ? s.design.objects.filter((o) => s.selection.includes(o.id)) : []));
  const decorDrag = useDecor((s) => s.drag !== null);
  const inset = useDrawerWidth();
  const ref = useRef<HTMLDivElement>(null);
  const size = useRef({ w: 0, h: 0 });
  const actions = useActions();
  const quickOn = useQuickZoneOn();
  const room = useApp((s) => Math.min(BAR_MAX, s.viewport.width - 2 * EDGE)) - inset;
  // the signature of what the full bar holds and the room it has: the narrow choice is kept for it
  const [narrowFor, setNarrowFor] = useState('');

  const items = barItems(c, design, objects);
  const allQuick = quickOn ? quickItems(actions, store.getState(), objects, c.engine.features.advancedStitches) : [];
  const base = `${items.join(',')}|${[...new Set(objects.map((o) => o.stitch.type))].join('+')}`;
  const sig = `${base}|${allQuick.join(',')}|${i18n.language}|${room}`;
  const narrow = narrowFor === sig;
  const quick = narrow ? allQuick.filter((q) => !QUICK_OVERFLOW.includes(q)) : allQuick;
  const show = tool === 'select' && !sim && !busy && !decorDrag && objects.length > 0 && (items.length > 0 || quick.length > 0);
  const key = `${base}|${quick.join(',')}`;

  useLayoutEffect(() => {
    const el = ref.current;
    if (!show || !el) return;
    size.current = { w: el.offsetWidth, h: el.offsetHeight };
    const place = (s: AppState) => {
      const b = selectionBox(s);
      if (!b) {
        el.style.visibility = 'hidden';
        return;
      }
      const p = barPosition(worldToScreen(s.view, s.viewport, b.min), worldToScreen(s.view, s.viewport, b.max), size.current, s.viewport, inset, languageDir(s.language) === 'rtl');
      el.style.transform = `translate(${p.x}px, ${p.y}px)`;
      el.style.visibility = '';
    };
    place(store.getState());
    return store.subscribe((s, prev) => {
      if (s.view !== prev.view || s.viewport !== prev.viewport || s.bounds !== prev.bounds || s.selection !== prev.selection) place(s);
    });
  }, [show, store, inset, key, t]);

  // too wide with every quick button: measured before paint, so the full bar never shows (0 = no layout)
  useLayoutEffect(() => {
    const el = ref.current;
    if (show && el && !narrow && el.offsetWidth > Math.max(room, 0)) setNarrowFor(sig);
  }, [show, narrow, room, sig]);

  if (!show) return null;
  const single = objects.length === 1 ? objects[0] : null;
  const info = single ? linkOf(design, single.id) : null;
  const linkable = objects.filter((o) => canLink(o, design));
  const kinds = new Set(linkable.map((o) => linkOf(design, o.id)?.link.kind.type ?? null));
  // ui-fn (arrange/digitize): 'none' = no copies yet (the None button pressed); null = mixed
  const activeKind = kinds.size === 1 ? ([...kinds][0] ?? 'none') : null;
  const runs = objects.filter(isRedworkLine).length;

  return (
    <div
      ref={ref}
      className="k-selbar"
      role="toolbar"
      aria-label={t('layout.bar.label')}
      style={{ visibility: 'hidden' }}
      onDoubleClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => barKeys(e, ref.current)}
    >
      {quick.length > 0 && <QuickZone objects={objects} items={quick} />}
      {items.includes('links') && (
        <LinkKindButtons
          compact
          active={activeKind}
          onActive={() => openLinksPanel(c)}
          onNone={() => void removeDecoration(c)}
          onPick={(ty) => {
            if (single && info?.role === 'source') {
              const b = c.store.getState().bounds[single.id] ?? null;
              void setLinkKind(c, info.link.id, defaultLinkKind(ty, b)).then(() => openLinksPanel(c));
            } else void createLinks(c, ty);
          }}
        />
      )}
      {items.includes('copy') && (
        <button type="button" className="k-btn ghost small" title={t('layout.bar.linkedHint')} onClick={() => openLinksPanel(c)}>
          <Link2 size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.linked')}</span>
        </button>
      )}
      {items.includes('motif') && (
        <button type="button" className="k-btn ghost small" title={t('decor.motif.makeHint')} onClick={() => openMotifPanel(c)}>
          <Spline size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.motif')}</span>
        </button>
      )}
      {items.includes('envelope') && (
        <button
          type="button"
          className="k-btn ghost small"
          title={t('layout.bar.envelopeHint')}
          onClick={() => {
            // the envelope's points on the canvas, its shapes in the function panel
            c.setTool('envelope');
            openEnvelopePanel(c);
          }}
        >
          <Rainbow size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.envelope')}</span>
        </button>
      )}
      {items.includes('branch') && (
        <button type="button" className="k-btn ghost small" title={t('decor.branch.branchHint')} onClick={() => void branchSelection(c, false)}>
          <GitBranch size={14} aria-hidden /> <span className="k-btn-label">{t('decor.branch.branch')}</span>
        </button>
      )}
      {items.includes('redwork') && (
        <button type="button" className="k-btn ghost small" disabled={!runs} title={t('decor.branch.redworkHint')} onClick={() => void branchSelection(c, true)}>
          <Route size={14} aria-hidden /> <span className="k-btn-label">{t('decor.branch.redwork')}</span>
        </button>
      )}
      {items.includes('unbranch') && (
        <button type="button" className="k-btn ghost small" title={t('decor.branch.remove')} onClick={() => void removeBranching(c, unbranchIds(design, objects))}>
          <Unlink size={14} aria-hidden /> <span className="k-btn-label">{t('decor.branch.remove')}</span>
        </button>
      )}
      {items.includes('batch') && (
        <button type="button" className="k-btn ghost small" title={t('decor.applique.batchHint')} onClick={() => void batchAppliques(c)}>
          <Layers size={14} aria-hidden /> <span className="k-btn-label">{t('decor.applique.batch')}</span>
        </button>
      )}
    </div>
  );
}

/** Toolbar keys: ← / → move between the bar's buttons. */
function barKeys(e: RKeyboardEvent, root: HTMLElement | null) {
  if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
  const btns = [...(root?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])];
  const i = btns.indexOf(document.activeElement as HTMLButtonElement);
  if (i < 0) return;
  e.preventDefault();
  e.stopPropagation();
  btns[(i + (e.key === 'ArrowRight' ? 1 : btns.length - 1)) % btns.length]?.focus();
}

// ----- ui-fn (arrange/digitize): in the simulator, what applies at the needle -----

export type NeedleItem = 'split' | 'pins';

/** The buttons the simulator's bar shows for the object being sewn (none for locked objects). */
export function needleItems(c: { engine: { splitObjectAt?: unknown } }, o: KObject | undefined): NeedleItem[] {
  if (!o || o.locked) return [];
  const out: NeedleItem[] = [];
  if (typeof c.engine.splitObjectAt === 'function' && o.shape.type !== 'text') out.push('split');
  out.push('pins');
  return out;
}

const PIN_ITEMS: { kind: PinKind; label: string; hint: string; icon: ReactNode }[] = [
  { kind: 'trim', label: 'decor.sim.trim', hint: 'decor.sim.trimHint', icon: <Scissors size={14} aria-hidden /> },
  { kind: 'stop', label: 'decor.sim.stop', hint: 'decor.sim.stopHint', icon: <OctagonPause size={14} aria-hidden /> },
  {
    kind: 'tie_off',
    label: 'decor.sim.tieOff',
    hint: 'decor.sim.tieOffHint',
    icon: (
      <span className="k-decor-pin-glyph" aria-hidden>
        ∩
      </span>
    ),
  },
];

/** The simulator's bar: above the needle while paused, for the object being sewn. */
function NeedleBar() {
  const { t } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const targetId = useApp((s) => (s.simulator.open && !s.simulator.playing ? (objectAt(s.simObjectStarts, s.simulator.progress)?.id ?? null) : null));
  const obj = useApp((s) => (targetId ? s.design?.objects.find((o) => o.id === targetId) : undefined));
  const inset = useDrawerWidth();
  const ref = useRef<HTMLDivElement>(null);
  const size = useRef({ w: 0, h: 0 });
  const items = needleItems(c, obj);
  const show = items.length > 0;
  const key = items.join(',');

  useLayoutEffect(() => {
    const el = ref.current;
    if (!show || !el) return;
    size.current = { w: el.offsetWidth, h: el.offsetHeight };
    const place = (s: AppState) => {
      const n = s.simulator.open && !s.simulator.playing ? needleTarget(c) : null;
      if (!n) {
        el.style.visibility = 'hidden';
        return;
      }
      const p = worldToScreen(s.view, s.viewport, n.at);
      const at = barPosition(p, p, size.current, s.viewport, inset, languageDir(s.language) === 'rtl');
      el.style.transform = `translate(${at.x}px, ${at.y}px)`;
      el.style.visibility = '';
    };
    place(store.getState());
    return store.subscribe((s, prev) => {
      if (s.view !== prev.view || s.viewport !== prev.viewport || s.simulator !== prev.simulator || s.pattern !== prev.pattern || s.simPattern !== prev.simPattern) place(s);
    });
  }, [show, store, inset, key, t, c]);

  if (!show || !obj) return null;
  const name = obj.name || t(`stitch.${obj.stitch.type}`);
  return (
    <div
      ref={ref}
      className="k-selbar k-selbar-needle"
      role="toolbar"
      aria-label={t('layout.bar.needleLabel', { name })}
      style={{ visibility: 'hidden' }}
      onDoubleClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => barKeys(e, ref.current)}
    >
      {items.includes('split') && (
        <button type="button" className="k-btn ghost small" title={t('decor.sim.splitHint')} onClick={() => void splitAtNeedle(c)}>
          <Split size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.split')}</span>
        </button>
      )}
      {items.includes('pins') && (
        <Menu.Root modal={false}>
          <Menu.Trigger className="k-btn ghost small" title={t('layout.bar.pinsHint')}>
            <MapPin size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.pins')}</span>
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Content className="k-menu k-selbar-menu" align="start" sideOffset={4} collisionPadding={8}>
              {PIN_ITEMS.map((p) => (
                <Menu.Item key={p.kind} className="k-menu-item" title={t(p.hint)} onSelect={() => void pinAtNeedle(c, p.kind)}>
                  <span className="k-menu-icon">{p.icon}</span>
                  {t(p.label)}
                </Menu.Item>
              ))}
            </Menu.Content>
          </Menu.Portal>
        </Menu.Root>
      )}
    </div>
  );
}

/** ui-fn (arrange/digitize): Remove branching for one object takes its whole unit apart; several objects leave their units. */
export function unbranchIds(design: AppState['design'], objects: KObject[]): string[] {
  if (objects.length !== 1) return objects.map((o) => o.id);
  const unit = design?.branches?.find((u) => u.members.includes(objects[0].id));
  return unit ? [...unit.members] : [objects[0].id];
}

export type BarItem = 'links' | 'copy' | 'motif' | 'envelope' | 'branch' | 'redwork' | 'unbranch' | 'batch';

/** The buttons the bar shows for a selection. */
export function barItems(c: Parameters<typeof canBatch>[0], design: AppState['design'], objects: KObject[]): BarItem[] {
  const out: BarItem[] = [];
  if (!objects.length) return out;
  const single = objects.length === 1 ? objects[0] : null;
  const info = single ? linkOf(design, single.id) : null;
  if (info?.role === 'copy') out.push('copy');
  else if (objects.some((o) => canLink(o, design))) out.push('links');
  if (single && !single.locked && isMotifLine(single) && canMakeMotifs(c)) out.push('motif');
  if (single && !single.locked && canEnvelope(single)) out.push('envelope');
  if (objects.length > 1) {
    out.push('branch');
    if (objects.some(isRedworkLine)) out.push('redwork');
  }
  // ui-fn (arrange/digitize): also for one object of a unit (the way out of branching / redwork)
  if (selectionInUnit(design, objects.map((o) => o.id))) out.push('unbranch');
  if (objects.length > 1 && canBatch(c, objects)) out.push('batch');
  return out;
}
