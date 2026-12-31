// Small HTML widgets on the canvas (ui-canvas K1): the guide position field (double-click a
// guide, CV-05), the stacked-objects chooser (Alt-click, SE-04) and the true-size calibration
// panel (CV-12).

import { useEffect, useRef, useState, type PointerEvent as RPointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { Trash2, X } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { formatLength, parseLength } from '../lib/units';
import { useLengthUnit } from '../components/common/useLengthUnit';
import { worldToScreen, DEFAULT_PX_PER_MM, PX_PER_MM } from '../lib/view';
import { commitGuides, setGuidePosition } from '../tools/guides';
import { CARD_MM, saveCalibration, savedPxPerMm } from './trueSize';

const stop = (e: { stopPropagation(): void }) => e.stopPropagation();

/** Type a guide's position (Enter applies, Esc closes, the bin deletes it). */
export function GuideEditor() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const index = useApp((s) => s.guideEdit);
  const guide = useApp((s) => (s.guideEdit === null ? null : (s.design?.guides?.[s.guideEdit] ?? null)));
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const unit = useLengthUnit();
  const [text, setText] = useState('');
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (guide) {
      setText(formatLength(guide.position, unit, { locale: i18n.language, decimals: 2 }));
      requestAnimationFrame(() => ref.current?.select());
    }
  }, [index, guide?.position, unit, i18n.language]); // eslint-disable-line react-hooks/exhaustive-deps
  if (index === null || !guide) return null;
  const close = () => c.store.setState({ guideEdit: null });
  const p = worldToScreen(view, viewport, guide.orientation === 'vertical' ? { x: guide.position, y: view.centerY } : { x: view.centerX, y: guide.position });
  const style = guide.orientation === 'vertical' ? { left: Math.min(viewport.width - 200, p.x + 8), top: 40 } : { left: 40, top: Math.max(30, p.y - 44) };
  const apply = () => {
    const mm = parseLength(text, unit);
    if (mm !== null) void setGuidePosition(c, index, mm);
    close();
  };
  return (
    <div className="k-guide-editor" style={style} onPointerDown={stop} onDoubleClick={stop}>
      <label className="k-inline-field">
        {t(guide.orientation === 'vertical' ? 'canvasK1.guideX' : 'canvasK1.guideY')}
        <input
          ref={ref}
          className="k-input"
          value={text}
          aria-label={t('canvasK1.guidePosition')}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === 'Enter') apply();
            if (e.key === 'Escape') close();
          }}
          onBlur={close}
        />
      </label>
      <button
        type="button"
        className="k-icon-btn small"
        aria-label={t('canvasK1.guideDelete')}
        title={t('canvasK1.guideDelete')}
        onPointerDown={(e) => e.preventDefault()}
        onClick={() => {
          const cur = c.store.getState().design?.guides ?? [];
          void commitGuides(c, cur.filter((_, i) => i !== index), 'canvasK1.cmd_deleteGuide');
          close();
        }}
      >
        <Trash2 size={14} aria-hidden />
      </button>
    </div>
  );
}

/** Objects under the last Alt-click, top first; a click selects one. */
export function StackChooser() {
  const { t } = useTranslation();
  const c = useController();
  const chooser = useApp((s) => s.stackChooser);
  const objects = useApp((s) => s.design?.objects);
  const palette = useApp((s) => s.design?.palette);
  const selection = useApp((s) => s.selection);
  const viewport = useApp((s) => s.viewport);
  useEffect(() => {
    if (!chooser) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      c.store.setState({ stackChooser: null });
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [chooser, c]);
  if (!chooser || !objects) return null;
  const items = chooser.ids.map((id) => objects.find((o) => o.id === id)).filter((o) => !!o);
  if (items.length < 2) return null;
  const left = Math.min(chooser.at.x + 14, viewport.width - 220);
  const top = Math.min(chooser.at.y + 10, viewport.height - 30 - items.length * 30);
  return (
    <div className="k-stack-chooser" role="listbox" aria-label={t('canvasK1.stackTitle')} style={{ left, top }} onPointerDown={stop}>
      <div className="k-stack-title">{t('canvasK1.stackTitle')}</div>
      {items.map((o) => (
        <button
          key={o.id}
          type="button"
          role="option"
          aria-selected={selection.includes(o.id)}
          className={`k-stack-item${selection.includes(o.id) ? ' on' : ''}`}
          onClick={() => {
            c.select([o.id], { exact: true });
            c.store.setState({ stackChooser: null });
          }}
        >
          <span className="k-swatch small" style={{ background: palette?.[o.thread]?.color ?? '#888' }} aria-hidden />
          {o.name}
        </button>
      ))}
    </div>
  );
}

/** CV-12: match the drawn bank card to a real one; saved for this device. */
export function TrueSizePanel() {
  const { t } = useTranslation();
  const c = useController();
  const open = useApp((s) => s.trueSizeOpen);
  const [pxPerMm, setPx] = useState(() => savedPxPerMm() ?? DEFAULT_PX_PER_MM);
  const drag = useRef<{ x: number; start: number } | null>(null);
  useEffect(() => {
    if (open) setPx(savedPxPerMm() ?? PX_PER_MM);
  }, [open]);
  if (!open) return null;
  const close = () => c.store.setState({ trueSizeOpen: false });
  const w = CARD_MM.width * pxPerMm;
  const h = CARD_MM.height * pxPerMm;
  const onDown = (e: RPointerEvent) => {
    e.stopPropagation();
    (e.target as Element).setPointerCapture?.(e.pointerId);
    drag.current = { x: e.clientX, start: pxPerMm };
  };
  const onMove = (e: RPointerEvent) => {
    if (!drag.current) return;
    const next = drag.current.start + (e.clientX - drag.current.x) / CARD_MM.width;
    setPx(Math.max(1.5, Math.min(16, next)));
  };
  const onUp = () => {
    drag.current = null;
  };
  return (
    <div className="k-truesize" role="dialog" aria-label={t('canvasK1.trueSizeTitle')} onPointerDown={stop}>
      <div className="k-truesize-head">
        <strong>{t('canvasK1.trueSizeTitle')}</strong>
        <button type="button" className="k-icon-btn small" aria-label={t('common.close')} onClick={close}>
          <X size={14} aria-hidden />
        </button>
      </div>
      <p className="k-field-hint">{t('canvasK1.trueSizeHint')}</p>
      <div className="k-truesize-card" style={{ width: w, height: h }}>
        <span className="k-truesize-chip" aria-hidden />
        <span className="k-truesize-size">
          {CARD_MM.width} × {CARD_MM.height} mm
        </span>
        <span className="k-truesize-grip" role="slider" aria-label={t('canvasK1.trueSizeGrip')} aria-valuenow={Math.round(pxPerMm * 25.4)} aria-valuemin={40} aria-valuemax={400} tabIndex={0}
          onPointerDown={onDown}
          onPointerMove={onMove}
          onPointerUp={onUp}
          onKeyDown={(e) => {
            if (e.key === 'ArrowRight' || e.key === 'ArrowUp') setPx((v) => Math.min(16, v + (e.shiftKey ? 0.05 : 0.01)));
            if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') setPx((v) => Math.max(1.5, v - (e.shiftKey ? 0.05 : 0.01)));
          }}
        />
      </div>
      <input
        type="range"
        className="k-slider"
        aria-label={t('canvasK1.trueSizeGrip')}
        min={1.5}
        max={16}
        step={0.005}
        value={pxPerMm}
        onChange={(e) => setPx(Number(e.target.value))}
      />
      <div className="k-truesize-actions">
        <button
          type="button"
          className="k-btn small"
          onClick={() => {
            saveCalibration(null);
            setPx(DEFAULT_PX_PER_MM);
          }}
        >
          {t('canvasK1.trueSizeReset')}
        </button>
        <button
          type="button"
          className="k-btn small primary"
          onClick={() => {
            saveCalibration(pxPerMm);
            close();
            c.zoom100();
          }}
        >
          {t('canvasK1.trueSizeSave')}
        </button>
      </div>
    </div>
  );
}
