// The "color film": objects in sewing order, grouped by consecutive color blocks. Click to
// select (synced with the canvas), drag to reorder, toggle visibility/lock, rename, delete.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown, ChevronUp, Eye, EyeOff, ListOrdered, Lock, Trash2 } from 'lucide-react';
import type { KObject, ObjectId } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { objectAt } from '../../lib/sim';
import { colorBlocks } from '../../lib/objects';
import { EMPTY_OBJECTS, EMPTY_THREADS } from '../../store/store';
import { ObjectIcon } from '../common/ObjectIcon';
import { contrastText } from '../../lib/color';
import { cmdLabel } from '../../app/labels';

interface DragState {
  ids: ObjectId[];
  startX: number;
  started: boolean;
  target: number | null;
}

export function SequencePanel() {
  const { t } = useTranslation();
  const c = useController();
  // Simulator: the object being sewn now (highlighted).
  const sewing = useApp((s) => (s.simulator.open ? (objectAt(s.simObjectStarts, s.simulator.progress)?.id ?? null) : null));
  const objects = useApp((s) => s.design?.objects ?? EMPTY_OBJECTS);
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  const selection = useApp((s) => s.selection);
  const open = useApp((s) => s.sequenceOpen);
  const stripRef = useRef<HTMLDivElement>(null);
  const drag = useRef<DragState | null>(null);
  const [marker, setMarker] = useState<number | null>(null);
  const [renaming, setRenaming] = useState<ObjectId | null>(null);
  const blocks = colorBlocks(objects);
  const indexOf = new Map(objects.map((o, i) => [o.id, i]));

  // Keep the (first) selected card visible when the selection changes on the canvas.
  useEffect(() => {
    if (!selection.length) return;
    const el = stripRef.current?.querySelector<HTMLElement>(`[data-seq-index="${indexOf.get(selection[0]) ?? -1}"]`);
    el?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selection]);

  const targetFromX = (clientX: number): number => {
    const cards = stripRef.current?.querySelectorAll<HTMLElement>('[data-seq-index]');
    if (!cards || cards.length === 0) return 0;
    for (const card of cards) {
      const r = card.getBoundingClientRect();
      if (clientX < r.left + r.width / 2) return Number(card.dataset.seqIndex);
    }
    return objects.length;
  };

  const onCardPointerDown = (e: React.PointerEvent, o: KObject) => {
    if (e.button !== 0 || renaming) return;
    const ids = selection.includes(o.id) ? objects.filter((x) => selection.includes(x.id)).map((x) => x.id) : [o.id];
    drag.current = { ids, startX: e.clientX, started: false, target: null };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };

  const onCardPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    if (!d.started && Math.abs(e.clientX - d.startX) < 5) return;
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

  const onCardPointerUp = (e: React.PointerEvent, o: KObject) => {
    const d = drag.current;
    drag.current = null;
    setMarker(null);
    if (d?.started && d.target !== null) {
      void c.moveInSequence(d.ids, d.target);
      return;
    }
    // While simulating, a click jumps the simulator to where the object starts.
    if (c.store.getState().simulator.open) {
      c.simJumpToObject(o.id);
      return;
    }
    // plain click = select
    if (e.shiftKey || e.ctrlKey || e.metaKey) c.toggleSelect(o.id);
    else c.select([o.id]);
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
      c.select([o.id]);
    }
  };

  const toggle = (o: KObject, field: 'visible' | 'locked') =>
    void c.updateObjects([o.id], (x) => ({ ...x, [field]: !x[field] }), t(field === 'visible' ? 'cmd.visibility' : 'cmd.lock'));

  return (
    <section className={`k-sequence${open ? '' : ' collapsed'}`} aria-label={t('sequence.title')}>
      <header className="k-sequence-header">
        <button type="button" className="k-sequence-toggle" aria-expanded={open} onClick={() => c.setPref('sequenceOpen', !open)}>
          {open ? <ChevronDown size={14} aria-hidden /> : <ChevronUp size={14} aria-hidden />}
          <span>{t('sequence.title')}</span>
          <span className="k-badge">{objects.length}</span>
        </button>
        {open && objects.length > 0 && <span className="k-sequence-hint">{t('sequence.hint')}</span>}
        {open && (
          <button type="button" className="k-btn ghost small" disabled={objects.length < 2} onClick={() => void c.autoSequence()} title={t('sequence.autoHint')}>
            <ListOrdered size={14} aria-hidden /> {t('sequence.auto')}
          </button>
        )}
      </header>
      {open && (
        <div className="k-sequence-strip" ref={stripRef} role="listbox" aria-multiselectable="true" aria-label={t('sequence.title')}>
          {objects.length === 0 && <div className="k-sequence-empty">{t('sequence.empty')}</div>}
          {blocks.map((b, bi) => {
            const th = palette[b.thread];
            return (
              <div className="k-color-block" key={`${bi}-${b.start}`} style={{ ['--block-color' as string]: th?.color ?? '#888' }}>
                <div className="k-color-block-head" title={th ? `${b.thread + 1}. ${th.name}` : ''}>
                  <span className="k-chip-dot" style={{ background: th?.color, color: contrastText(th?.color ?? '#888') }}>
                    {b.thread + 1}
                  </span>
                  <span className="k-color-block-name">{th?.name ?? '?'}</span>
                </div>
                <div className="k-color-block-items">
                  {b.objects.map((o) => {
                    const i = indexOf.get(o.id) ?? 0;
                    const sel = selection.includes(o.id);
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
                            <button
                              type="button"
                              className="k-mini-btn danger"
                              aria-label={t('menu.delete')}
                              title={t('menu.delete')}
                              onClick={() => void c.deleteObjects([o.id])}
                            >
                              <Trash2 size={12} />
                            </button>
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })}
          {marker === objects.length && <span className="k-seq-marker end" aria-hidden />}
        </div>
      )}
    </section>
  );
}
