// Canvas comments on the canvas: numbered pins above the stitches, guides and handles, the same
// screen size at every zoom. Each pin is a button that works with any tool: a click opens its
// non-modal popover (text, Resolve / Reopen, Delete), a drag moves it (one undo step on release;
// dropped on an object = attached to it, on empty canvas = detached). Hidden while the simulator
// is open and while "Show on canvas" is off. A DOM layer of the editor canvas, so engine renders
// (Final look, PNG export, thumbnails, reports) never contain pins.

import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Check, Sparkles } from 'lucide-react';
import type { DesignComment, Point } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { screenToWorld, worldToScreen } from '../lib/view';
import { applyToPoint } from '../tools/handles';
import { commentsOf, deleteComment, finishEdit, moveComment, objectName, openComment, setResolved } from './commands';
import { commentsStore, useComments, type CommentEdit } from './state';

/** Pointer travel (screen px) that makes a press on a pin a drag. */
const DRAG_PX = 3;

const stop = (e: { stopPropagation(): void }) => e.stopPropagation();

export function CommentsLayer() {
  const design = useApp((s) => s.design);
  const sim = useApp((s) => s.simulator.open);
  const tab = useApp((s) => s.activeTab);
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const dragTransform = useApp((s) => s.dragTransform);
  const selection = useApp((s) => s.selection);
  const show = useComments((s) => s.show);
  const edit = useComments((s) => (s.edit?.tab === tab ? s.edit : null));
  if (sim || !design) return null;
  const list = commentsOf(design);
  const toScreen = (p: Point) => worldToScreen(view, viewport, p);
  // attached pins follow their object while it is being moved, before the engine has the change
  const live = (x: DesignComment) => (dragTransform && x.object && selection.includes(x.object) ? applyToPoint(dragTransform, x.at) : x.at);
  return (
    <div className="k-comments-layer">
      {list.map((x, i) => ((show || edit?.id === x.id) ? <Pin key={x.id} comment={x} n={i + 1} at={toScreen(live(x))} edit={edit?.id === x.id ? edit : null} /> : null))}
      {edit && edit.id === null && <Pin n={list.length + 1} at={toScreen(edit.at)} edit={edit} />}
    </div>
  );
}

/** One pin (`comment` missing = the new one being written). */
function Pin({ comment, n, at, edit }: { comment?: DesignComment; n: number; at: Point; edit: CommentEdit | null }) {
  const { t } = useTranslation();
  const c = useController();
  const name = useApp((s) => objectName(s.design, comment ? comment.object : edit?.object, t));
  const [drag, setDrag] = useState<Point | null>(null);
  const press = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const wasDrag = useRef(false);
  const delta = (e: { clientX: number; clientY: number }, p: { x: number; y: number }) => ({ x: at.x + e.clientX - p.x, y: at.y + e.clientY - p.y });
  // the new pin only marks the spot: a press on it neither places another one nor closes it
  const draftHandlers = {
    onPointerDown: (e: React.PointerEvent<HTMLButtonElement>) => {
      e.stopPropagation();
      e.preventDefault();
    },
  };
  const handlers = !comment ? draftHandlers : {
    onPointerDown: (e: React.PointerEvent<HTMLButtonElement>) => {
      if (e.button !== 0) return;
      // the canvas tool never sees a press on a pin
      e.stopPropagation();
      e.currentTarget.setPointerCapture?.(e.pointerId);
      press.current = { x: e.clientX, y: e.clientY, moved: false };
      wasDrag.current = false;
    },
    onPointerMove: (e: React.PointerEvent<HTMLButtonElement>) => {
      const p = press.current;
      if (!p) return;
      e.stopPropagation();
      if (!p.moved && Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_PX) return;
      p.moved = true;
      setDrag(delta(e, p));
    },
    onPointerUp: (e: React.PointerEvent<HTMLButtonElement>) => {
      const p = press.current;
      if (!p) return;
      e.stopPropagation();
      press.current = null;
      wasDrag.current = p.moved;
      if (!p.moved) return;
      const s = c.store.getState();
      const w = screenToWorld(s.view, s.viewport, delta(e, p));
      const world = { x: Math.round(w.x * 100) / 100, y: Math.round(w.y * 100) / 100 };
      void c
        .hitTest(world, 5 / s.view.zoom)
        .then((obj) => moveComment(c, comment.id, world, obj))
        .finally(() => setDrag(null));
    },
    onPointerCancel: () => {
      press.current = null;
      setDrag(null);
    },
    onClick: () => {
      if (wasDrag.current) {
        wasDrag.current = false;
        return;
      }
      if (edit) void finishEdit(c, true);
      else openComment(c, comment.id);
    },
  };
  const pos = drag ?? at;
  const cls = `k-comment-pin${comment?.resolved ? ' resolved' : ''}${comment?.author === 'assistant' ? ' assistant' : ''}${comment ? '' : ' draft'}${edit ? ' open' : ''}${drag ? ' dragging' : ''}`;
  const title = comment ? [comment.text, name && t('comments.attachedTo', { name })].filter(Boolean).join('\n') : undefined;
  return (
    <Popover.Root open={!!edit} onOpenChange={(o) => !o && void finishEdit(c, true)}>
      <Popover.Anchor asChild>
        <button
          type="button"
          className={cls}
          style={{ left: pos.x, top: pos.y }}
          aria-label={t('comments.pin', { n })}
          aria-expanded={!!edit}
          title={title}
          data-comment={comment?.id}
          onDoubleClick={(e) => e.stopPropagation()}
          {...handlers}
        >
          {comment?.resolved ? <Check size={12} strokeWidth={3} aria-hidden /> : n}
          {comment?.author === 'assistant' && <Sparkles className="k-comment-ai" size={11} aria-hidden />}
        </button>
      </Popover.Anchor>
      {edit && <CommentPopover comment={comment} n={n} edit={edit} name={name} />}
    </Popover.Root>
  );
}

function CommentPopover({ comment, n, edit, name }: { comment?: DesignComment; n: number; edit: CommentEdit; name: string | null }) {
  const { t } = useTranslation();
  const c = useController();
  const ref = useRef<HTMLTextAreaElement>(null);
  const title = t('comments.pin', { n });
  return (
    <Popover.Portal>
      <Popover.Content
        className="k-popover k-comment-pop"
        side="right"
        align="start"
        sideOffset={8}
        collisionPadding={8}
        // follow the pin while the view pans / zooms
        updatePositionStrategy="always"
        aria-label={title}
        // React events bubble out of the portal to the canvas, whose press focuses it (closing
        // this popover before a button's click) and runs the tool
        onPointerDown={stop}
        onDoubleClick={stop}
        onContextMenu={stop}
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          const el = ref.current;
          el?.focus();
          el?.setSelectionRange(el.value.length, el.value.length);
        }}
        onEscapeKeyDown={(e) => {
          // Esc cancels the comment only (not the tool / selection)
          e.preventDefault();
          e.stopPropagation();
          void finishEdit(c, false);
        }}
      >
        <h4 className="k-popover-title">
          {title}
          {comment?.author === 'assistant' && ` · ${t('comments.assistant')}`}
        </h4>
        {name && <p className="k-popover-hint">{t('comments.attachedTo', { name })}</p>}
        <textarea
          ref={ref}
          className="k-textarea"
          rows={3}
          value={edit.text}
          placeholder={t('comments.placeholder')}
          aria-label={t('comments.text')}
          onChange={(e) => commentsStore(c).setState({ edit: { ...edit, text: e.target.value } })}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void finishEdit(c, true);
            }
          }}
        />
        <p className="k-field-hint k-key-words">{t('comments.keys')}</p>
        <div className="k-comment-actions">
          {comment && (
            <button
              type="button"
              className="k-btn ghost small"
              onClick={() => {
                void finishEdit(c, true);
                void setResolved(c, comment.id, !comment.resolved);
              }}
            >
              {comment.resolved ? t('comments.reopen') : t('comments.resolve')}
            </button>
          )}
          {comment && (
            <button
              type="button"
              className="k-btn ghost small danger"
              onClick={() => {
                commentsStore(c).setState({ edit: null });
                void deleteComment(c, comment.id);
              }}
            >
              {t('comments.delete')}
            </button>
          )}
          <button type="button" className="k-btn small primary" disabled={!edit.text.trim()} onClick={() => void finishEdit(c, true)}>
            {t('comments.save')}
          </button>
        </div>
      </Popover.Content>
    </Popover.Portal>
  );
}
