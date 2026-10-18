// Gradient density editor (FS-17): a small curve of 2–4 stops along the stitch progression
// (fill: from the first row to the last; satin: from the column start to its end). Each stop is a
// spacing multiplier (1 = the object's density, 2 = rows twice as far apart). Drag stops (live
// preview, one commit on release), use the arrow keys on a focused stop, add / remove stops, or
// start from a preset. The filled area shows how dense the stitching is along the object.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Plus, Minus } from 'lucide-react';
import type { DensityProfile } from '@kasnak/engine-api';
import { NumberField } from '../common/controls';

export const FACTOR_MIN = 0.5;
export const FACTOR_MAX = 4;
export const MAX_STOPS = 4;
export const MIN_STOPS = 2;

const W = 240;
const H = 84;
const PX = 12;
const PY = 10;
const PW = W - 2 * PX;
const PH = H - 2 * PY;

const round = (v: number, d = 2) => Math.round(v * 10 ** d) / 10 ** d;
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Stops sorted, clamped and rounded (positions 0..1, factors 0.5..4). */
export function normalizeProfile(p: DensityProfile): DensityProfile {
  const stops = p.stops
    .filter((s) => Number.isFinite(s.at) && Number.isFinite(s.factor))
    .map((s) => ({ at: round(clamp(s.at, 0, 1)), factor: round(clamp(s.factor, FACTOR_MIN, FACTOR_MAX)) }))
    .sort((a, b) => a.at - b.at)
    .slice(0, MAX_STOPS);
  return { stops };
}

/** Factor at `at`, interpolated linearly between stops and held outside them (engine rule). */
export function factorAt(p: DensityProfile, at: number): number {
  const s = p.stops;
  if (!s.length) return 1;
  if (at <= s[0].at) return s[0].factor;
  for (let i = 1; i < s.length; i++) {
    if (at <= s[i].at) {
      const a = s[i - 1];
      const b = s[i];
      const t = b.at - a.at > 1e-9 ? (at - a.at) / (b.at - a.at) : 1;
      return a.factor + (b.factor - a.factor) * t;
    }
  }
  return s[s.length - 1].factor;
}

/** A new stop in the middle of the widest gap (factor interpolated). */
export function addStop(p: DensityProfile): DensityProfile {
  if (p.stops.length >= MAX_STOPS) return p;
  const pts = [0, ...p.stops.map((s) => s.at), 1];
  let best = 0;
  let at = 0.5;
  for (let i = 1; i < pts.length; i++) {
    if (pts[i] - pts[i - 1] > best) {
      best = pts[i] - pts[i - 1];
      at = (pts[i] + pts[i - 1]) / 2;
    }
  }
  return normalizeProfile({ stops: [...p.stops, { at, factor: factorAt(p, at) }] });
}

export function removeStop(p: DensityProfile, i: number): DensityProfile {
  if (p.stops.length <= MIN_STOPS) return p;
  return { stops: p.stops.filter((_, j) => j !== i) };
}

export const DENSITY_PRESETS: { id: 'fadeOut' | 'fadeIn' | 'lightCentre'; profile: DensityProfile }[] = [
  { id: 'fadeOut', profile: { stops: [{ at: 0, factor: 1 }, { at: 1, factor: 3 }] } },
  { id: 'fadeIn', profile: { stops: [{ at: 0, factor: 3 }, { at: 1, factor: 1 }] } },
  { id: 'lightCentre', profile: { stops: [{ at: 0, factor: 1 }, { at: 0.5, factor: 2.5 }, { at: 1, factor: 1 }] } },
];

const xOf = (at: number) => PX + at * PW;
const yOf = (factor: number) => PY + ((factor - FACTOR_MIN) / (FACTOR_MAX - FACTOR_MIN)) * PH;

export interface DensityProfileEditorProps {
  profile: DensityProfile;
  /** Several objects with different curves: the editor shows the first one. */
  mixed?: boolean;
  onPreview: (p: DensityProfile) => void;
  onCommit: (p: DensityProfile) => void;
  onCancel: () => void;
}

export function DensityProfileEditor({ profile, mixed, onPreview, onCommit, onCancel }: DensityProfileEditorProps) {
  const { t, i18n } = useTranslation();
  const [live, setLive] = useState<DensityProfile | null>(null);
  const [sel, setSel] = useState(0);
  const svgRef = useRef<SVGSVGElement>(null);
  const drag = useRef<{ i: number; moved: boolean } | null>(null);
  const liveRef = useRef<DensityProfile | null>(null);
  const keyTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const p = live ?? profile;
  const stops = p.stops;
  const si = Math.min(sel, stops.length - 1);

  useEffect(() => () => {
    if (keyTimer.current) clearTimeout(keyTimer.current);
  }, []);

  const show = (next: DensityProfile) => {
    liveRef.current = next;
    setLive(next);
    onPreview(next);
  };
  const commit = (next: DensityProfile) => {
    liveRef.current = null;
    setLive(null);
    onCommit(normalizeProfile(next));
  };

  /** Move stop i, keeping it between its neighbours. */
  const moved = (base: DensityProfile, i: number, at: number, factor: number): DensityProfile => {
    const s = base.stops;
    const lo = i > 0 ? s[i - 1].at + 0.01 : 0;
    const hi = i < s.length - 1 ? s[i + 1].at - 0.01 : 1;
    return { stops: s.map((x, j) => (j === i ? { at: round(clamp(at, lo, hi)), factor: round(clamp(factor, FACTOR_MIN, FACTOR_MAX)) } : x)) };
  };

  const fromPointer = (e: React.PointerEvent): { at: number; factor: number } | null => {
    const r = svgRef.current?.getBoundingClientRect();
    if (!r || r.width < 1 || r.height < 1) return null;
    const x = ((e.clientX - r.left) / r.width) * W;
    const y = ((e.clientY - r.top) / r.height) * H;
    return { at: (x - PX) / PW, factor: FACTOR_MIN + ((y - PY) / PH) * (FACTOR_MAX - FACTOR_MIN) };
  };

  const keyEdit = (i: number, e: React.KeyboardEvent) => {
    const base = liveRef.current ?? profile;
    const s = base.stops[i];
    if (!s) return;
    const fine = e.shiftKey ? 0.01 : 0.05;
    let next: DensityProfile | null = null;
    if (e.key === 'ArrowLeft') next = moved(base, i, s.at - fine, s.factor);
    else if (e.key === 'ArrowRight') next = moved(base, i, s.at + fine, s.factor);
    else if (e.key === 'ArrowUp') next = moved(base, i, s.at, s.factor - (e.shiftKey ? 0.05 : 0.1));
    else if (e.key === 'ArrowDown') next = moved(base, i, s.at, s.factor + (e.shiftKey ? 0.05 : 0.1));
    else if ((e.key === 'Delete' || e.key === 'Backspace') && base.stops.length > MIN_STOPS) {
      e.preventDefault();
      setSel(Math.max(0, i - 1));
      commit(removeStop(base, i));
      return;
    } else if (e.key === 'Escape' && liveRef.current) {
      e.preventDefault();
      if (keyTimer.current) clearTimeout(keyTimer.current);
      liveRef.current = null;
      setLive(null);
      onCancel();
      return;
    }
    if (!next) return;
    e.preventDefault();
    show(next);
    if (keyTimer.current) clearTimeout(keyTimer.current);
    keyTimer.current = setTimeout(() => liveRef.current && commit(liveRef.current), 600);
  };

  // Curve: factor sampled across 0..1; filled down to the bottom (taller = denser).
  const samples = Array.from({ length: 49 }, (_, k) => k / 48);
  const curve = samples.map((a) => `${xOf(a).toFixed(1)},${yOf(factorAt(p, a)).toFixed(1)}`);
  const area = `M${xOf(0)},${PY + PH} L${curve.join(' L')} L${xOf(1)},${PY + PH} Z`;
  const fmt = (v: number, d = 2) => new Intl.NumberFormat(i18n.language, { maximumFractionDigits: d }).format(v);
  const sel1 = stops[si];

  return (
    <div className="k-density-editor">
      <div className="k-chip-list" role="group" aria-label={t('densityProfile.presets')}>
        {DENSITY_PRESETS.map((pr) => (
          <button key={pr.id} type="button" className="k-chip small" onClick={() => commit(pr.profile)}>
            {t(`densityProfile.${pr.id}`)}
          </button>
        ))}
      </div>
      <svg
        ref={svgRef}
        className="k-density-chart"
        viewBox={`0 0 ${W} ${H}`}
        role="group"
        aria-label={t('densityProfile.chart')}
        onPointerMove={(e) => {
          const d = drag.current;
          if (!d) return;
          const v = fromPointer(e);
          if (!v) return;
          d.moved = true;
          show(moved(liveRef.current ?? profile, d.i, v.at, v.factor));
        }}
        onPointerUp={(e) => {
          const d = drag.current;
          drag.current = null;
          (e.target as Element).releasePointerCapture?.(e.pointerId);
          if (d?.moved && liveRef.current) commit(liveRef.current);
        }}
        onDoubleClick={(e) => {
          const v = fromPointer(e as unknown as React.PointerEvent);
          if (!v || stops.length >= MAX_STOPS) return;
          const at = clamp(v.at, 0, 1);
          commit({ stops: [...stops, { at, factor: factorAt(p, at) }] });
        }}
      >
        <text x={PX} y={PY - 2} className="k-density-axis">
          {t('densityProfile.denser')}
        </text>
        <text x={W - PX} y={H - 1} className="k-density-axis" textAnchor="end">
          {t('densityProfile.along')}
        </text>
        <line x1={PX} x2={W - PX} y1={yOf(1)} y2={yOf(1)} className="k-density-base" />
        <path d={area} className="k-density-area" />
        <polyline points={curve.join(' ')} className="k-density-line" />
        {stops.map((s, i) => (
          <circle
            key={i}
            cx={xOf(s.at)}
            cy={yOf(s.factor)}
            r={i === si ? 6 : 5}
            className={`k-density-stop${i === si ? ' selected' : ''}`}
            role="slider"
            tabIndex={0}
            aria-label={t('densityProfile.stop', { n: i + 1 })}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(s.at * 100)}
            aria-valuetext={t('densityProfile.stopValue', { at: Math.round(s.at * 100), factor: fmt(s.factor) })}
            onFocus={() => setSel(i)}
            onKeyDown={(e) => keyEdit(i, e)}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              e.stopPropagation();
              (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
              drag.current = { i, moved: false };
              setSel(i);
            }}
          />
        ))}
      </svg>
      <div className="k-density-actions">
        <button type="button" className="k-btn ghost small" disabled={stops.length >= MAX_STOPS} onClick={() => commit(addStop(p))}>
          <Plus size={14} aria-hidden /> {t('densityProfile.add')}
        </button>
        <button
          type="button"
          className="k-btn ghost small"
          disabled={stops.length <= MIN_STOPS}
          onClick={() => {
            setSel(Math.max(0, si - 1));
            commit(removeStop(p, si));
          }}
        >
          <Minus size={14} aria-hidden /> {t('densityProfile.remove')}
        </button>
      </div>
      {sel1 && (
        <div className="k-density-stop-fields">
          <NumberField
            label={t('densityProfile.position')}
            value={Math.round(sel1.at * 100)}
            min={0}
            max={100}
            step={1}
            decimals={0}
            unit="%"
            onPreview={(v) => show(moved(profile, si, v / 100, sel1.factor))}
            onCommit={(v) => commit(moved(profile, si, v / 100, sel1.factor))}
            onCancel={() => {
              setLive(null);
              onCancel();
            }}
          />
          <NumberField
            label={t('densityProfile.factor')}
            hint={undefined}
            value={sel1.factor}
            min={FACTOR_MIN}
            max={FACTOR_MAX}
            step={0.05}
            decimals={2}
            unit="×"
            onPreview={(v) => show(moved(profile, si, sel1.at, v))}
            onCommit={(v) => commit(moved(profile, si, sel1.at, v))}
            onCancel={() => {
              setLive(null);
              onCancel();
            }}
          />
        </div>
      )}
      <p className="k-field-hint">{mixed ? t('densityProfile.mixed') : t('densityProfile.hint')}</p>
    </div>
  );
}
