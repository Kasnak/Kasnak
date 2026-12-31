// The design canvas: background (fabric, hoop, grid) → WebGL stitch layer → SVG overlay
// (hoop outline, selection, handles, tool previews). Owns pan/zoom and feeds pointer events to
// the active tool.

import { useEffect, useMemo, useRef, useState, type SyntheticEvent, type PointerEvent as RPointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { Point } from '@kasnak/engine-api';
import { useAppStore, useApp, useController } from '../app/context';
import { isTextField, unselectField } from '../app/device';
import { screenToWorld, worldToScreen, zoomAt, panBy, pinchBy, isMouseWheel } from '../lib/view';
import { setFinger } from '../lib/fingers';
import { createTool, type CanvasPointer, type Tool, type ToolContext } from '../tools';
import { createRenderer, type StitchRenderer } from './renderer';
import { installRendererFabrics } from '../decor/fabric'; // ui-decor (K5)
import { transformBuffer } from '../lib/stitchBuffer';
import { CanvasBackground } from './CanvasBackground';
import { CanvasOverlay } from './CanvasOverlay';
import { Rulers, RULER_SIZE } from './Rulers';
import { ToolOptionsBar } from './ToolOptionsBar';
// ui-fixes (owner report 2026-10-26): design functions start from a bar above the selection
import { SelectionBar } from '../functions/SelectionBar';
import { EmptyState } from './EmptyState';
import { ViewModeSwitch } from './ViewModeSwitch';
import { CanvasContextMenu } from './CanvasContextMenu';
import { extension } from '../lib/format';
import { Controller } from '../store/controller';
import { displayRenderOptions } from '../shell/display'; // ui-shell (K1/K2)
// ui-canvas (K1)
import { endGuideDrag, moveGuideDrag, startRulerDrag, type GuideDrag } from '../tools/guides';
import { loadSnapPrefs, showSnapHint, snapPoint } from '../tools/snap';
import { cancelPointPick, finishPointPick } from '../lib/pointPick';
import { trackViewHistory } from './viewHistory';
import { applySavedCalibration } from './trueSize';
import { Minimap } from './Minimap';
import { GuideEditor, StackChooser, TrueSizePanel } from './K1Widgets';
import { openAutoDigitize } from '../components/panels/AutoDigitizePanel'; // ui-fn (arrange/digitize)
import { CommentsLayer } from '../comments/CommentsLayer'; // canvas comments (pins)

applySavedCalibration();

const IMAGE_EXTS = ['png', 'jpg', 'jpeg', 'webp', 'bmp', 'gif'];
/** Simulator: stitches highlighted behind the needle. */
const RECENT_STITCHES = 24;

/** A finger may wander this far and still be a tap (screen px). */
const TOUCH_SLOP_PX = 8;
/** Android calls two taps up to 100 px apart a double tap; quickly placed points are none. */
const DOUBLE_TAP_PX = 24;
/** Shorter than the context menu's own long press (Radix: 700 ms). */
const LONG_PRESS_MS = 600;

export function CanvasView() {
  const { t } = useTranslation();
  const controller = useController();
  const store = useAppStore();
  const containerRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const rendererRef = useRef<StitchRenderer | null>(null);
  const toolId = useApp((s) => s.tool);
  const showRulers = useApp((s) => s.showRulers);
  const [cursor, setCursor] = useState('default');
  const [panning, setPanning] = useState(false);
  const spaceDown = useRef(false);
  const panLast = useRef<{ x: number; y: number } | null>(null);
  // Fingers (D-121). The first one waits: a second one may follow to zoom. When it moves or lifts
  // alone it is the tool's. Once a pen was used, a moving finger pans and a resting palm does nothing.
  const fingers = useRef(new Map<number, Point>());
  const gesture = useRef<'none' | 'wait' | 'tool' | 'pan' | 'pinch'>('none');
  const touchStart = useRef<{ p: CanvasPointer; at: number } | null>(null);
  const touchBefore = useRef<Point | null>(null);
  const pen = useRef<'none' | 'seen' | 'down'>('none');
  /** This finger came down while a text field was in use: it finishes the text and does nothing else. */
  const finishesText = useRef(false);
  const [dropActive, setDropActive] = useState(false);

  const toolCtx: ToolContext = useMemo(
    () => ({
      controller,
      store,
      t: controller.t,
      state: () => store.getState(),
      px: (n: number) => n / store.getState().view.zoom,
      toScreen: (p) => {
        const s = store.getState();
        return worldToScreen(s.view, s.viewport, p);
      },
    }),
    [controller, store],
  );

  const tool: Tool = useMemo(() => createTool(toolId, toolCtx), [toolId, toolCtx]);
  const pointPick = useApp((s) => s.pointPick);
  const guideDrag = useRef<GuideDrag | null>(null);

  // K1: view history (CV-01), snapping prefs (CV-06); switching tools ends a design-point pick.
  useEffect(() => {
    loadSnapPrefs(controller);
    const stopHistory = trackViewHistory(controller);
    const unsub = store.subscribe((s, prev) => {
      if (s.tool !== prev.tool && s.pointPick) cancelPointPick(controller);
    });
    // Esc ends a design-point pick before the app's own Esc handling.
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && store.getState().pointPick) {
        cancelPointPick(controller);
        showSnapHint(toolCtx, null);
        e.preventDefault();
        e.stopPropagation();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      stopHistory();
      unsub();
      window.removeEventListener('keydown', onKey, true);
    };
  }, [controller, store, toolCtx]);
  useEffect(() => {
    controller.activeTool = tool;
    tool.activate?.();
    setCursor(tool.cursor);
    return () => {
      tool.cancel();
      tool.dispose?.();
      if (controller.activeTool === tool) controller.activeTool = null;
    };
  }, [tool, controller]);

  // ----- renderer ------------------------------------------------------------------------
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const r = createRenderer(canvas);
    rendererRef.current = r;

    const pushPattern = () => {
      const s = store.getState();
      const p = s.previewPattern ?? s.pattern;
      if (p) r.setPattern(p.buffer, p.threads.map((th) => th.color));
      else r.setPattern(new ArrayBuffer(0), []);
    };
    const pushOverlay = () => {
      const s = store.getState();
      // The selected objects' stitches are drawn on top only while they are being moved /
      // scaled / rotated: the buffer is transformed here, so feedback is immediate even before
      // the engine's preview pattern arrives. At rest the selection is shown by the SVG outline
      // and box, so thread colours and layering stay true.
      let buf = s.dragTransform && !s.simulator.open ? s.overlayBuffer : null;
      if (buf && s.dragTransform) buf = transformBuffer(buf, s.dragTransform);
      const first = s.design?.objects.find((o) => o.id === s.selection[0]);
      const color = (first && s.design?.palette[first.thread]?.color) || '#888888';
      r.setOverlay(buf && buf.byteLength ? buf : null, color);
    };
    const pushOptions = () => {
      const s = store.getState();
      const sim = s.simulator.open;
      r.setOptions({
        // The simulator shows realistic thread on desktop (flat on the web).
        mode: sim && s.simulator.realistic && controller.engine.features.realisticRender ? 'realistic' : s.renderMode,
        showJumps: s.showJumps,
        progress: sim ? s.simulator.progress : undefined,
        // Needle + presser foot, untrimmed jump threads and the recent-stitch glow (renderer).
        simulation: sim ? { untrimmedJumps: true, needle: true, recent: s.simulator.highlight ? RECENT_STITCHES : 0 } : null,
        dimmed: s.tool === 'nodes',
        ...displayRenderOptions(s), // ui-shell (K1/K2): display filters, thread look, density dimming (shell/display.ts)
      });
    };
    const schedule = () => r.requestRender();

    const s0 = store.getState();
    r.resize(s0.viewport.width, s0.viewport.height, window.devicePixelRatio || 1);
    r.setView(s0.view);
    pushPattern();
    pushOverlay();
    pushOptions();
    schedule();

    const unsub = store.subscribe((s, prev) => {
      let dirty = false;
      if (s.pattern !== prev.pattern || s.previewPattern !== prev.previewPattern) {
        pushPattern();
        dirty = true;
      }
      if (
        s.overlayBuffer !== prev.overlayBuffer ||
        s.dragTransform !== prev.dragTransform ||
        s.previewPattern !== prev.previewPattern ||
        s.simulator.open !== prev.simulator.open
      ) {
        pushOverlay();
        dirty = true;
      }
      if (s.viewport !== prev.viewport) {
        r.resize(s.viewport.width, s.viewport.height, window.devicePixelRatio || 1);
        dirty = true;
      }
      if (s.view !== prev.view || s.viewport !== prev.viewport) {
        r.setView(s.view);
        dirty = true;
      }
      if (
        s.renderMode !== prev.renderMode ||
        s.showJumps !== prev.showJumps ||
        s.simulator !== prev.simulator ||
        s.tool !== prev.tool ||
        s.display !== prev.display // ui-shell (K1/K2): display filters
      ) {
        pushOptions();
        dirty = true;
      }
      if (s.theme !== prev.theme) {
        pushOverlay();
        dirty = true;
      }
      if (dirty) schedule();
    });
    controller.rendererCommandCount = () => r.commandCount;
    // ui-decor (K5, AP-07): appliqué fabric under the stitches (realistic view, simulator)
    const offFabrics = installRendererFabrics(controller, r);
    return () => {
      unsub();
      offFabrics(); // ui-decor (K5)
      r.dispose();
      rendererRef.current = null;
      controller.rendererCommandCount = null;
    };
  }, [store, controller]);

  // ----- size ------------------------------------------------------------------------------
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const update = () => {
      const w = Math.max(1, Math.round(el.clientWidth));
      const h = Math.max(1, Math.round(el.clientHeight));
      const cur = store.getState().viewport;
      if (cur.width !== w || cur.height !== h) {
        const first = cur.width === 800 && cur.height === 600 && !store.getState().ready;
        store.setState({ viewport: { width: w, height: h } });
        if (first) controller.zoomToFit(true);
      }
    };
    update();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [store, controller]);

  // ----- wheel (non-passive) ----------------------------------------------------------------
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const screen = { x: e.clientX - rect.left, y: e.clientY - rect.top };
      const s = store.getState();
      const lineScale = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1;
      const dx = e.deltaX * lineScale;
      const dy = e.deltaY * lineScale;
      if (e.ctrlKey || e.metaKey || (isMouseWheel(e) && !e.shiftKey && !e.altKey)) {
        const factor = Math.exp(-dy * (e.ctrlKey && !isMouseWheel(e) ? 0.01 : 0.0015));
        controller.setView(zoomAt(s.view, s.viewport, screen, factor));
      } else if (e.shiftKey && dx === 0) {
        controller.setView(panBy(s.view, -dy, 0));
      } else {
        controller.setView(panBy(s.view, -dx, -dy));
      }
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [store, controller]);

  // ----- space = temporary hand ------------------------------------------------------------
  useEffect(() => {
    const typing = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable);
    };
    const down = (e: KeyboardEvent) => {
      if (e.code === 'Space' && !typing(e) && !e.repeat) {
        spaceDown.current = true;
        setCursor('grab');
        e.preventDefault();
      }
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === 'Space') {
        spaceDown.current = false;
        setCursor(controller.activeTool?.cursor ?? 'default');
      }
    };
    window.addEventListener('keydown', down);
    window.addEventListener('keyup', up);
    return () => {
      window.removeEventListener('keydown', down);
      window.removeEventListener('keyup', up);
    };
  }, [controller]);

  // ----- pointer ---------------------------------------------------------------------------
  const toPointer = (e: RPointerEvent | React.MouseEvent): CanvasPointer => {
    const rect = containerRef.current!.getBoundingClientRect();
    const screen = { x: e.clientX - rect.left, y: e.clientY - rect.top };
    const s = store.getState();
    return {
      screen,
      world: screenToWorld(s.view, s.viewport, screen),
      button: e.button,
      buttons: e.buttons,
      shift: e.shiftKey,
      alt: e.altKey,
      mod: e.ctrlKey || e.metaKey,
    };
  };

  /** The press is on a bar above the canvas, or in a box one of them opened. Such a press goes on to the page, which closes an open menu. */
  const onBar = (e: SyntheticEvent) => {
    const at = e.target as Element;
    return !containerRef.current?.contains(at) || !!at.closest('.k-tool-options, .k-selbar, .k-view-switch, .k-empty');
  };

  const onPointerDown = (e: RPointerEvent<HTMLDivElement>) => {
    if (onBar(e)) return;
    // Right click opens the context menu, except for tools that place curve points with it.
    if (e.button === 2 && !Controller.RIGHT_CLICK_TOOLS.has(toolId)) return;
    if (e.pointerType === 'pen') pen.current = 'down';
    if (e.pointerType !== 'touch') {
      if (gesture.current === 'tool') return; // a finger is still dragging
      gesture.current = 'none';
      fingers.current.clear();
      panLast.current = null;
      touchStart.current = null;
    }
    if (fingers.current.size === 0) finishesText.current = e.pointerType === 'touch' && isTextField(document.activeElement);
    if (finishesText.current) e.defaultPrevented = true; // for Radix only: without its end that tap would open the menu
    unselectField(e.target);
    containerRef.current?.focus({ preventScroll: true });
    (e.target as Element).setPointerCapture?.(e.pointerId);
    setFinger(e.pointerType === 'touch');
    if (e.pointerType === 'touch') {
      if (pen.current === 'down') return;
      if (fingers.current.size === 0) {
        gesture.current = 'wait';
        touchBefore.current = touchStart.current?.p.screen ?? null;
        touchStart.current = { p: toPointer(e), at: e.timeStamp };
      } else if (fingers.current.size === 1 && (gesture.current === 'wait' || gesture.current === 'pan')) {
        gesture.current = 'pinch';
        panLast.current = null;
        setPanning(true);
      } else return;
      fingers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
      return;
    }
    if (e.button === 1 || (e.button === 0 && spaceDown.current)) {
      e.preventDefault();
      panLast.current = { x: e.clientX, y: e.clientY };
      setPanning(true);
      return;
    }
    press(toPointer(e));
  };

  /** The active tool (or a pending pick, or a ruler) takes the press. */
  const press = (p: CanvasPointer) => {
    // SQ-11: a design start / end point pick takes the click (lib/pointPick.ts)
    if (p.button === 0 && store.getState().pointPick) {
      const r = snapPoint(toolCtx, p.world, { bypass: p.alt });
      showSnapHint(toolCtx, null);
      void finishPointPick(controller, r.p);
      return;
    }
    // CV-05: a drag out of a ruler makes a guide
    if (p.button === 0) {
      const g = startRulerDrag(toolCtx, p.screen, p.world);
      if (g) {
        guideDrag.current = g;
        return;
      }
    }
    tool.down?.(p);
    setCursor(tool.cursor);
  };

  /** The waiting finger is the tool's. */
  const startTouch = () => {
    if (finishesText.current) {
      gesture.current = 'none';
      return;
    }
    const p = touchStart.current!.p;
    gesture.current = 'tool';
    tool.move?.(p); // tools expect the pointer to arrive before it presses
    press(p);
  };

  const onPointerMove = (e: RPointerEvent<HTMLDivElement>) => {
    if (e.pointerType === 'touch') {
      const last = fingers.current.get(e.pointerId);
      if (!last || gesture.current === 'none') return;
      const now = { x: e.clientX, y: e.clientY };
      if (gesture.current === 'pinch') {
        const other = [...fingers.current].find(([id]) => id !== e.pointerId)?.[1];
        fingers.current.set(e.pointerId, now);
        if (!other) return;
        const rect = containerRef.current!.getBoundingClientRect();
        const local = (q: Point) => ({ x: q.x - rect.left, y: q.y - rect.top });
        const s = store.getState();
        controller.setView(pinchBy(s.view, s.viewport, [local(other), local(last)], [local(other), local(now)]));
        return;
      }
      if (gesture.current === 'wait') {
        if (Math.hypot(now.x - last.x, now.y - last.y) < TOUCH_SLOP_PX) return;
        if (pen.current === 'seen') {
          gesture.current = 'pan';
          panLast.current = last;
          setPanning(true);
        } else startTouch();
      }
    } else if (gesture.current !== 'none') return; // a pen hovers over a moving finger
    if (panLast.current) {
      const s = store.getState();
      controller.setView(panBy(s.view, e.clientX - panLast.current.x, e.clientY - panLast.current.y));
      panLast.current = { x: e.clientX, y: e.clientY };
      return;
    }
    const p = toPointer(e);
    controller.pointerWorld = p.world;
    if (guideDrag.current) {
      guideDrag.current = moveGuideDrag(toolCtx, guideDrag.current, p.world, p.screen, { alt: p.alt, shift: p.shift });
      return;
    }
    if (store.getState().pointPick) {
      showSnapHint(toolCtx, snapPoint(toolCtx, p.world, { bypass: p.alt }).hint);
      return;
    }
    tool.move?.(p);
    if (!spaceDown.current) setCursor(tool.cursor);
  };

  const onPointerUp = (e: RPointerEvent<HTMLDivElement>) => {
    (e.target as Element).releasePointerCapture?.(e.pointerId);
    if (e.pointerType === 'pen') pen.current = 'seen';
    if (e.pointerType === 'touch') {
      const was = gesture.current;
      if (!fingers.current.delete(e.pointerId)) return;
      if (!fingers.current.size) gesture.current = 'none';
      if (was === 'none') return;
      if (was === 'pinch') {
        if (!fingers.current.size) setPanning(false);
        return;
      }
      if (was === 'wait') {
        // The system took the touch, or it was a long press for the context menu: not a tap.
        if (e.type === 'pointercancel' || e.timeStamp - touchStart.current!.at > LONG_PRESS_MS) return;
        startTouch();
        gesture.current = 'none';
        if (finishesText.current) return;
      }
    } else if (gesture.current !== 'none') return;
    if (panLast.current) {
      panLast.current = null;
      setPanning(false);
      return;
    }
    if (guideDrag.current) {
      const g = guideDrag.current;
      guideDrag.current = null;
      void endGuideDrag(toolCtx, g);
      return;
    }
    if (e.button === 2 && !Controller.RIGHT_CLICK_TOOLS.has(toolId)) return;
    tool.up?.(toPointer(e));
    setCursor(tool.cursor);
  };

  const onPointerLeave = () => {
    controller.pointerWorld = null;
    tool.leave?.();
    if (toolId === 'select') void controller.setHover(null);
  };

  // ----- drag & drop files ----------------------------------------------------------------------
  const onDrop = async (e: React.DragEvent) => {
    e.preventDefault();
    setDropActive(false);
    const file = e.dataTransfer.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    const ext = extension(file.name);
    if (IMAGE_EXTS.includes(ext)) {
      // Tracing image or image → embroidery (D-36)
      if (controller.backdropSupported) {
        controller.openDialog({ kind: 'imageDrop', name: file.name, bytes });
        return;
      }
      if (controller.engine.features.autoDigitize) {
        openAutoDigitize(controller, { name: file.name, bytes }); // ui-fn (arrange/digitize)
      } else controller.toast('info', t('digitize.desktopOnly'));
      return;
    }
    const empty = (store.getState().design?.objects.length ?? 0) === 0;
    if (ext === 'kas' || empty) await controller.openPicked(file.name, bytes, null);
    else await controller.importPicked(file.name, bytes);
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    if (onBar(e)) return;
    const [a, b] = [touchBefore.current, touchStart.current];
    if (a && b && (Math.hypot(b.p.screen.x - a.x, b.p.screen.y - a.y) > DOUBLE_TAP_PX || e.timeStamp - b.at > LONG_PRESS_MS)) return;
    tool.doubleClick?.(toPointer(e));
  };

  const effectiveCursor = panning ? 'grabbing' : pointPick ? 'crosshair' : cursor;

  return (
    <CanvasContextMenu toPointer={(e) => toPointer(e).world}>
      <div
        ref={containerRef}
        className={`k-canvas${showRulers ? ' with-rulers' : ''}${dropActive ? ' drop-active' : ''}`}
        style={{ cursor: effectiveCursor }}
        tabIndex={0}
        role="application"
        aria-label={t('canvas.label')}
        onPointerDown={onPointerDown}
        // The press has focused the canvas already; after a tap the browser does it once more and would take the
        // focus from a box that opened meanwhile (a new comment closed at once).
        onMouseDown={(e) => {
          if (!onBar(e) && (e.target as Element).closest('button, input, select, textarea, [tabindex]') === containerRef.current) e.preventDefault();
        }}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        // An iPad can keep back the end of a tap that closes the keyboard: no pointerup, and this only with the next touch.
        // With that finger still counted every stroke was a pinch. (In WebKit a touch has the number of its pointer.)
        onTouchEnd={(e) => {
          for (const touch of Array.from(e.changedTouches)) fingers.current.delete(touch.identifier);
        }}
        onPointerLeave={onPointerLeave}
        onContextMenu={() => {
          if (gesture.current === 'wait') gesture.current = 'none'; // a long press, not a tap
        }}
        onDoubleClick={onDoubleClick}
        onDragOver={(e) => {
          if (e.dataTransfer.types.includes('Files')) {
            e.preventDefault();
            setDropActive(true);
          }
        }}
        onDragLeave={() => setDropActive(false)}
        onDrop={(e) => void onDrop(e)}
      >
        <CanvasBackground />
        <canvas ref={canvasRef} className="k-canvas-stitches" />
        <CanvasOverlay />
        {/* canvas comments: pins above the overlay, under the rulers and the canvas bars */}
        <CommentsLayer />
        {showRulers && <Rulers />}
        <ToolOptionsBar tool={tool} />
        <SelectionBar />
        <ViewModeSwitch />
        {/* ui-canvas (K1) */}
        <Minimap />
        <GuideEditor />
        <StackChooser />
        <TrueSizePanel />
        <EmptyState />
        {dropActive && <div className="k-drop-hint">{t('canvas.dropHint')}</div>}
      </div>
    </CanvasContextMenu>
  );
}

export { RULER_SIZE };
