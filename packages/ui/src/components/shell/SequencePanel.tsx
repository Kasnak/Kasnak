// The "color film": objects in sewing order, grouped by consecutive color blocks. Click to
// select (synced with the canvas), drag to reorder, toggle visibility/lock, rename, delete.
// ui-arrange (K1): group rows (AR-08: frames around consecutive members, collapse saved in the
// design, rename, hide / lock the whole group), colour solo on the block heads (CV-11), "sew in
// click order" (SQ-03), Shift+click selects a range, Ctrl/⌘+click toggles.

import { Fragment, useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown, ChevronRight, ChevronUp, Eye, EyeOff, ListOrdered, Lock, MousePointerClick, Trash2 } from 'lucide-react';
import type { Design, Group, GroupId, KObject, ObjectId } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { objectAt } from '../../lib/sim';
import { colorBlocks } from '../../lib/objects';
import { EMPTY_OBJECTS } from '../../store/store';
import { languageDir } from '../../i18n';
// ui-production (K3, CO-08)
import { viewPalette } from '../../production/colorways';
import { ObjectIcon } from '../common/ObjectIcon';
import { contrastText } from '../../lib/color';
import { cmdLabel } from '../../app/labels';
import { groupChain, groupDepth, groupObjects, groupOf, patchDoc, renameGroup, selectGroup, setGroupCollapsed, toggleGroupFlag } from '../../arrange/groups';
import { clearColorSolo, toggleColorSolo } from '../../arrange/threads';
import { applyClickOrder, cancelClickOrder, startClickOrder } from '../../arrange/order';
import { ArrangeHost } from '../../arrange/ArrangeHost';
import { FilmBadges } from '../../decor/FilmBadges'; // ui-decor (K5)
// ui-fixes (owner report 2026-10-26): how the selection is sewn (row), and the folded strip's chip
import { SequenceChip, SequenceDetails } from './SequenceDetails';
import { ConnectGaps } from '../../issues/ConnectGaps'; // wave Z (D-66)

/** A finger that rests this long on a card moves the card; one that moves sooner scrolls the strip (D-121). */
const HOLD_MS = 300;

interface DragState {
  /** A finger: when it came down, and where it last was once it scrolls. */
  finger: { at: number; x: number | null } | null;
  ids: ObjectId[];
  startX: number;
  started: boolean;
  target: number | null;
}

/** A run of the film: one object, or consecutive members of a group (nested by level). */
type Seg = { kind: 'obj'; o: KObject } | { kind: 'group'; group: Group; objects: KObject[]; items: Seg[] };

/** Split consecutive objects into runs of the child groups of `level` (null = top level). */
export function filmSegments(d: Design | null, objs: KObject[], level: GroupId | null = null): Seg[] {
  if (!d?.groups?.length) return objs.map((o) => ({ kind: 'obj', o }));
  const segs: Seg[] = [];
  for (const o of objs) {
    const chain = groupChain(d, o.id);
    let child: Group | undefined;
    if (level === null) child = chain[chain.length - 1];
    else {
      const at = chain.findIndex((g) => g.id === level);
      child = at > 0 ? chain[at - 1] : undefined;
    }
    const last = segs[segs.length - 1];
    if (child && last?.kind === 'group' && last.group.id === child.id) last.objects.push(o);
    else if (child) segs.push({ kind: 'group', group: child, objects: [o], items: [] });
    else segs.push({ kind: 'obj', o });
  }
  for (const s of segs) if (s.kind === 'group') s.items = filmSegments(d, s.objects, s.group.id);
  return segs;
}

export function SequencePanel() {
  const { t } = useTranslation();
  const c = useController();
  // Simulator: the object being sewn now (highlighted).
  const sewing = useApp((s) => (s.simulator.open ? (objectAt(s.simObjectStarts, s.simulator.progress)?.id ?? null) : null));
  const design = useApp((s) => s.design);
  const objects = useApp((s) => s.design?.objects ?? EMPTY_OBJECTS);
  // ui-production (K3, CO-08): the colourway being viewed
  const palette = useApp(viewPalette);
  const selection = useApp((s) => s.selection);
  const open = useApp((s) => s.sequenceOpen);
  const solo = useApp((s) => s.arrangeDoc.colorSolo);
  const clickOrder = useApp((s) => s.arrangeDoc.clickOrder);
  const entered = useApp((s) => s.arrangeDoc.enteredGroup);
  // Group rows add a header line per nesting level: the film grows a little (max 3 levels).
  const depth = useApp((s) => Math.min(3, groupDepth(s.design)));
  const rtl = useApp((s) => languageDir(s.language) === 'rtl');
  const stripRef = useRef<HTMLDivElement>(null);
  const drag = useRef<DragState | null>(null);
  const anchor = useRef<ObjectId | null>(null);
  const [marker, setMarker] = useState<number | null>(null);
  const [renaming, setRenaming] = useState<ObjectId | null>(null);
  const [renamingGroup, setRenamingGroup] = useState<GroupId | null>(null);
  const blocks = colorBlocks(objects);
  const indexOf = new Map(objects.map((o, i) => [o.id, i]));

  // Keep the (first) selected card visible when the selection changes on the canvas.
  useEffect(() => {
    if (!selection.length) return;
    const el = stripRef.current?.querySelector<HTMLElement>(`[data-seq-index="${indexOf.get(selection[0]) ?? -1}"]`);
    el?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selection]);

  const targetFromX = (clientX: number): number => {
    const cards = [...(stripRef.current?.querySelectorAll<HTMLElement>('[data-seq-index]') ?? [])];
    const rects = cards.map((card) => {
      const r = card.getBoundingClientRect();
      return { index: Number(card.dataset.seqIndex), left: r.left, width: r.width };
    });
    return dropIndex(clientX, rects, objects.length, rtl);
  };

  const startDrag = (e: React.PointerEvent, ids: ObjectId[]) => {
    drag.current = { finger: e.pointerType === 'touch' ? { at: e.timeStamp, x: null } : null, ids, startX: e.clientX, started: false, target: null };
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
  };

  const onCardPointerDown = (e: React.PointerEvent, o: KObject) => {
    if (e.button !== 0 || renaming) return;
    const ids = selection.includes(o.id) ? objects.filter((x) => selection.includes(x.id)).map((x) => x.id) : [o.id];
    startDrag(e, ids);
  };

  const onCardPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    if (!d.started && Math.abs(e.clientX - d.startX) < 5) return;
    if (d.finger && !d.started && (d.finger.x !== null || e.timeStamp - d.finger.at < HOLD_MS)) {
      if (stripRef.current) stripRef.current.scrollLeft -= e.clientX - (d.finger.x ?? d.startX);
      d.finger.x = e.clientX;
      return;
    }
    d.started = true;
    d.target = targetFromX(e.clientX);
    setMarker(d.target);
    // auto-scroll near the edges
    const strip = stripRef.current;
    if (strip) {
      const r = strip.getBoundingClientRect();
      if (e.clientX < r.left + 30) strip.scrollLeft -= 12;
      else if (e.clientX > r.right - 30) strip.scrollLeft += 12;
    }
  };

  /** Finish a drag; true when it was a drag or a scroll (not a click). */
  const endDrag = (): boolean => {
    const d = drag.current;
    drag.current = null;
    setMarker(null);
    if (d?.started && d.target !== null) {
      void c.moveInSequence(d.ids, d.target);
      return true;
    }
    return !!d && d.finger?.x != null;
  };

  /** Click on a card: select it exactly (inside its group); Shift = range, Ctrl/⌘ = toggle. */
  const clickObject = (e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }, o: KObject) => {
    const s = c.store.getState();
    // "Sew in click order": the click is collected (in order).
    if (s.arrangeDoc.clickOrder) {
      c.select([o.id]);
      return;
    }
    if (design) patchDoc(c, { enteredGroup: groupOf(design, o.id)?.id ?? null });
    if (e.shiftKey && anchor.current && indexOf.has(anchor.current)) {
      const a = indexOf.get(anchor.current)!;
      const b = indexOf.get(o.id)!;
      const range = objects.slice(Math.min(a, b), Math.max(a, b) + 1).map((x) => x.id);
      c.select([...s.selection.filter((id) => !range.includes(id)), ...range], { exact: true });
      return;
    }
    anchor.current = o.id;
    if (e.ctrlKey || e.metaKey) c.select(s.selection.includes(o.id) ? s.selection.filter((x) => x !== o.id) : [...s.selection, o.id], { exact: true });
    else c.select([o.id], { exact: true });
  };

  const onCardPointerUp = (e: React.PointerEvent, o: KObject) => {
    if (endDrag()) return;
    // While simulating, a click jumps the simulator to where the object starts.
    if (c.store.getState().simulator.open) {
      c.simJumpToObject(o.id);
      return;
    }
    clickObject(e, o);
  };

  const onCardKey = (e: React.KeyboardEvent, o: KObject) => {
    const i = indexOf.get(o.id) ?? 0;
    if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      e.stopPropagation();
      const target = e.key === 'ArrowLeft' ? Math.max(0, i - 1) : Math.min(objects.length, i + 2);
      void c.moveInSequence([o.id], target);
    } else if (e.key === 'F2') {
      e.preventDefault();
      setRenaming(o.id);
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      clickObject(e, o);
    }
  };

  const toggle = (o: KObject, field: 'visible' | 'locked') =>
    void c.updateObjects([o.id], (x) => ({ ...x, [field]: !x[field] }), cmdLabel(field === 'visible' ? 'cmd.visibility' : 'cmd.lock'));

  /** A colour block's eye / lock: per object (blocks may cut through groups), one undo step.
   *  None hidden (locked) → hide (lock) all; some or all → show (unlock) all. */
  const toggleBlock = (objs: KObject[], field: 'visible' | 'locked') => {
    const value = field === 'visible' ? !objs.every((o) => o.visible) : !objs.some((o) => o.locked);
    void c.updateObjects(
      objs.map((o) => o.id),
      (x) => ({ ...x, [field]: value }),
      cmdLabel(field === 'visible' ? 'arr.cmd.blockVisibility' : 'arr.cmd.blockLock'),
    );
  };

  const renderCard = (o: KObject): ReactNode => {
    const i = indexOf.get(o.id) ?? 0;
    const sel = selection.includes(o.id);
    const clicked = clickOrder ? clickOrder.indexOf(o.id) : -1;
    return (
      <div className="k-seq-slot" key={o.id}>
        {marker === i && <span className="k-seq-marker" aria-hidden />}
        <div
          role="option"
          aria-selected={sel}
          tabIndex={0}
          data-seq-index={i}
          className={`k-seq-card${sel ? ' selected' : ''}${o.visible ? '' : ' hidden-obj'}${o.locked ? ' locked' : ''}${sewing === o.id ? ' sewing' : ''}`}
          aria-current={sewing === o.id ? 'step' : undefined}
          onPointerDown={(e) => onCardPointerDown(e, o)}
          onPointerMove={onCardPointerMove}
          onPointerUp={(e) => onCardPointerUp(e, o)}
          onDoubleClick={() => setRenaming(o.id)}
          onKeyDown={(e) => onCardKey(e, o)}
          title={o.stitch.type === 'applique' ? `${o.name}
${t('sequence.appliqueHint')}` : o.name}
        >
          <span className="k-seq-num">{i + 1}</span>
          {clicked >= 0 && (
            <span className="k-seq-clicked" aria-label={t('arr.clickOrder.badge', { n: clicked + 1 })}>
              {clicked + 1}
            </span>
          )}
          <span className="k-seq-icon">
            <ObjectIcon obj={o} size={14} />
            {o.stitch.type === 'applique' && (
              // One object, sewn in three stages with a machine stop after the first two.
              <span className="k-seq-stages" role="img" aria-label={t('sequence.appliqueStages')}>
                <i className="placement" />
                <i className="tack" />
                <i className="cover" />
              </span>
            )}
            {/* ui-decor (K5): linked copy, branch / redwork unit, pinned machine functions */}
            <FilmBadges o={o} />
          </span>
          {renaming === o.id ? (
            <input
              className="k-seq-rename"
              autoFocus
              aria-label={t('props.name')}
              defaultValue={o.name}
              onPointerDown={(e) => e.stopPropagation()}
              onKeyDown={(e) => {
                e.stopPropagation();
                if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                if (e.key === 'Escape') setRenaming(null);
              }}
              onBlur={(e) => {
                const name = e.target.value.trim();
                setRenaming(null);
                if (name && name !== o.name) void c.updateObjects([o.id], (x) => ({ ...x, name }), cmdLabel('cmd.rename'));
              }}
            />
          ) : (
            <span className="k-seq-name">{o.name || t(`stitch.${o.stitch.type}`)}</span>
          )}
          <span className="k-seq-actions" onPointerDown={(e) => e.stopPropagation()} onPointerUp={(e) => e.stopPropagation()}>
            <button
              type="button"
              className={`k-mini-btn${o.visible ? '' : ' on'}`}
              aria-label={o.visible ? t('props.hide') : t('props.show')}
              title={o.visible ? t('props.hide') : t('props.show')}
              onClick={() => toggle(o, 'visible')}
            >
              {o.visible ? <Eye size={12} /> : <EyeOff size={12} />}
            </button>
            <button
              type="button"
              className={`k-mini-btn${o.locked ? ' on' : ''}`}
              aria-label={o.locked ? t('props.unlock') : t('props.lock')}
              title={o.locked ? t('props.unlock') : t('props.lock')}
              onClick={() => toggle(o, 'locked')}
            >
              <Lock size={12} />
            </button>
            <button type="button" className="k-mini-btn danger" aria-label={t('menu.delete')} title={t('menu.delete')} onClick={() => void c.deleteObjects([o.id])}>
              <Trash2 size={12} />
            </button>
          </span>
        </div>
      </div>
    );
  };

  const renderGroup = (seg: Extract<Seg, { kind: 'group' }>, key: string): ReactNode => {
    const g = seg.group;
    const all = design ? groupObjects(design, g.id) : [];
    const members = objects.filter((o) => all.includes(o.id));
    const visible = members.every((o) => o.visible);
    const locked = members.every((o) => o.locked);
    const sel = all.length > 0 && all.every((id) => selection.includes(id));
    const name = g.name || t('arr.groups.defaultName');
    const collapsed = !!g.collapsed;
    const first = seg.objects[0];
    const runIds = seg.objects.map((o) => o.id);
    const onGroupClick = (e: React.MouseEvent) => {
      if (c.store.getState().arrangeDoc.clickOrder) {
        c.select(runIds);
        return;
      }
      selectGroup(c, g.id, e.shiftKey || e.ctrlKey || e.metaKey);
    };
    return (
      <div
        key={key}
        className={`k-seq-group${collapsed ? ' collapsed' : ''}${sel ? ' selected' : ''}${entered === g.id ? ' entered' : ''}`}
        role="group"
        aria-label={t('arr.groups.label', { name, count: all.length })}
      >
        <div className="k-seq-group-head">
          <button
            type="button"
            className="k-mini-btn"
            aria-expanded={!collapsed}
            aria-label={t(collapsed ? 'arr.groups.expand' : 'arr.groups.collapse', { name })}
            title={t(collapsed ? 'arr.groups.expand' : 'arr.groups.collapse', { name })}
            onClick={() => void setGroupCollapsed(c, g.id, !collapsed)}
          >
            {collapsed ? <ChevronRight size={11} /> : <ChevronDown size={11} />}
          </button>
          <button type="button" className="k-seq-group-name" title={t('arr.groups.nameHint', { name })} onClick={onGroupClick} onDoubleClick={() => setRenamingGroup(g.id)}>
            {name}
          </button>
          <button
            type="button"
            className={`k-mini-btn${visible ? '' : ' on'}`}
            aria-label={t(visible ? 'arr.groups.hide' : 'arr.groups.show', { name })}
            title={t(visible ? 'arr.groups.hide' : 'arr.groups.show', { name })}
            onClick={() => void toggleGroupFlag(c, g.id, 'visible')}
          >
            {visible ? <Eye size={11} /> : <EyeOff size={11} />}
          </button>
          <button
            type="button"
            className={`k-mini-btn${locked ? ' on' : ''}`}
            aria-label={t(locked ? 'arr.groups.unlock' : 'arr.groups.lock', { name })}
            title={t(locked ? 'arr.groups.unlock' : 'arr.groups.lock', { name })}
            onClick={() => void toggleGroupFlag(c, g.id, 'locked')}
          >
            <Lock size={11} />
          </button>
        </div>
        {renamingGroup === g.id && (
          <input
            className="k-seq-rename k-seq-group-rename"
            autoFocus
            aria-label={t('arr.groups.rename')}
            defaultValue={g.name}
            onPointerDown={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
              if (e.key === 'Escape') setRenamingGroup(null);
            }}
            onBlur={(e) => {
              setRenamingGroup(null);
              void renameGroup(c, g.id, e.target.value);
            }}
          />
        )}
        {collapsed ? (
          <div className="k-seq-slot">
            {marker === (indexOf.get(first.id) ?? -1) && <span className="k-seq-marker" aria-hidden />}
            <div
              role="option"
              aria-selected={sel}
              tabIndex={0}
              data-seq-index={indexOf.get(first.id)}
              className={`k-seq-card k-seq-group-card${sel ? ' selected' : ''}${visible ? '' : ' hidden-obj'}${locked ? ' locked' : ''}`}
              title={name}
              onPointerDown={(e) => {
                if (e.button === 0) startDrag(e, sel ? objects.filter((x) => selection.includes(x.id)).map((x) => x.id) : runIds);
              }}
              onPointerMove={onCardPointerMove}
              onPointerUp={(e) => {
                if (!endDrag()) onGroupClick(e);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  selectGroup(c, g.id);
                }
              }}
            >
              <span className="k-seq-num">{(indexOf.get(first.id) ?? 0) + 1}</span>
              <span className="k-seq-icon">
                <ObjectIcon obj={first} size={14} />
              </span>
              <span className="k-seq-name">{t('arr.groups.count', { count: seg.objects.length })}</span>
            </div>
          </div>
        ) : (
          <div className="k-seq-group-items">{seg.items.map((s, k) => renderSeg(s, `${key}.${k}`))}</div>
        )}
      </div>
    );
  };

  const renderSeg = (s: Seg, key: string): ReactNode => (s.kind === 'obj' ? renderCard(s.o) : renderGroup(s, key));

  const soloThread = solo ? palette[solo.thread] : undefined;

  return (
    <section
      className={`k-sequence${open ? '' : ' collapsed'}${depth ? ' k-arr-has-groups' : ''}`}
      style={depth ? { ['--arr-group-depth' as string]: depth } : undefined}
      aria-label={t('sequence.title')}
    >
      <header className="k-sequence-header">
        <button type="button" className="k-sequence-toggle" aria-expanded={open} onClick={() => c.setPref('sequenceOpen', !open)}>
          {open ? <ChevronDown size={14} aria-hidden /> : <ChevronUp size={14} aria-hidden />}
          <span>{t('sequence.title')}</span>
          <span className="k-badge">{objects.length}</span>
        </button>
        {/* ui-fn (arrange/digitize), audit: how the selection is sewn sits in the header (it took a
            row of canvas height); the hint shows while nothing is selected */}
        {open && objects.length > 0 && !clickOrder && !soloThread && !selection.length && <span className="k-sequence-hint">{t('sequence.hint')}</span>}
        {open && !clickOrder && selection.length > 0 && <SequenceDetails />}
        {/* ui-fixes (owner report 2026-10-26) */}
        {!open && <SequenceChip />}
        {open && clickOrder && (
          <span className="k-sequence-hint k-arr-live" role="status">
            {t('arr.clickOrder.status', { count: clickOrder.length })}
          </span>
        )}
        {soloThread && !clickOrder && (
          <span className="k-arr-solo-chip" role="status">
            <span className="k-chip-dot" style={{ background: soloThread.color }} aria-hidden />
            {t(solo?.hide ? 'arr.solo.hidingOthers' : 'arr.solo.showing', { name: soloThread.name })}
            <button type="button" className="k-btn ghost small" onClick={() => clearColorSolo(c)}>
              {t('arr.solo.showAll')}
            </button>
          </span>
        )}
        {open &&
          (clickOrder ? (
            <span className="k-arr-header-actions">
              <button type="button" className="k-btn primary small" disabled={!clickOrder.length} onClick={() => void applyClickOrder(c)}>
                {t('arr.clickOrder.apply')}
              </button>
              <button type="button" className="k-btn ghost small" onClick={() => cancelClickOrder(c)}>
                {t('common.cancel')}
              </button>
            </span>
          ) : (
            <span className="k-arr-header-actions">
              {/* wave Z (D-66): connect gaps instead of trimming */}
              {objects.length > 1 && <ConnectGaps />}
              <button type="button" className="k-btn ghost small" disabled={objects.length < 2} onClick={() => startClickOrder(c)} title={t('arr.clickOrder.hint')}>
                <MousePointerClick size={14} aria-hidden /> {t('arr.clickOrder.start')}
              </button>
              <button type="button" className="k-btn ghost small" disabled={objects.length < 2} onClick={() => void c.autoSequence()} title={t('sequence.autoHint')}>
                <ListOrdered size={14} aria-hidden /> {t('sequence.auto')}
              </button>
            </span>
          ))}
      </header>
      {open && (
        <div className="k-sequence-strip" data-one={selection.length === 1 || undefined} ref={stripRef} role="listbox" aria-multiselectable="true" aria-label={t('sequence.title')}>
          {objects.length === 0 && <div className="k-sequence-empty">{t('sequence.empty')}</div>}
          {blocks.map((b, bi) => {
            const th = palette[b.thread];
            const soloed = solo?.thread === b.thread;
            const dimmed = !!solo && !soloed;
            const name = th?.name ?? '?';
            const all = b.objects.length;
            const hidden = b.objects.filter((o) => !o.visible).length;
            const locked = b.objects.filter((o) => o.locked).length;
            const hideKey = !hidden ? 'arr.block.hide' : hidden === all ? 'arr.block.show' : 'arr.block.showMixed';
            const lockKey = !locked ? 'arr.block.lock' : locked === all ? 'arr.block.unlock' : 'arr.block.unlockMixed';
            return (
              <div className={`k-color-block${dimmed ? ' k-arr-dimmed' : ''}`} key={`${bi}-${b.start}`} style={{ ['--block-color' as string]: th?.color ?? '#888' }}>
                <button
                  type="button"
                  className={`k-color-block-head k-arr-solo-btn${soloed ? ' on' : ''}`}
                  aria-pressed={soloed}
                  title={`${th ? `${b.thread + 1}. ${th.name}` : ''}\n${t('arr.solo.hint')}`}
                  onClick={(e) => toggleColorSolo(c, b.thread, e.altKey)}
                >
                  <span className="k-chip-dot" style={{ background: th?.color, color: contrastText(th?.color ?? '#888') }}>
                    {b.thread + 1}
                  </span>
                  <span className="k-color-block-name">{name}</span>
                </button>
                {/* hide / lock the whole block; shown on hover and focus, and while any object is hidden or locked */}
                <span className={`k-color-block-actions${hidden || locked ? ' active' : ''}`}>
                  <button
                    type="button"
                    className={`k-mini-btn${hidden === all ? ' on' : hidden ? ' mixed' : ''}`}
                    aria-label={t(hideKey, { name })}
                    title={t(hideKey, { name })}
                    onClick={() => toggleBlock(b.objects, 'visible')}
                  >
                    {hidden === all ? <EyeOff size={12} /> : <Eye size={12} />}
                  </button>
                  <button
                    type="button"
                    className={`k-mini-btn${locked === all ? ' on' : locked ? ' mixed' : ''}`}
                    aria-label={t(lockKey, { name })}
                    title={t(lockKey, { name })}
                    onClick={() => toggleBlock(b.objects, 'locked')}
                  >
                    <Lock size={12} />
                  </button>
                </span>
                <div className="k-color-block-items">
                  {filmSegments(design, b.objects).map((s, k) => (
                    <Fragment key={s.kind === 'obj' ? s.o.id : `g${bi}.${k}`}>{renderSeg(s, `g${bi}.${k}`)}</Fragment>
                  ))}
                </div>
              </div>
            );
          })}
          {marker === objects.length && <span className="k-seq-marker end" aria-hidden />}
        </div>
      )}
      {/* Arrange commands' canvas layer, keyboard and clipboard hooks (ui-arrange, K1). */}
      <ArrangeHost />
    </section>
  );
}

/** Where a card dropped at `x` goes in the sewing order: before the first card whose middle it has not passed (the strip runs right to left in Arabic and Hebrew, D-116). */
export function dropIndex(x: number, cards: { index: number; left: number; width: number }[], count: number, rtl = false): number {
  if (cards.length === 0) return 0;
  for (const c of cards) {
    const mid = c.left + c.width / 2;
    if (rtl ? x > mid : x < mid) return c.index;
  }
  return count;
}
