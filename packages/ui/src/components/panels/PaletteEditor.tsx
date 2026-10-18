// Palette management: add / edit / delete threads, match to a thread chart (CIEDE2000).
// ui-production (K3): colourways (CO-08) — while a colourway is viewed the list shows and edits its
// threads (main palette untouched), with a "changed here" mark and "back to the main thread";
// thread menu with colour harmonies (CO-12), split (CO-10) and "add to my stash" (CO-05); palette
// tools (shuffle, assistant palette, my charts, conversion table — CO-11 / 05 / 06); the colourway
// strip under the list.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Eye, EyeOff, Plus, Trash2, Wand2 } from 'lucide-react';
import { removeUnusedThreads, toggleHideUnused } from '../../arrange/threads';
import type { Thread } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { hexDistance, nearestThreads, normalizeHex } from '../../lib/color';
import { EMPTY_THREADS } from '../../store/store';
import { FieldRow, Section, Select } from '../common/controls';
import { cmdLabel } from '../../app/labels';
import { activeColorway, previewColorwayThread, setColorwayThread, setColorwayThreads, viewPalette } from '../../production/colorways';
import { ColorwayStrip } from '../../production/ColorwayStrip';
import { PaletteTools, ThreadMenu } from '../../production/ThreadTools';

export function PaletteEditor() {
  const { t } = useTranslation();
  const c = useController();
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  // CO-08: the threads being viewed (the active colourway's, else the palette)
  const shown = useApp(viewPalette);
  const cwIndex = useApp((s) => activeColorway(s)?.index ?? null);
  const overrides = useApp((s) => (cwIndex === null ? null : (s.design?.colorways?.[cwIndex]?.threads ?? null)));
  const charts = useApp((s) => s.charts);
  const chartId = useApp((s) => s.design?.settings.thread_chart ?? null);
  const objects = useApp((s) => s.design?.objects);
  const focus = useApp((s) => s.focusField);
  const listRef = useRef<HTMLDivElement>(null);
  const chart = charts.find((ch) => ch.id === chartId) ?? null;
  const usage = useMemo(() => {
    const u = new Map<number, number>();
    objects?.forEach((o) => u.set(o.thread, (u.get(o.thread) ?? 0) + 1));
    return u;
  }, [objects]);
  // ui-arrange CO-09: hide / remove the threads no object uses
  const hideUnused = useApp((s) => s.arrangeUi.hideUnusedThreads);
  const unusedCount = palette.filter((_, i) => !usage.get(i)).length;

  useEffect(() => {
    if (focus === 'palette') {
      listRef.current?.scrollIntoView({ block: 'nearest' });
      c.store.setState({ focusField: null });
    }
  }, [focus, c]);

  const updateThread = (i: number, th: Thread, label?: string) => {
    if (cwIndex !== null) {
      void setColorwayThread(c, cwIndex, i, th, label);
      return;
    }
    const next = palette.map((p, j) => (j === i ? th : p));
    void c.setPalette(next, label ?? cmdLabel('cmd.editThread'));
  };

  const previewThread = (i: number, th: Thread) => {
    if (cwIndex !== null) previewColorwayThread(c, cwIndex, i, th);
    else c.preview({ type: 'set_palette', palette: palette.map((p, j) => (j === i ? th : p)) });
  };

  const addThread = () => {
    const color = '#3b82f6';
    const th: Thread = { color, name: t('palette.newThread', { n: palette.length + 1 }) };
    void c.setPalette([...palette, th], cmdLabel('cmd.addThread')).then(() => c.store.setState({ activeThread: palette.length }));
  };

  const matchAll = () => {
    if (!chart) return;
    const next = shown.map((p) => {
      const m = nearestThreads(p.color, chart.threads, 1)[0];
      return m ? { ...m.thread } : p;
    });
    if (cwIndex !== null) void setColorwayThreads(c, cwIndex, next, cmdLabel('cmd.matchChart'));
    else void c.setPalette(next, cmdLabel('cmd.matchChart'));
  };

  const removeThread = (i: number) => {
    // Objects using this thread move to the most similar remaining thread.
    let best = i === 0 ? 1 : 0;
    let bestD = Infinity;
    palette.forEach((p, j) => {
      if (j === i) return;
      const d = hexDistance(p.color, palette[i].color);
      if (d < bestD) {
        bestD = d;
        best = j;
      }
    });
    void c.removeThread(i, best);
  };

  return (
    <Section
      title={t('palette.title')}
      actions={
        <button type="button" className="k-btn ghost small" onClick={addThread}>
          <Plus size={14} aria-hidden /> {t('palette.add')}
        </button>
      }
    >
      <FieldRow label={t('palette.chart')} htmlFor="k-chart">
        <Select
          id="k-chart"
          ariaLabel={t('palette.chart')}
          value={chartId ?? ''}
          options={[{ value: '', label: t('palette.noChart') }, ...charts.map((ch) => ({ value: ch.id, label: ch.name }))]}
          onChange={(v) => void c.setSettings({ thread_chart: v || null }, cmdLabel('cmd.chart'))}
        />
      </FieldRow>
      {chart && (
        <button type="button" className="k-btn small block" onClick={matchAll}>
          <Wand2 size={14} aria-hidden /> {t('palette.matchAll', { chart: chart.name })}
        </button>
      )}
      <PaletteTools />
      {unusedCount > 0 && (objects?.length ?? 0) > 0 && (
        <div className="k-inline-actions">
          <button type="button" className="k-btn ghost small" onClick={() => toggleHideUnused(c)}>
            {hideUnused ? <Eye size={14} aria-hidden /> : <EyeOff size={14} aria-hidden />}{' '}
            {t(hideUnused ? 'arr.actions.showUnusedThreads' : 'arr.actions.hideUnusedThreads')} ({unusedCount})
          </button>
          <button type="button" className="k-btn ghost small" onClick={() => void removeUnusedThreads(c)}>
            <Trash2 size={14} aria-hidden /> {t('arr.actions.removeUnusedThreads')}
          </button>
        </div>
      )}
      <div className={`k-palette-list${cwIndex !== null ? ' k-prod-cw-list' : ''}`} ref={listRef}>
        {shown.map((th, i) =>
          hideUnused && !usage.get(i) ? null : (
            <ThreadRow
              key={`${cwIndex ?? 'm'}-${i}-${th.color}-${th.name}`}
              index={i}
              thread={th}
              used={usage.get(i) ?? 0}
              canDelete={palette.length > 1}
              chartThreads={chart?.threads ?? null}
              overridden={!!overrides?.[i]}
              onChange={(n, label) => updateThread(i, n, label)}
              onPreview={(n) => previewThread(i, n)}
              onDelete={() => removeThread(i)}
              onReset={() => cwIndex !== null && void setColorwayThread(c, cwIndex, i, null)}
            />
          ),
        )}
      </div>
      <ColorwayStrip />
    </Section>
  );
}

function ThreadRow({
  index,
  thread,
  used,
  canDelete,
  chartThreads,
  overridden,
  onChange,
  onPreview,
  onDelete,
  onReset,
}: {
  index: number;
  thread: Thread;
  used: number;
  canDelete: boolean;
  chartThreads: Thread[] | null;
  overridden: boolean;
  onChange: (t: Thread, label?: string) => void;
  onPreview: (t: Thread) => void;
  onDelete: () => void;
  onReset: () => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState(thread.name);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const colorRef = useRef(thread.color);
  const matches = useMemo(() => (chartThreads ? nearestThreads(thread.color, chartThreads, 6) : []), [chartThreads, thread.color]);

  useEffect(() => () => {
    if (timer.current) clearTimeout(timer.current);
  }, []);

  const commitColor = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    if (colorRef.current !== thread.color) onChange({ ...thread, color: colorRef.current, brand: undefined, code: undefined });
  };

  return (
    <div className={`k-thread-row${overridden ? ' k-prod-overridden' : ''}`}>
      <span className="k-thread-index">{index + 1}</span>
      <label className="k-color-input" style={{ background: thread.color }} title={t('palette.pickColor')}>
        <input
          type="color"
          aria-label={t('palette.pickColorFor', { name: thread.name })}
          defaultValue={thread.color}
          onChange={(e) => {
            const v = normalizeHex(e.target.value);
            colorRef.current = v;
            onPreview({ ...thread, color: v });
            if (timer.current) clearTimeout(timer.current);
            timer.current = setTimeout(commitColor, 600);
          }}
          onBlur={commitColor}
        />
      </label>
      <div className="k-thread-meta">
        <input
          className="k-input slim"
          aria-label={t('palette.threadNameOf', { name: thread.name })}
          value={name}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => name.trim() && name !== thread.name && onChange({ ...thread, name: name.trim() })}
          onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
        />
        <span className="k-thread-sub">
          {overridden && <span className="k-prod-changed">{t('prod.cw.changedHere')} · </span>}
          {thread.brand || thread.code ? `${thread.brand ?? ''} ${thread.code ?? ''}`.trim() : thread.color.toUpperCase()}
          {used > 0 && <> · {t('palette.used', { count: used })}</>}
        </span>
      </div>
      {chartThreads && (
        <Popover.Root>
          <Popover.Trigger className="k-icon-btn small" aria-label={t('palette.matchOf', { name: thread.name })} title={t('palette.match')}>
            <Wand2 size={14} />
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Content className="k-popover k-match-popover" side="left" sideOffset={6} collisionPadding={8}>
              <h4 className="k-popover-title">{t('palette.nearest')}</h4>
              {matches.map((m) => (
                <Popover.Close asChild key={m.index}>
                  <button type="button" className="k-match-row" onClick={() => onChange({ ...m.thread }, cmdLabel('cmd.matchChart'))}>
                    <span className="k-swatch small" style={{ background: m.thread.color }} />
                    <span className="k-match-name">
                      {m.thread.name}
                      <span className="k-muted"> {m.thread.code}</span>
                    </span>
                    <span className="k-match-de" title={t('palette.deltaE')}>
                      ΔE {m.distance.toFixed(1)}
                    </span>
                  </button>
                </Popover.Close>
              ))}
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
      )}
      <ThreadMenu index={index} thread={thread} overridden={overridden} onReset={onReset} />
      <button
        type="button"
        className="k-icon-btn small"
        disabled={!canDelete}
        aria-label={t('palette.deleteOf', { name: thread.name })}
        title={used ? t('palette.deleteUsed', { count: used }) : t('palette.delete')}
        onClick={onDelete}
      >
        <Trash2 size={14} />
      </button>
    </div>
  );
}
