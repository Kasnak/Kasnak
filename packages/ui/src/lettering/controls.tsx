// Small shared controls of the lettering UI.

import { memo, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Polyline } from '@kasnak/engine-api';
import { useApp } from '../app/context';
import { viewPalette } from '../production/colorways';
import { boundsOfPoints } from '../lib/geometry';

/** Palette swatches with an optional "same as the letters" choice (null). */
export function ThreadSwatches({ value, onChange, label, noneLabel }: { value: number | null; onChange: (v: number | null) => void; label: string; noneLabel?: string }) {
  const palette = useApp(viewPalette);
  return (
    <div className="k-swatch-row k-lt-swatches" role="radiogroup" aria-label={label}>
      {noneLabel && (
        <button type="button" role="radio" aria-checked={value === null} className={`k-lt-same${value === null ? ' selected' : ''}`} title={noneLabel} aria-label={noneLabel} onClick={() => value !== null && onChange(null)}>
          =
        </button>
      )}
      {palette.map((th, i) => (
        <button
          key={i}
          type="button"
          role="radio"
          aria-checked={value === i}
          aria-label={`${i + 1}. ${th.name}`}
          title={`${i + 1}. ${th.name}`}
          className={`k-swatch small-ish${value === i ? ' selected' : ''}`}
          style={{ background: th.color }}
          onClick={() => value !== i && onChange(i)}
        />
      ))}
    </div>
  );
}

/** Outlines (any mm) drawn to fit a small box: font previews, glyph grids. */
export const OutlinePreview = memo(function OutlinePreview({ lines, height = 28, className, title }: { lines: Polyline[] | null | undefined; height?: number; className?: string; title?: string }) {
  const { t } = useTranslation();
  const data = useMemo(() => {
    if (!lines?.length) return null;
    const b = boundsOfPoints(lines.flatMap((l) => l.points));
    if (!b) return null;
    const pad = Math.max(0.5, (b.max.y - b.min.y) * 0.08);
    const w = Math.max(1, b.max.x - b.min.x + 2 * pad);
    const h = Math.max(1, b.max.y - b.min.y + 2 * pad);
    const d = lines
      .map((l) => l.points.map((p, i) => `${i ? 'L' : 'M'}${(p.x - b.min.x + pad).toFixed(2)} ${(p.y - b.min.y + pad).toFixed(2)}`).join('') + (l.closed ? 'Z' : ''))
      .join('');
    return { d, w, h };
  }, [lines]);
  if (lines === undefined) return <span className={`k-lt-preview loading ${className ?? ''}`} style={{ height }} aria-hidden />;
  if (!data) return <span className={`k-lt-preview none ${className ?? ''}`}>{t('lettering.fonts.noPreview')}</span>;
  const width = Math.min(260, (data.w / data.h) * height);
  return (
    <svg className={`k-lt-preview ${className ?? ''}`} width={width} height={height} viewBox={`0 0 ${data.w.toFixed(2)} ${data.h.toFixed(2)}`} role={title ? 'img' : undefined} aria-label={title} aria-hidden={title ? undefined : true}>
      <path d={data.d} vectorEffect="non-scaling-stroke" />
    </svg>
  );
});
