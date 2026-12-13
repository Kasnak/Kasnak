// Canvas comments: the status bar button (next to the issues) with the list in a non-modal popover.
// Open / Resolved / All filter, "Show on canvas" (a view setting of the session, not a design
// change); clicking an entry brings its pin into view and opens it.

import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { MessageSquare } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { Segmented, Switch } from '../components/common/controls';
import { commentsOf, focusComment, objectName } from './commands';
import { commentsStore, useComments, type CommentFilter } from './state';

const FILTERS: CommentFilter[] = ['open', 'resolved', 'all'];

export function CommentsButton() {
  const { t } = useTranslation();
  const list = useApp((s) => s.design?.comments);
  const [open, setOpen] = useState(false);
  const jumping = useRef(false);
  if (!list?.length) return null;
  const openCount = list.filter((x) => !x.resolved).length;
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger className="k-status-warnings k-status-comments" aria-label={t('comments.button', { count: openCount })} title={t('comments.title')}>
        <MessageSquare size={14} aria-hidden />
        {openCount}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          className="k-popover k-comments-popover"
          side="top"
          align="end"
          sideOffset={6}
          collisionPadding={8}
          onCloseAutoFocus={(e) => {
            // a jump hands the focus to the pin's popover
            if (jumping.current) e.preventDefault();
            jumping.current = false;
          }}
        >
          <CommentsList
            onJump={() => {
              jumping.current = true;
              setOpen(false);
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

export function CommentsList({ onJump }: { onJump: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const show = useComments((s) => s.show);
  const filter = useComments((s) => s.filter);
  // numbered by list position, like the pins and the AI assistant's tools
  const rows = commentsOf(design)
    .map((x, i) => ({ x, n: i + 1 }))
    .filter(({ x }) => filter === 'all' || (filter === 'resolved') === !!x.resolved);
  return (
    <>
      <div className="k-issues-head">
        <h4 className="k-popover-title">{t('comments.title')}</h4>
        <span className="k-comments-show">{t('comments.showPins')}</span>
        <Switch checked={show} onChange={(v) => commentsStore(c).setState({ show: v })} label={t('comments.showPins')} />
      </div>
      <Segmented
        value={filter}
        ariaLabel={t('comments.filter')}
        options={FILTERS.map((f) => ({ value: f, label: t(`comments.filters.${f}`) }))}
        onChange={(f) => commentsStore(c).setState({ filter: f })}
      />
      {rows.length === 0 && <p className="k-muted">{t(`comments.empty.${filter}`)}</p>}
      <ul className="k-warning-list k-comments-list">
        {rows.map(({ x, n }) => {
          const name = objectName(design, x.object, t);
          return (
            <li key={x.id}>
              <button
                type="button"
                className={`k-warning-item${x.resolved ? ' resolved' : ''}`}
                onClick={() => {
                  onJump();
                  focusComment(c, x.id);
                }}
              >
                <span className={`k-comment-num${x.author === 'assistant' ? ' assistant' : ''}`} aria-label={t('comments.pin', { n })}>
                  {n}
                </span>
                <span className="k-issue-text">
                  <span className="k-comment-text">{x.text}</span>
                  {(name || x.author === 'assistant') && (
                    <span className="k-muted">{[x.author === 'assistant' && t('comments.assistant'), name && t('comments.attachedTo', { name })].filter(Boolean).join(' · ')}</span>
                  )}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </>
  );
}
