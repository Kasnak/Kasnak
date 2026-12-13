// Canvas comments: every user action is one undo step replacing `Design.comments` (`set_comments`).
// The engine moves attached comments with their object and detaches them when it is deleted.

import { newId, type Design, type DesignComment, type ObjectId, type Point } from '@kasnak/engine-api';
import type { TFunction } from 'i18next';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';
import { commentsStore } from './state';

export const commentsOf = (d: Design | null | undefined): DesignComment[] => d?.comments ?? [];

/** The name shown for the object a comment is attached to (null = not attached / gone). */
export function objectName(d: Design | null | undefined, id: ObjectId | null | undefined, t: TFunction): string | null {
  const o = id ? d?.objects.find((x) => x.id === id) : undefined;
  return o ? o.name || t(`stitch.${o.stitch.type}`) : null;
}

/** Replace the list as one undo step; `build` gets the current list (null = no change). */
export function commitComments(c: Controller, build: (cur: DesignComment[]) => DesignComment[] | null, labelKey: string): Promise<boolean> {
  return c.exec((d) => {
    const comments = build(commentsOf(d));
    return comments ? c.batch([{ type: 'set_comments', comments }], cmdLabel(labelKey)) : null;
  });
}

const change = (id: string, patch: (x: DesignComment) => DesignComment | null) => (cur: DesignComment[]) => {
  const i = cur.findIndex((x) => x.id === id);
  const next = i < 0 ? null : patch(cur[i]);
  return next ? cur.map((x, j) => (j === i ? next : x)) : null;
};

export function addComment(c: Controller, at: Point, object: ObjectId | null, text: string): Promise<boolean> {
  const item: DesignComment = { id: newId(), at, text, object, author: 'user', created: new Date().toISOString() };
  return commitComments(c, (cur) => [...cur, item], 'comments.cmd.add');
}

export const editComment = (c: Controller, id: string, text: string) =>
  commitComments(c, change(id, (x) => (x.text === text ? null : { ...x, text })), 'comments.cmd.edit');

export const setResolved = (c: Controller, id: string, resolved: boolean) =>
  commitComments(c, change(id, (x) => (!!x.resolved === resolved ? null : { ...x, resolved })), resolved ? 'comments.cmd.resolve' : 'comments.cmd.reopen');

export const deleteComment = (c: Controller, id: string) => commitComments(c, (cur) => (cur.some((x) => x.id === id) ? cur.filter((x) => x.id !== id) : null), 'comments.cmd.delete');

/** Move a pin; dropped on an object it is attached to it, on empty canvas it is detached. */
export function moveComment(c: Controller, id: string, at: Point, object: ObjectId | null): Promise<boolean> {
  const old = commentsOf(c.store.getState().design).find((x) => x.id === id);
  const was = old?.object ?? null;
  const label = was === object ? 'comments.cmd.move' : object ? 'comments.cmd.attach' : 'comments.cmd.detach';
  return commitComments(c, change(id, (x) => ({ ...x, at, object })), label);
}

// ----- the popover ------------------------------------------------------------------------------

/** Close the popover; `save` keeps what was typed (a new comment needs some text). */
export function finishEdit(c: Controller, save: boolean): Promise<boolean> {
  const st = commentsStore(c);
  const e = st.getState().edit;
  if (!e) return Promise.resolve(false);
  st.setState({ edit: null });
  const text = e.text.trim();
  if (!save || !text) return Promise.resolve(false);
  return e.id === null ? addComment(c, e.at, e.object, text) : editComment(c, e.id, text);
}

/** Start a new comment at `at` (the comment tool). */
export function startDraft(c: Controller, at: Point, object: ObjectId | null): void {
  void finishEdit(c, true);
  commentsStore(c).setState({ show: true, edit: { tab: c.store.getState().activeTab, id: null, at, object, text: '' } });
}

/** Open comment `id`'s popover (closing another one, keeping its text). */
export function openComment(c: Controller, id: string): void {
  const s = c.store.getState();
  const x = commentsOf(s.design).find((y) => y.id === id);
  if (commentsStore(c).getState().edit?.id === id) return;
  void finishEdit(c, true);
  if (x) commentsStore(c).setState({ show: true, edit: { tab: s.activeTab, id, at: x.at, object: x.object ?? null, text: x.text } });
}

/** The list: bring the pin into view and open it. */
export function focusComment(c: Controller, id: string): void {
  const x = commentsOf(c.store.getState().design).find((y) => y.id === id);
  if (!x) return;
  c.centerOn({ min: x.at, max: x.at });
  openComment(c, id);
}
