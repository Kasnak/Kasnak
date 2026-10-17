// "Stitch angle" control shared by fill, satin and text (and multi-selections): an
// Automatic / Fixed toggle (satin and text only), a draggable dial, the number with a slider and
// quick buttons 0/45/90/135. Live preview while dragging; one commit on release.
// Angles: degrees, 0 = horizontal, clockwise positive on screen (Y down), stored in [0, 180).

import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { normalizeStitchAngle } from '../../lib/objects';
import { NumberField, Segmented } from '../common/controls';

export interface AngleControlProps {
  /** Number = fixed; null = automatic; 'mixed' = multi-selection with different values. */
  angle: number | null | 'mixed';
  /** Satin and text can be automatic; fill always has a fixed angle. */
  allowAuto: boolean;
  /** Help shown under the control (automatic mode / fill). */
  hint?: string;
  /** Angle used when switching from Automatic to Fixed. */
  fixedDefault?: number;
  /** Hide the "Stitch angle" label (when a section title already says it). */
  hideLabel?: boolean;
  onPreview: (deg: number) => void;
  onCommit: (deg: number | null) => void;
  onCancel: () => void;
}

const QUICK = [0, 45, 90, 135];

export function AngleControl({ angle, allowAuto, hint, fixedDefault = 0, hideLabel = false, onPreview, onCommit, onCancel }: AngleControlProps) {
  const { t } = useTranslation();
  const auto = angle === null;
  const value = typeof angle === 'number' ? angle : fixedDefault;
  const [dialLive, setDialLive] = useState<number | null>(null);
  const dialRef = useRef<SVGSVGElement>(null);
  const dragging = useRef(false);
  const shown = dialLive ?? value;

  const fromPointer = (e: React.PointerEvent): number => {
    const r = dialRef.current!.getBoundingClientRect();
    const a = (Math.atan2(e.clientY - (r.top + r.height / 2), e.clientX - (r.left + r.width / 2)) * 180) / Math.PI;
    return normalizeStitchAngle(e.shiftKey ? Math.round(a / 15) * 15 : Math.round(a));
  };

  const rad = (shown * Math.PI) / 180;
  const dx = Math.cos(rad) * 11;
  const dy = Math.sin(rad) * 11;

  return (
    <div className="k-angle-control">
      {(!hideLabel || allowAuto) && (
      <div className="k-field-row">
        {!hideLabel && <span className="k-field-label">{t('angle.label')}</span>}
        {allowAuto && (
          <Segmented<'auto' | 'fixed'>
            ariaLabel={t('angle.label')}
            value={auto ? 'auto' : 'fixed'}
            options={[
              { value: 'auto', label: t('angle.auto'), description: t('angle.autoDescription') },
              { value: 'fixed', label: t('angle.fixed'), description: t('angle.fixedDescription') },
            ]}
            onChange={(m) => onCommit(m === 'auto' ? null : value)}
          />
        )}
      </div>
      )}
      {!auto && (
        <div className="k-angle-row">
          <svg
            ref={dialRef}
            className="k-angle-dial"
            width={32}
            height={32}
            viewBox="-16 -16 32 32"
            role="slider"
            aria-label={t('angle.dial')}
            aria-valuemin={0}
            aria-valuemax={179}
            aria-valuenow={Math.round(shown)}
            tabIndex={0}
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture(e.pointerId);
              dragging.current = true;
              const a = fromPointer(e);
              setDialLive(a);
              onPreview(a);
            }}
            onPointerMove={(e) => {
              if (!dragging.current) return;
              const a = fromPointer(e);
              setDialLive(a);
              onPreview(a);
            }}
            onPointerUp={(e) => {
              if (!dragging.current) return;
              dragging.current = false;
              const a = fromPointer(e);
              setDialLive(null);
              onCommit(a);
            }}
            onKeyDown={(e) => {
              const step = e.shiftKey ? 15 : 1;
              if (e.key === 'ArrowRight' || e.key === 'ArrowDown') onCommit(normalizeStitchAngle(value + step));
              else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') onCommit(normalizeStitchAngle(value - step));
              else return;
              e.preventDefault();
            }}
          >
            <circle r={14} className="k-angle-dial-face" />
            <line x1={-dx} y1={-dy} x2={dx} y2={dy} className="k-angle-dial-line" />
            <circle cx={dx} cy={dy} r={2.6} className="k-angle-dial-knob" />
          </svg>
          <div className="k-angle-number">
            <NumberField
              label={t('angle.degrees')}
              value={shown}
              min={0}
              max={179}
              step={1}
              decimals={1}
              hardMin={-360}
              hardMax={360}
              unit="°"
              slider
              onPreview={(v) => onPreview(normalizeStitchAngle(v))}
              onCommit={(v) => onCommit(normalizeStitchAngle(v))}
              onCancel={onCancel}
            />
          </div>
        </div>
      )}
      {!auto && (
        <div className="k-angle-quick" role="group" aria-label={t('angle.quick')}>
          {QUICK.map((q) => (
            <button
              key={q}
              type="button"
              className={`k-chip small${angle === q ? ' selected' : ''}`}
              aria-pressed={angle === q}
              onClick={() => onCommit(q)}
            >
              {q}°
            </button>
          ))}
        </div>
      )}
      {angle === 'mixed' && <p className="k-field-hint">{t('angle.mixed')}</p>}
      {hint && <p className="k-field-hint">{hint}</p>}
    </div>
  );
}
