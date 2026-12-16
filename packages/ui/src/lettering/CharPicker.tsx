// Character / symbol picker (LT-16): the characters the current font has (engine.fontInfo), in
// groups, inserted at the text cursor. Arrow keys move in the grid, Enter / Space insert.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Omega } from 'lucide-react';
import type { FontRef } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { charGroup, FALLBACK_CHARS, useFontInfo } from './fonts';

type Group = 'all' | ReturnType<typeof charGroup>;
const GROUPS: Group[] = ['all', 'letters', 'accented', 'digits', 'punctuation', 'symbols', 'cjk'];
const COLS = 8;
/** Characters shown at once: Chinese fonts have thousands, which are typed rather than picked. */
const MAX_SHOWN = 600;

export function CharPicker({ font, onInsert }: { font: FontRef; onInsert: (ch: string) => void }) {
  const { t } = useTranslation();
  const c = useController();
  const focusField = useApp((s) => s.focusField);
  const info = useFontInfo(c, font);
  const [open, setOpen] = useState(false);
  const [group, setGroup] = useState<Group>('all');
  const [focus, setFocus] = useState(0);
  const gridRef = useRef<HTMLDivElement>(null);

  // "Insert symbol…" (palette) opens it.
  useEffect(() => {
    if (focusField === 'lettering:symbols') {
      setOpen(true);
      c.store.setState({ focusField: null });
    }
  }, [focusField, c]);

  const known = !!info?.chars?.length;
  const [chars, total, groups] = useMemo(() => {
    const src = [...new Set(known ? info!.chars : FALLBACK_CHARS)].filter((ch) => ch.trim());
    const all = src.filter((ch) => group === 'all' || charGroup(ch) === group);
    return [all.slice(0, MAX_SHOWN), all.length, GROUPS.filter((g) => g !== 'cjk' || src.some((ch) => charGroup(ch) === 'cjk'))];
  }, [info, known, group]);

  useEffect(() => setFocus(0), [group]);
  useEffect(() => {
    if (open) (gridRef.current?.querySelector(`[data-i="${focus}"]`) as HTMLElement | null)?.focus();
  }, [focus, open]);

  const onKey = (e: React.KeyboardEvent) => {
    const step: Record<string, number> = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: COLS, ArrowUp: -COLS, Home: -1e9, End: 1e9 };
    if (e.key in step) {
      e.preventDefault();
      setFocus((f) => Math.max(0, Math.min(chars.length - 1, f + step[e.key])));
    }
  };

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button type="button" className="k-icon-btn small" aria-label={t('lettering.chars.open')} title={t('lettering.chars.open')}>
          <Omega size={15} aria-hidden />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-lt-chars" side="left" align="start" sideOffset={8} collisionPadding={8} onOpenAutoFocus={(e) => e.preventDefault()}>
          <div className="k-lt-chips" role="radiogroup" aria-label={t('lettering.chars.groups')}>
            {groups.map((g) => (
              <button key={g} type="button" role="radio" aria-checked={group === g} className={`k-chip${group === g ? ' on' : ''}`} onClick={() => setGroup(g)}>
                {t(`lettering.chars.group.${g}`)}
              </button>
            ))}
          </div>
          {!known && <p className="k-field-hint">{info === undefined ? t('lettering.chars.loading') : t('lettering.chars.unknownFont')}</p>}
          <div ref={gridRef} className="k-lt-char-grid" role="grid" aria-label={t('lettering.chars.title')} onKeyDown={onKey} style={{ gridTemplateColumns: `repeat(${COLS}, 1fr)` }}>
            {chars.map((ch, i) => (
              <button
                key={ch}
                type="button"
                data-i={i}
                role="gridcell"
                tabIndex={i === focus ? 0 : -1}
                className="k-lt-char"
                title={`${ch}  U+${ch.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}`}
                aria-label={t('lettering.chars.insert', { char: ch })}
                onClick={() => {
                  setFocus(i);
                  onInsert(ch);
                }}
              >
                {ch}
              </button>
            ))}
          </div>
          <p className="k-field-hint">{total > chars.length ? t('lettering.chars.more', { count: total }) : t('lettering.chars.hint')}</p>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
