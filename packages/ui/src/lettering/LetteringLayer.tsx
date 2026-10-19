// Canvas layer of the lettering features (mounted by CanvasOverlay): guide objects as thin dashed
// outlines (OS-13; they have no stitches to show), a warning on text outside its font's
// recommended size (LT-15), and the name-list row being previewed (LT-22).

import { memo, useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { FontInfo, KObject, Point, Polyline } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { formatNum } from '../lib/format';
import { fontKey, loadFontInfo, sizeStatus } from './fonts';
import { normalizedRoster, rowLabel } from './roster';

type ToScreen = (p: Point) => Point;

/** Outlines of guide objects, fetched from the engine when they change (by object content). */
function useGuideOutlines(): { id: string; lines: Polyline[] }[] {
  const c = useController();
  const design = useApp((s) => s.design);
  const guides = useMemo(() => (design?.objects ?? []).filter((o) => o.guide && o.visible), [design]);
  const [cache, setCache] = useState<Map<string, { json: string; lines: Polyline[] }>>(new Map());
  useEffect(() => {
    let live = true;
    const engine = c.engine;
    const want = guides.map((o) => ({ o, json: JSON.stringify([o.shape, o.transform, o.envelope]) }));
    const stale = want.filter(({ o, json }) => cache.get(o.id)?.json !== json);
    if (!stale.length && cache.size === want.length) return;
    void Promise.all(stale.map(({ o, json }) => engine.objectOutlines(o.id).then((lines) => ({ id: o.id, json, lines }), () => ({ id: o.id, json, lines: [] as Polyline[] })))).then((res) => {
      if (!live) return;
      const next = new Map<string, { json: string; lines: Polyline[] }>();
      for (const { o } of want) {
        const r = res.find((x) => x.id === o.id) ?? cache.get(o.id);
        if (r) next.set(o.id, { json: r.json, lines: r.lines });
      }
      setCache(next);
    });
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [guides, c]);
  return guides.flatMap((o) => {
    const e = cache.get(o.id);
    return e ? [{ id: o.id, lines: e.lines }] : [];
  });
}

/** Font facts of every font used by visible text objects. */
function useTextFontInfos(texts: KObject[]): Map<string, FontInfo | null> {
  const c = useController();
  const [infos, setInfos] = useState<Map<string, FontInfo | null>>(new Map());
  const keys = [...new Set(texts.map((o) => (o.shape.type === 'text' ? fontKey(o.shape.font) : '')))].filter(Boolean).sort().join('|');
  useEffect(() => {
    if (!keys || !c.engine.fontInfo) return;
    let live = true;
    const fonts = texts.flatMap((o) => (o.shape.type === 'text' ? [o.shape.font] : []));
    void Promise.all(fonts.map((f) => loadFontInfo(c.engine, f).then((i) => [fontKey(f), i] as const))).then((res) => live && setInfos(new Map(res)));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [keys, c]);
  return infos;
}

export const LetteringLayer = memo(function LetteringLayer({ toScreen, viewport }: { toScreen: ToScreen; viewport: { width: number; height: number } }) {
  const { t, i18n } = useTranslation();
  const design = useApp((s) => s.design);
  const bounds = useApp((s) => s.bounds);
  const selection = useApp((s) => s.selection);
  const sim = useApp((s) => s.simulator.open);
  const rosterRow = useApp((s) => s.lettering.rosterRow);
  useApp((s) => s.view);
  const guides = useGuideOutlines();
  const texts = useMemo(() => (design?.objects ?? []).filter((o) => o.shape.type === 'text' && o.visible && !o.guide), [design]);
  const infos = useTextFontInfos(texts);
  if (sim) return null;
  const roster = rosterRow !== null ? normalizedRoster(design) : null;
  return (
    <g className="k-lt-layer">
      {guides.map((g) =>
        g.lines.map((l, i) => {
          const pts = l.points.map(toScreen);
          const d = pts.map((p, j) => `${j ? 'L' : 'M'}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join('') + (l.closed ? 'Z' : '');
          return <path key={`${g.id}-${i}`} className={`k-guide-object${selection.includes(g.id) ? ' selected' : ''}`} d={d} />;
        }),
      )}
      {texts.map((o) => {
        if (o.shape.type !== 'text') return null;
        const info = infos.get(fontKey(o.shape.font));
        const st = sizeStatus(o.shape.height_mm, info);
        const b = bounds[o.id];
        if (!st || st === 'ok' || !b || !info) return null;
        const p = toScreen({ x: b.max.x, y: b.min.y });
        const label = t(st === 'small' ? 'lettering.size.canvasSmall' : 'lettering.size.canvasLarge', { min: formatNum(info.min_height_mm, i18n.language), max: formatNum(info.max_height_mm, i18n.language) });
        const selected = selection.includes(o.id);
        return (
          <g key={o.id} className="k-lt-size-warning" transform={`translate(${p.x + 6} ${p.y - 6})`}>
            <title>{label}</title>
            <path d="M0 -9 L8 5 L-8 5 Z" />
            <text y={3.5} textAnchor="middle">
              !
            </text>
            {selected && (
              <g className="k-lt-size-label">
                <rect x={12} y={-11} width={label.length * 6.4 + 14} height={20} rx={5} />
                <text x={19} y={3}>
                  {label}
                </text>
              </g>
            )}
          </g>
        );
      })}
      {roster && rosterRow !== null && (
        <g className="k-lt-roster-badge" transform={`translate(${viewport.width / 2} 30)`}>
          {(() => {
            const text = t('lettering.roster.canvasBadge', { n: rosterRow + 1, total: roster.rows.length, row: rowLabel(roster, rosterRow) || '—' });
            const w = text.length * 6.6 + 24;
            return (
              <>
                <rect x={-w / 2} y={-13} width={w} height={26} rx={13} />
                <text y={4} textAnchor="middle">
                  {text}
                </text>
              </>
            );
          })()}
        </g>
      )}
    </g>
  );
});
