// Image → embroidery picture area (AD-03, AD-04): the original with a crop frame (drag the frame or
// its eight handles; arrow keys move a focused handle 1 px, Shift 10 px; fractional pixels are kept)
// or the live colour-reduction preview from the engine.

import { useRef, type KeyboardEvent as RKeyboardEvent, type PointerEvent as RPointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { dragCrop, type CropHandle, type CropRect } from '../../shell/imageTrack';

const HANDLES: Exclude<CropHandle, 'move'>[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

export function ImageCropView({
  url,
  alt,
  size,
  crop,
  onCrop,
  onSize,
}: {
  url: string;
  alt: string;
  /** Natural image size (px); null until known. */
  size: { w: number; h: number } | null;
  crop: CropRect | null;
  onCrop: (r: CropRect) => void;
  onSize: (s: { w: number; h: number }) => void;
}) {
  const { t } = useTranslation();
  const boxRef = useRef<HTMLDivElement>(null);
  const drag = useRef<{ handle: CropHandle; x: number; y: number; start: CropRect } | null>(null);
  const r: CropRect | null = size ? (crop ?? { x: 0, y: 0, width: size.w, height: size.h }) : null;

  const scale = () => {
    const el = boxRef.current;
    if (!el || !size) return 1;
    return size.w / Math.max(1, el.getBoundingClientRect().width);
  };
  const down = (handle: CropHandle) => (e: RPointerEvent<HTMLElement>) => {
    if (!r || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    drag.current = { handle, x: e.clientX, y: e.clientY, start: r };
  };
  const move = (e: RPointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d || !size) return;
    const k = scale();
    onCrop(dragCrop(d.start, d.handle, (e.clientX - d.x) * k, (e.clientY - d.y) * k, size.w, size.h));
  };
  const up = (e: RPointerEvent<HTMLElement>) => {
    (e.currentTarget as Element).releasePointerCapture?.(e.pointerId);
    drag.current = null;
  };
  const key = (handle: CropHandle) => (e: RKeyboardEvent<HTMLElement>) => {
    if (!r || !size) return;
    const step = e.shiftKey ? 10 : 1;
    const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
    if (!d) return;
    e.preventDefault();
    e.stopPropagation();
    onCrop(dragCrop(r, handle, d[0], d[1], size.w, size.h));
  };
  const pct = (v: number, of: number) => `${(v / of) * 100}%`;

  return (
    <div className="k-crop" ref={boxRef}>
      <img
        src={url}
        alt={alt}
        draggable={false}
        onLoad={(e) => {
          const img = e.currentTarget;
          if (img.naturalWidth > 0 && img.naturalHeight > 0) onSize({ w: img.naturalWidth, h: img.naturalHeight });
        }}
      />
      {r && size && (
        <div
          className="k-crop-frame"
          style={{ left: pct(r.x, size.w), top: pct(r.y, size.h), width: pct(r.width, size.w), height: pct(r.height, size.h) }}
          role="group"
          aria-label={t('shell.image.crop')}
        >
          <button
            type="button"
            className="k-crop-move"
            aria-label={t('shell.image.handles.move')}
            onPointerDown={down('move')}
            onPointerMove={move}
            onPointerUp={up}
            onPointerCancel={up}
            onKeyDown={key('move')}
          />
          {HANDLES.map((h) => (
            <button
              key={h}
              type="button"
              className={`k-crop-handle ${h}`}
              aria-label={t(`shell.image.handles.${h}`)}
              onPointerDown={down(h)}
              onPointerMove={move}
              onPointerUp={up}
              onPointerCancel={up}
              onKeyDown={key(h)}
            />
          ))}
        </div>
      )}
    </div>
  );
}
