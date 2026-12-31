// The whole Kasnak editor. Hosts pass an EngineApi (desktop: Tauri IPC, web: WASM worker).

import { useEffect, useState } from 'react';
import { I18nextProvider, useTranslation } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import * as Direction from '@radix-ui/react-direction'; // D-116: menus open the mirrored way in Arabic and Hebrew
import type { EngineApi } from '@kasnak/engine-api';
import { AppContext, useApp, useController } from './app/context';
import { useActions } from './app/useActions';
import { eventCombo, findAction, tabCombos } from './app/actions';
import { watchBack } from './app/back'; // D-121: Android's Back
import { coarsePointer, useUiStyle, watchKeyboard, watchPhone } from './app/device'; // D-121: phones and tablets
import { createI18n, languageDir } from './i18n';
import { Controller } from './store/controller';
import { createAppStore, documentName, isDirty } from './store/store';
import { CanvasView } from './canvas/CanvasView';
import { TopBar } from './components/shell/TopBar';
import { ToolBar } from './components/shell/ToolBar';
import { StatusBar } from './components/shell/StatusBar';
import { SequencePanel } from './components/shell/SequencePanel';
import { PhoneSheetBar } from './components/shell/PhoneSheetBar';
import { TabBar } from './components/shell/TabBar';
import { TitleBar } from './components/shell/TitleBar'; // D-71
import { serializeClipboard } from './lib/clipboard';
import { SimEventCard, SimulatorPanel } from './components/shell/SimulatorPanel';
import { BusyOverlay, Toasts } from './components/shell/Toasts';
import { PropertiesPanel } from './components/panels/PropertiesPanel';
import { AiPanel } from './components/ai/AiPanel';
import { DialogHost } from './components/dialogs/DialogHost';
// ui-shell (K1/K2)
import { installShell } from './shell/install';
import { scheduleUpdateCheck } from './app/updates';
import { effectiveKeys } from './app/useActions';
import { HistoryPanel } from './components/shell/HistoryPanel';
import { HelpCard } from './components/shell/HelpCard';
import { CanvasLayers } from './components/shell/CanvasLayers';
// ui-library (K3): design library view + dialogs, import options, drag to insert
import { installLibrary, LibraryDialogHost, LibraryPane } from './library';
// ui-production (K3): production prefs, user charts, colourway fabric
import { installProduction } from './production/install';
// ui-lettering (K4): lettering prefs and scratch document
import { installLettering } from './lettering/install';
// ui-elements (K4): element drops and keys; the library and its functions open in the function panel (ui-elements (function panel))
import { installElements } from './elements';
// ui-fixes (owner report 2026-10-26): the function panel (over the canvas, attached to this
// panel), the hidden properties panel's strip, function triggers (link sources, envelope tool)
import { FunctionPanelHost, installFunctions, PropsStrip } from './functions';
// wave Z (D-66): issues on the canvas
import { IssuesCanvas } from './issues/IssuesCanvas';
// MA-15: crash logs, the crash screen and the "closed unexpectedly" notice
import { CrashBoundary, installCrash } from './crash';
import { useAppMenu } from './components/shell/appMenu';
// D-119: beginner lessons
import { installLessons, LessonCard } from './lessons';

export interface KasnakAppProps {
  engine: EngineApi;
}

/** The web page's own title, kept until there is a design: it is what search results and bookmarks show. */
const PAGE_TITLE = typeof document === 'undefined' ? '' : document.title;

export function KasnakApp({ engine }: KasnakAppProps) {
  const [ctx] = useState(() => {
    const store = createAppStore();
    const i18n = createI18n('en');
    const controller = new Controller(engine, store, i18n);
    return { store, i18n, controller, engine };
  });

  useEffect(() => {
    const stopPhone = watchPhone(ctx.store); // first: the start-up layout depends on it
    const stopKeyboard = watchKeyboard(() => ctx.store.setState({ hasKeyboard: false }));
    const stopBack = watchBack(ctx.controller);
    // ui-shell (K1/K2): preferences, per-tab view state, history tracking, density map.
    const uninstall = installShell(ctx.controller);
    // ui-library (K3): controller hooks (IO-07, IO-02), library prefs, drop on the canvas
    const uninstallLibrary = installLibrary(ctx.controller);
    // ui-production (K3): production prefs, user charts in pickers and engine, colourway fabric colour
    const uninstallProduction = installProduction(ctx.controller);
    // ui-lettering (K4): favourite / my fonts, roster export choices, per-tab letter selection, scratch document
    const uninstallLettering = installLettering(ctx.controller);
    // ui-elements (K4): my elements, keys, monogram styles; element drops on the canvas
    const uninstallElements = installElements(ctx.controller);
    // ui-fixes (owner report 2026-10-26)
    const uninstallFunctions = installFunctions(ctx.controller);
    // D-68: the quiet update check (desktop)
    const stopUpdateCheck = scheduleUpdateCheck(ctx.controller);
    // MA-15: UI errors to the crash log, the notice after a crash
    const uninstallCrash = installCrash(ctx.controller);
    // D-119: beginner lessons (saved progress, the first-start offer, the step checks)
    const uninstallLessons = installLessons(ctx.controller);
    void ctx.controller.init();
    return () => {
      stopPhone();
      stopKeyboard();
      stopBack();
      uninstallLessons();
      stopUpdateCheck();
      uninstallCrash();
      uninstallLibrary();
      uninstallProduction();
      uninstallLettering();
      uninstallElements();
      uninstallFunctions();
      uninstall();
      ctx.controller.dispose();
    };
  }, [ctx]);

  return (
    <I18nextProvider i18n={ctx.i18n}>
      <AppContext.Provider value={ctx}>
        <Tooltip.Provider delayDuration={350} skipDelayDuration={200}>
          <CrashBoundary controller={ctx.controller}>
            <Shell />
          </CrashBoundary>
        </Tooltip.Provider>
      </AppContext.Provider>
    </I18nextProvider>
  );
}

function isTypingTarget(el: EventTarget | null): boolean {
  const e = el as HTMLElement | null;
  if (!e || !e.tagName) return false;
  if (e.isContentEditable) return true;
  if (e.tagName === 'TEXTAREA' || e.tagName === 'SELECT') return true;
  if (e.tagName === 'INPUT') {
    const type = (e as HTMLInputElement).type;
    return !['checkbox', 'radio', 'range', 'button', 'color'].includes(type);
  }
  return false;
}

/** Actions whose shortcuts also work while typing in a field (their current keys, CU-03). */
const GLOBAL_WHILE_TYPING_ACTIONS = [
  'file.save',
  'file.saveAs',
  'file.open',
  'file.new',
  'file.export',
  'file.exportPng',
  'help.palette',
  'file.newTab',
  'file.closeTab',
  'view.nextTab',
  'view.prevTab',
  'help.context',
];

function Shell() {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions();
  // Desktop on macOS: the menus in the system menu bar.
  useAppMenu();
  const theme = useApp((s) => s.theme);
  const uiStyle = useUiStyle();
  const phone = useApp((s) => s.phone);
  const hasKeyboard = useApp((s) => s.hasKeyboard);
  const language = useApp((s) => s.language);
  const ready = useApp((s) => s.ready);
  const aiOpen = useApp((s) => s.aiOpen);
  const propsCollapsed = useApp((s) => s.propsCollapsed);
  const historyOpen = useApp((s) => s.historyOpen);
  const uiScale = useApp((s) => s.uiScale);
  const touchMode = useApp((s) => s.touchMode);
  const title = useApp((s) => {
    const name = documentName(s, t('app.untitled'));
    if (c.engine.platform === 'web' && !isDirty(s) && name === t('app.untitled')) return PAGE_TITLE;
    return `${isDirty(s) ? '• ' : ''}${name} — Kasnak`;
  });

  // theme: follow the system unless the user picked one
  useEffect(() => {
    const root = document.documentElement;
    const mq = typeof window.matchMedia === 'function' ? window.matchMedia('(prefers-color-scheme: dark)') : null;
    const apply = () => {
      const dark = theme === 'dark' || (theme === 'system' && !!mq?.matches);
      root.dataset.theme = dark ? 'dark' : 'light';
      root.style.colorScheme = dark ? 'dark' : 'light';
    };
    apply();
    mq?.addEventListener?.('change', apply);
    return () => mq?.removeEventListener?.('change', apply);
  }, [theme]);

  useEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dir = languageDir(language); // D-116: Arabic and Hebrew mirror the interface
  }, [language]);

  // D-69: the interface style's tokens apply to portals (menus, dialogs, tooltips) too.
  useEffect(() => {
    document.documentElement.dataset.uiStyle = uiStyle;
    if (phone) document.documentElement.dataset.phone = phone;
    else delete document.documentElement.dataset.phone;
  }, [uiStyle, phone]);

  // UI scale and large-touch mode (CU-09): a CSS variable / attribute on the root, so dialogs,
  // menus and tooltips (portals outside the app element) follow too. The canvas is not scaled.
  useEffect(() => {
    const root = document.documentElement;
    if (uiScale !== 1) root.style.setProperty('--k-ui-scale', String(uiScale));
    else root.style.removeProperty('--k-ui-scale');
    if (touchMode) root.dataset.kTouch = '';
    else delete root.dataset.kTouch;
    root.toggleAttribute('data-k-finger', coarsePointer());
    root.toggleAttribute('data-k-no-keys', !hasKeyboard);
    return () => {
      root.style.removeProperty('--k-ui-scale');
      delete root.dataset.kTouch;
    };
  }, [uiScale, touchMode, hasKeyboard]);

  useEffect(() => {
    document.title = title;
  }, [title]);

  // unsaved changes guard when the page/window closes (any tab; also the desktop close probe)
  useEffect(() => {
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      if (c.anyDirty() && !c.reloading) {
        e.preventDefault();
        e.returnValue = '';
      }
    };
    window.addEventListener('beforeunload', onBeforeUnload);
    return () => window.removeEventListener('beforeunload', onBeforeUnload);
  }, [c]);

  // Phones (D-121): the properties open when a field in them asks for the focus (new text, the font
  // picker); selecting something keeps the canvas free. The sew-out needs the canvas: the sheets close.
  useEffect(
    () =>
      c.store.subscribe((s, prev) => {
        if (s.phone && s.focusField && s.focusField !== prev.focusField) c.store.setState({ propsCollapsed: false, sequenceOpen: false });
        if (s.phone && s.simulator.open && !prev.simulator.open) c.store.setState({ propsCollapsed: true, sequenceOpen: false });
      }),
    [c],
  );

  // keyboard shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = c.store.getState();
      if (e.defaultPrevented) return;
      const typing = isTypingTarget(e.target);
      const combo = eventCombo(e);
      if (s.dialog) {
        // Dialogs handle their own keys; still allow the palette toggle.
        if (s.dialog.kind === 'commandPalette' && effectiveKeys(c, 'help.palette').includes(combo)) {
          e.preventDefault();
          c.closeDialog();
        }
        return;
      }
      if (typing && !GLOBAL_WHILE_TYPING_ACTIONS.some((id) => effectiveKeys(c, id).includes(combo))) return;
      const tool = c.activeTool;
      // Simulator keys (D-41): Space play/pause, ←/→ ±1 (Shift ±10, Ctrl ±100), ↑/↓ object
      // (Shift: colour), Home / End.
      if (s.simulator.open && !typing && !s.dialog) {
        const step = e.ctrlKey || e.metaKey ? 100 : e.shiftKey ? 10 : 1;
        const handled = (() => {
          switch (e.key) {
            case ' ':
              if ((e.target as HTMLElement | null)?.tagName === 'BUTTON') return false;
              c.simTogglePlay();
              return true;
            case 'ArrowLeft':
              c.simStep(-step);
              return true;
            case 'ArrowRight':
              c.simStep(step);
              return true;
            case 'ArrowUp':
              if (e.shiftKey) c.simJumpColor(-1);
              else c.simJumpObject(-1);
              return true;
            case 'ArrowDown':
              if (e.shiftKey) c.simJumpColor(1);
              else c.simJumpObject(1);
              return true;
            case 'Home':
              c.simSeek(0);
              return true;
            case 'End':
              c.simSeek(Number.MAX_SAFE_INTEGER);
              return true;
            default:
              return false;
          }
        })();
        if (handled) {
          e.preventDefault();
          return;
        }
      }
      // Keyboard creation (UX F6): Enter on the focused canvas places the tool's default object.
      if (
        !typing &&
        e.key === 'Enter' &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        (e.target as HTMLElement | null)?.classList?.contains('k-canvas') &&
        Controller.PLACE_TOOLS.has(s.tool) &&
        !s.toolPreview
      ) {
        e.preventDefault();
        c.placeAtCenter();
        return;
      }
      if (!typing && tool?.key?.(e)) {
        e.preventDefault();
        return;
      }
      // Copy / cut / paste: the app clipboard now; the browser's copy / paste event that follows
      // carries the system clipboard (other Kasnak windows) without a permission prompt.
      // (keys follow custom shortcuts, CU-03; the browser's copy / paste events only come with Ctrl/⌘)
      const isCopy = effectiveKeys(c, 'edit.copy').includes(combo);
      if (!typing && (isCopy || effectiveKeys(c, 'edit.cut').includes(combo))) {
        if (s.selection.length) c.pendingSystemCopy = isCopy ? c.copySelection() : c.cutSelection();
        return;
      }
      const isPaste = effectiveKeys(c, 'edit.paste').includes(combo);
      if (!typing && (isPaste || effectiveKeys(c, 'edit.pasteInPlace').includes(combo))) {
        c.armPaste(isPaste ? 'auto' : 'inPlace');
        return;
      }
      // Ctrl+1…8 = tab, Ctrl+9 = last tab (Alt on the web, UX F9)
      const gotoMod = tabCombos(c.engine.platform === 'web').goto;
      if (c.tabsSupported && combo.startsWith(gotoMod + '+') && /^[1-9]$/.test(combo.slice(gotoMod.length + 1))) {
        e.preventDefault();
        void c.activateIndex(Number(combo.slice(gotoMod.length + 1)) - 1);
        return;
      }
      if (e.key === 'Escape' && !typing) {
        if (s.toolPreview || s.dragTransform || s.dragAngle !== null) tool?.cancel();
        else if (s.trueSizeOpen) c.store.setState({ trueSizeOpen: false });
        else if (s.simulator.open) c.openSimulator(false);
        else if (s.tool !== 'select') c.setTool('select');
        else {
          c.select([]);
          if (c.store.getState() === s) return; // nothing to close: Android's Back leaves the app
        }
        e.preventDefault();
        return;
      }
      const action = findAction(actions, combo);
      if (!action) return;
      if (action.enabled && !action.enabled(s)) {
        e.preventDefault();
        return;
      }
      e.preventDefault();
      action.run();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [c, actions]);

  // System clipboard (D-39): objects travel as text between Kasnak windows and instances.
  useEffect(() => {
    const inField = (e: Event) => isTypingTarget(e.target) || isTypingTarget(document.activeElement);
    const onCopy = (e: ClipboardEvent) => {
      if (inField(e)) return;
      // From the menu bar (macOS) no key went first: take the selection now.
      const data =
        c.pendingSystemCopy ??
        (c.store.getState().selection.length ? (e.type === 'cut' ? c.cutSelection() : c.copySelection()) : null);
      c.pendingSystemCopy = null;
      if (!data || !e.clipboardData) return;
      e.clipboardData.setData('text/plain', serializeClipboard(data));
      e.preventDefault();
    };
    const onPaste = (e: ClipboardEvent) => {
      if (inField(e) || c.store.getState().dialog) return;
      e.preventDefault();
      void c.pasteFromEvent(e.clipboardData?.getData('text/plain') ?? null);
    };
    document.addEventListener('copy', onCopy);
    document.addEventListener('cut', onCopy);
    document.addEventListener('paste', onPaste);
    return () => {
      document.removeEventListener('copy', onCopy);
      document.removeEventListener('cut', onCopy);
      document.removeEventListener('paste', onPaste);
    };
  }, [c]);

  return (
    <Direction.Provider dir={languageDir(language)}>
    <div
      className={`kasnak-app${aiOpen && c.engine.ai ? ' ai-open' : ''}${propsCollapsed ? ' k-props-collapsed' : ''}`}
      data-platform={c.engine.platform}
      data-ui-style={uiStyle}
      data-phone={phone ?? undefined}
      data-ui-scale={uiScale !== 1 ? uiScale : undefined}
      data-touch={touchMode ? '' : undefined}
      aria-busy={!ready || undefined}
      data-titlebar={c.root.host.window ? '' : undefined}
    >
      {/* D-71: desktop on Windows: Kasnak's own title bar holds the tabs */}
      <TitleBar />
      <TopBar />
      <ToolBar />
      <main className="k-main">
        {!c.root.host.window && <TabBar />}
        {/* ui-library (K3): the design library (side or full view, desktop) */}
        <LibraryPane />
        <div className="k-canvas-wrap">
          <CanvasView />
          {/* ui-shell (K1/K2): density map + outlines layers, context help card */}
          <CanvasLayers />
          {/* wave Z (D-66): issues lit / gone through on the canvas, connect-gaps preview */}
          <IssuesCanvas />
          <HelpCard />
          <SimEventCard />
          {/* D-119: the lesson card, beside the properties panel */}
          <LessonCard />
        </div>
        <SimulatorPanel />
        <SequencePanel />
      </main>
      <aside className={`k-right${propsCollapsed ? ' collapsed' : ''}`} aria-label={t('props.title')}>
        {/* ui-fixes (owner report 2026-10-26): the strip of the hidden panel, the function panel */}
        <PropsStrip />
        <FunctionPanelHost />
        <PropertiesPanel />
        {historyOpen && <HistoryPanel />}
        {aiOpen && c.engine.ai && <AiPanel />}
      </aside>
      {phone === 'portrait' && <PhoneSheetBar />}
      <StatusBar />
      <DialogHost />
      {/* ui-library (K3) */}
      <LibraryDialogHost />
      <Toasts />
      <BusyOverlay />
    </div>
    </Direction.Provider>
  );
}
