// ui-fixes (owner report 2026-10-26): a named fold-away group of the properties panel. The header
// is one button (chevron + name, `aria-expanded`); the open state is remembered per group id
// (panelGroups.ts, host setting `ui.panelGroups`). A folded group does not render its body.
// Sections inside render without their own header (SectionGroupContext).

import { useId, useMemo, type ReactNode } from 'react';
import { ChevronRight } from 'lucide-react';
import { useController } from '../../app/context';
import { SectionGroupContext } from '../common/controls';
import { setGroupOpen, useGroupOpen } from './panelGroups';

export function PanelGroup({
  id,
  title,
  children,
  summary,
  flat,
}: {
  id: string;
  title: string;
  children: ReactNode;
  /** Short text after the name while folded (e.g. "Auto"). */
  summary?: string;
  /** Titles of sections inside that show without a header (default: the group title). */
  flat?: string[];
}) {
  const c = useController();
  const open = useGroupOpen(id);
  const bodyId = useId();
  const flatKey = (flat ?? [title]).join('\n');
  const ctx = useMemo(() => ({ title, flat: flatKey.split('\n') }), [title, flatKey]);
  return (
    <section className={`k-group${open ? ' open' : ''}`} data-group={id}>
      <h3 className="k-group-head">
        <button type="button" className="k-group-toggle" aria-expanded={open} aria-controls={open ? bodyId : undefined} onClick={() => setGroupOpen(c, id, !open)}>
          <ChevronRight size={14} className="k-group-chevron" aria-hidden />
          <span className="k-group-title">{title}</span>
          {!open && summary && (
            <span className="k-group-summary" aria-hidden>
              {summary}
            </span>
          )}
        </button>
      </h3>
      {open && (
        <div id={bodyId} className="k-group-body">
          <SectionGroupContext.Provider value={ctx}>{children}</SectionGroupContext.Provider>
        </div>
      )}
    </section>
  );
}
