// ui-fixes (owner report 2026-10-26): the function panel's drawer and its collapsed tab, rendered
// inside the properties panel (`aside.k-right`) and positioned over the canvas against its left
// edge (see functionPanel.ts). Header: icon, name, collapse (hide), ✕ (close). The left edge can be
// dragged (or moved with ← / → when focused) to change the width.

import { useEffect, useLayoutEffect, useRef, type KeyboardEvent as RKeyboardEvent, type PointerEvent as RPointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronsRight, SlidersHorizontal, X } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { languageDir } from '../i18n';
import { closeFunctionPanel, setFunctionPanelCollapsed, setFunctionPanelWidth, useFunctionPanel, type FunctionSpec } from './functionPanel';
import { SelectionUnderPanel } from './SelectionUnderPanel';

/** The body as its own component (keyed by the function id): hooks inside `render` are fine. */
function Body({ spec }: { spec: FunctionSpec }) {
  return <>{spec.render()}</>;
}

export function FunctionPanelHost() {
  const { t } = useTranslation();
  const c = useController();
  const spec = useFunctionPanel((s) => s.current);
  const collapsed = useFunctionPanel((s) => s.collapsed);
  const width = useFunctionPanel((s) => s.width);
  const rtl = useApp((s) => languageDir(s.language) === 'rtl'); // D-116: right to left, the drawer hangs on its left side
  const ref = useRef<HTMLElement>(null);
  const anchor = useRef<HTMLSpanElement>(null);
  const resize = useRef<{ x: number; w: number } | null>(null);

  // Another function shows the top of its body (its settings), without stealing focus from the canvas.
  const id = spec?.id;
  useEffect(() => {
    const body = ref.current?.querySelector<HTMLElement>('.k-fn-body');
    if (body) body.scrollTop = 0;
  }, [id]);

  // Canvas overlays on the right (view switch, minimap, help card, tool options) keep clear of the
  // drawer: --k-fn-inset on the app root (CSS; the canvas itself never changes size).
  const inset = spec && !collapsed ? width : 0;
  useLayoutEffect(() => {
    const app = anchor.current?.closest<HTMLElement>('.kasnak-app');
    if (!app) return;
    app.style.setProperty('--k-fn-inset', `${inset}px`);
    return () => {
      app.style.removeProperty('--k-fn-inset');
    };
  }, [inset]);

  // ui-fn (arrange/digitize), audit: the drawer (and its tab) end at the bottom of the canvas area,
  // so the simulator controls and the sewing-order strip below it stay uncovered and usable. A
  // percentage of the properties column (`--k-fn-bottom` on `.k-right`): independent of the UI
  // scale's zoom; follows the strip folding, the simulator opening and window resizes.
  const open = !!spec;
  useLayoutEffect(() => {
    const right = anchor.current?.closest<HTMLElement>('.k-right');
    const wrap = anchor.current?.closest('.kasnak-app')?.querySelector<HTMLElement>('.k-canvas-wrap');
    if (!open || !right || !wrap) return;
    const place = () => {
      const r = right.getBoundingClientRect();
      const w = wrap.getBoundingClientRect();
      const below = r.height > 0 && w.height > 0 ? Math.max(0, r.bottom - w.bottom) : 0;
      right.style.setProperty('--k-fn-bottom', `${r.height > 0 ? Math.round((below / r.height) * 100000) / 1000 : 0}%`);
    };
    place();
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(place) : null;
    ro?.observe(wrap);
    ro?.observe(right);
    window.addEventListener('resize', place);
    return () => {
      ro?.disconnect();
      window.removeEventListener('resize', place);
      right.style.removeProperty('--k-fn-bottom');
    };
  }, [open]);

  if (!spec) return <span ref={anchor} className="k-fn-anchor" hidden />;
  const title = typeof spec.title === 'function' ? spec.title(t) : spec.title;
  const icon = spec.icon ?? <SlidersHorizontal size={15} aria-hidden />;

  const onKeyDown = (e: RKeyboardEvent) => {
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    const el = e.target as HTMLElement;
    // A text field takes its own Esc first (cancel the typed value).
    if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') {
      const type = (el as HTMLInputElement).type;
      if (el.tagName !== 'INPUT' || !['checkbox', 'radio', 'range', 'button'].includes(type)) return;
    }
    e.preventDefault();
    e.stopPropagation();
    closeFunctionPanel(c, spec.id);
  };

  const onResizeDown = (e: RPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    resize.current = { x: e.clientX, w: width };
  };
  const onResizeMove = (e: RPointerEvent<HTMLDivElement>) => {
    const r = resize.current;
    if (!r) return;
    // the drawer grows away from the side it is attached on: to the left, or to the right in Arabic and Hebrew (D-116)
    setFunctionPanelWidth(c, r.w + (r.x - e.clientX) * (rtl ? -1 : 1), false);
  };
  const onResizeUp = (e: RPointerEvent<HTMLDivElement>) => {
    if (!resize.current) return;
    resize.current = null;
    (e.currentTarget as Element).releasePointerCapture?.(e.pointerId);
    setFunctionPanelWidth(c, width);
  };

  return (
    <>
      <span ref={anchor} className="k-fn-anchor" hidden />
      {collapsed && (
        <button
          type="button"
          className="k-fn-tab"
          aria-label={t('layout.fn.expandNamed', { name: title })}
          title={t('layout.fn.expandNamed', { name: title })}
          onClick={() => setFunctionPanelCollapsed(c, false)}
        >
          {icon}
          <span className="k-fn-tab-name">{title}</span>
        </button>
      )}
      <aside
        ref={ref}
        className="k-fn-panel"
        hidden={collapsed}
        aria-label={title}
        data-function={spec.id}
        style={{ width }}
        onKeyDown={onKeyDown}
        // The canvas below never sees the drawer's pointer events.
        onPointerDown={(e) => e.stopPropagation()}
        onWheel={(e) => e.stopPropagation()}
      >
        <div
          className="k-fn-resize"
          role="separator"
          aria-orientation="vertical"
          aria-label={t('layout.fn.resize')}
          aria-valuenow={width}
          tabIndex={0}
          onPointerDown={onResizeDown}
          onPointerMove={onResizeMove}
          onPointerUp={onResizeUp}
          onPointerCancel={onResizeUp}
          onKeyDown={(e) => {
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
              e.preventDefault();
              setFunctionPanelWidth(c, width + (e.key === (rtl ? 'ArrowRight' : 'ArrowLeft') ? 20 : -20));
            }
          }}
        />
        <header className="k-fn-header">
          <span className="k-fn-icon" aria-hidden>
            {icon}
          </span>
          <h2 className="k-fn-title">{title}</h2>
          <button type="button" className="k-icon-btn small" aria-label={t('layout.fn.collapse')} title={t('layout.fn.collapse')} onClick={() => setFunctionPanelCollapsed(c, true)}>
            <ChevronsRight size={15} />
          </button>
          <button type="button" className="k-icon-btn small" aria-label={t('layout.fn.close')} title={t('layout.fn.close')} onClick={() => closeFunctionPanel(c, spec.id)}>
            <X size={15} />
          </button>
        </header>
        <SelectionUnderPanel width={width} />
        <div className="k-fn-body">
          <Body key={spec.id} spec={spec} />
        </div>
      </aside>
    </>
  );
}
