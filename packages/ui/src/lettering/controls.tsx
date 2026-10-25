// Small shared controls of the lettering UI.

import { memo, useMemo, type ReactNode } from 'react'; // ui-k45 (D-64): ReactNode
import { useTranslation } from 'react-i18next';
import type { GlyphStitch, Polyline } from '@kasnak/engine-api'; // ui-k45 (D-64): GlyphStitch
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

// ----- ui-k45 (D-64): pictures of the lettering stitches ---------------------------------------

const GlyphSvg = ({ children }: { children: ReactNode }) => (
  <svg className="k-ico" width={20} height={20} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.4} strokeLinecap="round" strokeLinejoin="round" aria-hidden focusable="false">
    {children}
  </svg>
);

/** One small picture per lettering stitch (decorative; the picker's text names it). */
export const GLYPH_STITCH_ICONS: Record<GlyphStitch, ReactNode> = {
  auto: (
    <GlyphSvg>
      <path d="M5 19L11 5l6 14M7.6 13.5h6.8" />
      <path d="M18.5 4.5v3M17 6h3" />
    </GlyphSvg>
  ),
  satin: (
    <GlyphSvg>
      <path d="M6 20L12 4l6 16" strokeOpacity={0.45} />
      <path d="M7 17l3.5-1M8 14l3-1M9 11l2.6-1M10 8l2-.8M13 9.5l1.3 3.5M13.6 12.5l1.3 3.6M14.3 15.6l1.4 3.8" />
    </GlyphSvg>
  ),
  fill: (
    <GlyphSvg>
      <path d="M5 20L12 4l7 16H5z" strokeOpacity={0.45} />
      <path d="M7.5 18.5l4-4M9.5 18.5l5-5M12 18.5l3.5-3.5M9.3 14l3.5-3.5M10.6 10.6l1.9-1.9" />
    </GlyphSvg>
  ),
  run: (
    <GlyphSvg>
      <path d="M5 20l1.5-3.6M7.4 14.2l1.5-3.6M9.8 8.4L11.3 4.8M12.7 4.8l1.5 3.6M15.1 10.6l1.5 3.6M17.5 16.4l1.5 3.6M8.5 14h1.8M12.7 14h2" />
    </GlyphSvg>
  ),
  // Hollow letter: both edges of the stroke as running stitches.
  outline: (
    <GlyphSvg>
      <path d="M4 20L10.5 4h3L20 20h-3.2l-1.5-4H8.7l-1.5 4H4z" strokeDasharray="2 1.4" />
      <path d="M9.8 13h4.4L12 7.2 9.8 13z" strokeDasharray="1.6 1.2" />
    </GlyphSvg>
  ),
};
