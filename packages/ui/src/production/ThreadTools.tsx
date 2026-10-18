// Palette helpers next to each thread (PaletteEditor): colour harmonies limited to the chosen chart
// (CO-12), split a slot so some objects get their own thread (CO-10), add to "My stash" (CO-05),
// back to the main thread in a colourway (CO-08); and the palette tool row: shuffle colours,
// suggest a palette with the assistant (CO-11), my charts and the conversion table (CO-05 / 06).

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { ArrowLeftRight, BookMarked, Check, MoreHorizontal, Plus, Shuffle, Sparkles, SplitSquareHorizontal, Undo2 } from 'lucide-react';
import type { Thread, ThreadChart } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { addToStash, STASH_ID } from './charts';
import { harmonySuggestions, type HarmonyKind } from './harmony';
import { defaultSplitIds, objectsOfSlot, shuffleColours, splitSlot, usedSlots } from './palette';
import { suggestPalette } from './actions';

/** The chart harmonies and suggestions use: the design's chart, else "My stash". */
export function useSuggestionChart(): ThreadChart | null {
  const charts = useApp((s) => s.charts);
  const chartId = useApp((s) => s.design?.settings.thread_chart ?? null);
  return charts.find((ch) => ch.id === chartId) ?? charts.find((ch) => ch.id === STASH_ID) ?? null;
}

export function ThreadMenu({
  index,
  thread,
  overridden,
  onReset,
}: {
  index: number;
  thread: Thread;
  /** The viewed colourway changes this slot. */
  overridden: boolean;
  onReset: () => void;
}) {
  const { t } = useTranslation();
  const c = useController();
  const [view, setView] = useState<'menu' | 'harmony' | 'split'>('menu');
  const used = useApp((s) => (s.design ? objectsOfSlot(s.design, index).length : 0));
  return (
    <Popover.Root onOpenChange={(o) => o && setView('menu')}>
      <Popover.Trigger className="k-icon-btn small" aria-label={t('prod.thread.menuOf', { name: thread.name })} title={t('prod.thread.menu')}>
        <MoreHorizontal size={14} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-prod-thread-pop" side="left" sideOffset={6} collisionPadding={8}>
          {view === 'menu' && (
            <div className="k-prod-menu">
              <button type="button" className="k-prod-menu-item" onClick={() => setView('harmony')}>
                <Sparkles size={14} aria-hidden />
                <span>{t('prod.harmony.open')}</span>
              </button>
              <button type="button" className="k-prod-menu-item" disabled={used < 2} title={used < 2 ? t('prod.split.needTwo') : undefined} onClick={() => setView('split')}>
                <SplitSquareHorizontal size={14} aria-hidden />
                <span>{t('prod.split.open')}</span>
              </button>
              <Popover.Close asChild>
                <button
                  type="button"
                  className="k-prod-menu-item"
                  onClick={() => {
                    const n = addToStash(c, [thread]);
                    c.toast('success', n ? t('prod.charts.addedToStash', { count: n }) : t('prod.charts.alreadyInStash'));
                  }}
                >
                  <BookMarked size={14} aria-hidden />
                  <span>{t('prod.thread.addToStash')}</span>
                </button>
              </Popover.Close>
              {overridden && (
                <Popover.Close asChild>
                  <button type="button" className="k-prod-menu-item" onClick={onReset}>
                    <Undo2 size={14} aria-hidden />
                    <span>{t('prod.thread.resetToMain')}</span>
                  </button>
                </Popover.Close>
              )}
            </div>
          )}
          {view === 'harmony' && <HarmonyPanel thread={thread} />}
          {view === 'split' && <SplitPanel slot={index} />}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function HarmonyPanel({ thread }: { thread: Thread }) {
  const { t } = useTranslation();
  const c = useController();
  const chart = useSuggestionChart();
  const groups = useMemo(() => (chart ? harmonySuggestions(thread.color, chart.threads) : []), [chart, thread.color]);
  const palette = useApp((s) => s.design?.palette);
  const add = (th: Thread) => {
    if (!palette) return;
    void c.setPalette([...palette, { ...th }], cmdLabel('cmd.addThread')).then((ok) => ok && c.store.setState({ activeThread: palette.length }));
  };
  if (!chart) return <p className="k-field-hint k-prod-pop-text">{t('prod.harmony.noChart')}</p>;
  return (
    <div className="k-prod-harmony">
      <h4 className="k-popover-title">{t('prod.harmony.title', { chart: chart.name })}</h4>
      {!groups.length && <p className="k-muted">{t('prod.harmony.none')}</p>}
      {groups.map((g) => (
        <div key={g.kind} className="k-prod-harmony-row">
          <span className="k-prod-harmony-kind" title={t(`prod.harmony.hint.${g.kind as HarmonyKind}`)}>
            {t(`prod.harmony.kind.${g.kind as HarmonyKind}`)}
          </span>
          <span className="k-prod-harmony-swatches">
            {g.threads.map((m, i) => (
              <button
                key={i}
                type="button"
                className="k-prod-harmony-swatch"
                style={{ background: m.thread.color }}
                title={t('prod.harmony.addThread', { name: `${m.thread.name}${m.thread.code ? ` ${m.thread.code}` : ''}` })}
                aria-label={t('prod.harmony.addThread', { name: `${m.thread.name}${m.thread.code ? ` ${m.thread.code}` : ''}` })}
                onClick={() => add(m.thread)}
              >
                <Plus size={11} aria-hidden />
              </button>
            ))}
          </span>
        </div>
      ))}
      <p className="k-field-hint">{t('prod.harmony.footer')}</p>
    </div>
  );
}

function SplitPanel({ slot }: { slot: number }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const selection = useApp((s) => s.selection);
  const objs = useMemo(() => (design ? objectsOfSlot(design, slot) : []), [design, slot]);
  const [pick, setPick] = useState<string[]>(() => (design ? defaultSplitIds(design, slot, selection) : []));
  if (!design) return null;
  const toggle = (id: string) => setPick((p) => (p.includes(id) ? p.filter((x) => x !== id) : [...p, id]));
  const valid = pick.length > 0 && pick.length < objs.length;
  return (
    <div className="k-prod-split">
      <h4 className="k-popover-title">{t('prod.split.title')}</h4>
      <p className="k-field-hint">{t('prod.split.hint')}</p>
      <ul className="k-prod-split-list">
        {objs.map((o) => (
          <li key={o.id}>
            <label className="k-check-row">
              <input type="checkbox" checked={pick.includes(o.id)} onChange={() => toggle(o.id)} />
              <span>{o.name || t(`stitch.${o.stitch.type}`, { defaultValue: o.stitch.type })}</span>
            </label>
          </li>
        ))}
      </ul>
      <Popover.Close asChild>
        <button type="button" className="k-btn primary small" disabled={!valid} onClick={() => void splitSlot(c, slot, pick)}>
          <Check size={14} aria-hidden /> {t('prod.split.apply', { count: pick.length })}
        </button>
      </Popover.Close>
    </div>
  );
}

/** Tool row under the chart picker: shuffle, suggest (assistant), my charts, conversion table. */
export function PaletteTools() {
  const { t } = useTranslation();
  const c = useController();
  const canShuffle = useApp((s) => !!s.design && usedSlots(s.design).length > 1);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  const ai = !!c.engine.ai;
  return (
    <div className="k-inline-actions k-prod-palette-tools">
      <button type="button" className="k-btn ghost small" disabled={!canShuffle} onClick={() => void shuffleColours(c)} title={t('prod.shuffle.hint')}>
        <Shuffle size={14} aria-hidden /> {t('prod.shuffle.button')}
      </button>
      {ai && (
        <button type="button" className="k-btn ghost small" disabled={!hasObjects} onClick={() => suggestPalette(c)} title={t('prod.shuffle.aiHint')}>
          <Sparkles size={14} aria-hidden /> {t('prod.shuffle.ai')}
        </button>
      )}
      <button type="button" className="k-btn ghost small" onClick={() => c.openDialog({ kind: 'production', view: { id: 'charts', tab: 'mine' } })}>
        <BookMarked size={14} aria-hidden /> {t('prod.charts.mine')}
      </button>
      <button type="button" className="k-btn ghost small" onClick={() => c.openDialog({ kind: 'production', view: { id: 'charts', tab: 'convert' } })}>
        <ArrowLeftRight size={14} aria-hidden /> {t('prod.convert.button')}
      </button>
    </div>
  );
}
