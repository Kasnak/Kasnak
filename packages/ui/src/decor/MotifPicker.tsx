// ui-decor (K5): the visual motif / fill-pattern picker (OS-09, FS-10, FS-11, FS-07). A button shows
// the current choice; it opens a grid of drawn previews — this design's motifs, My motifs, the
// built-in library. Pointing at a tile (or moving to it with the arrow keys) previews it live on
// the canvas; a click / Enter applies it (one undo step); Esc goes back to the previous look.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { ChevronDown, Trash2 } from 'lucide-react';
import type { MotifInfo } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { loadBuiltinMotifs, motifLabel, motifName, pickerEntries, previewPathData, previewViewBox, removeMyMotif, type MotifEntry, type MotifKindName } from './motifs';
import { useDecor } from './state';

/** The engine's built-in motifs (null while loading or when the engine has none). */
export function useBuiltinMotifs(): MotifInfo[] | null {
  const c = useController();
  const [list, setList] = useState<MotifInfo[] | null>(null);
  useEffect(() => {
    let live = true;
    void loadBuiltinMotifs(c.engine).then((l) => live && setList(l));
    return () => {
      live = false;
    };
  }, [c.engine]);
  return list;
}

/** A motif / pattern drawing (or its name when there is none). */
export function MotifPreview({ entry, size = 44, repeats }: { entry: Pick<MotifEntry, 'kind' | 'path'> & { label: string }; size?: number; repeats?: number }) {
  const r = repeats ?? (entry.kind === 'motif' ? 2 : 2);
  const d = useMemo(() => (entry.path ? previewPathData(entry.path, entry.kind, r) : ''), [entry.path, entry.kind, r]);
  if (!d) return <span className="k-decor-motif-text">{entry.label}</span>;
  const w = entry.kind === 'motif' ? size * 1.6 : size;
  return (
    <svg className="k-decor-motif-svg" width={w} height={size} viewBox={previewViewBox(entry.kind, r)} preserveAspectRatio="xMidYMid meet" aria-hidden focusable="false">
      <path d={d} fill="none" stroke="currentColor" strokeWidth={entry.kind === 'motif' ? 0.06 : 0.05} strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

export function MotifPicker({
  kind,
  value,
  onPick,
  onPreview,
  label,
  allowNone = false,
  disabled = false,
}: {
  kind: MotifKindName;
  /** Current id; '' = none (texture off) or mixed. */
  value: string;
  onPick: (id: string | null) => void;
  /** Live preview of a pointed tile (null = back to the current look). */
  onPreview?: (id: string | null) => void;
  label: string;
  allowNone?: boolean;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const mine = useDecor((s) => s.prefs.myMotifs);
  const builtin = useBuiltinMotifs();
  const [open, setOpen] = useState(false);
  const entries = useMemo(() => pickerEntries(design, mine, builtin, kind), [design, mine, builtin, kind]);
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const previewing = useRef(false);
  const current = entries.find((e) => e.id === value);
  const name = value ? motifLabel(t, value, kind, design, mine) : t(allowNone ? 'decor.motif.none' : 'props.mixed');

  const preview = (id: string | null) => {
    if (!onPreview) return;
    if (id === null && !previewing.current) return;
    previewing.current = id !== null;
    onPreview(id);
  };
  const close = (cancel: boolean) => {
    if (cancel) preview(null);
    setOpen(false);
  };
  const pick = (id: string | null) => {
    previewing.current = false;
    setOpen(false);
    onPick(id);
  };
  const groups: { key: MotifEntry['source']; items: { e: MotifEntry; i: number }[] }[] = (['design', 'mine', 'builtin'] as const).map((key) => ({ key, items: [] }));
  entries.forEach((e, i) => groups.find((g) => g.key === e.source)!.items.push({ e, i }));
  const focusAt = (i: number) => {
    const n = entries.length;
    if (!n) return;
    const k = ((i % n) + n) % n;
    refs.current[k]?.focus();
    preview(entries[k].id);
  };

  return (
    <Popover.Root
      open={open}
      onOpenChange={(o) => {
        if (!o) close(true);
        else setOpen(true);
      }}
    >
      <Popover.Trigger asChild>
        <button type="button" className="k-decor-motif-btn" aria-label={`${label}: ${name}`} disabled={disabled} title={label}>
          <span className="k-decor-motif-thumb">{current ? <MotifPreview entry={{ ...current, label: name }} size={26} /> : <span className="k-muted">—</span>}</span>
          <span className="k-decor-motif-name">{name}</span>
          <ChevronDown size={14} aria-hidden />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-decor-motif-pop" side="left" align="start" sideOffset={6} collisionPadding={8} onEscapeKeyDown={() => close(true)}>
          <div role="radiogroup" aria-label={label} className="k-decor-motif-groups" onMouseLeave={() => preview(null)}>
            {allowNone && (
              <button type="button" role="radio" aria-checked={!value} className={`k-decor-motif-none${!value ? ' on' : ''}`} onClick={() => pick(null)} onPointerEnter={(ev) => ev.pointerType !== 'touch' && preview(null)}>
                {t('decor.motif.none')}
              </button>
            )}
            {groups.map((g) =>
              g.items.length ? (
                <div key={g.key} className="k-decor-motif-group">
                  <div className="k-decor-motif-head">{t(`decor.motif.source.${g.key}`)}</div>
                  <div className="k-decor-motif-grid">
                    {g.items.map(({ e, i }) => {
                      const n = motifName(t, e);
                      return (
                        <span key={`${e.source}-${e.id}`} className="k-decor-motif-cell">
                          <button
                            ref={(el) => {
                              refs.current[i] = el;
                            }}
                            type="button"
                            role="radio"
                            aria-checked={e.id === value}
                            aria-label={n}
                            title={n}
                            className={`k-decor-motif-tile${e.id === value ? ' on' : ''}`}
                            onPointerEnter={(ev) => ev.pointerType !== 'touch' && preview(e.id)} // on touch the change would swallow the tap (iOS)
                            onFocus={() => preview(e.id)}
                            onClick={() => pick(e.id)}
                            onKeyDown={(ev) => {
                              const cols = 4;
                              const step = ev.key === 'ArrowRight' ? 1 : ev.key === 'ArrowLeft' ? -1 : ev.key === 'ArrowDown' ? cols : ev.key === 'ArrowUp' ? -cols : 0;
                              if (step) {
                                ev.preventDefault();
                                focusAt(i + step);
                              }
                            }}
                          >
                            <MotifPreview entry={{ ...e, label: n }} />
                            <span className="k-decor-motif-label">{n}</span>
                          </button>
                          {e.source === 'mine' && (
                            <button type="button" className="k-mini-btn k-decor-motif-del" aria-label={t('decor.motif.forget', { name: n })} title={t('decor.motif.forget', { name: n })} onClick={() => removeMyMotif(c, e.id)}>
                              <Trash2 size={11} />
                            </button>
                          )}
                        </span>
                      );
                    })}
                  </div>
                </div>
              ) : null,
            )}
            {!builtin && <p className="k-field-hint">{t('decor.motif.noDrawings')}</p>}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
