// The whole Kasnak editor. Hosts pass an EngineApi (desktop: Tauri IPC, web: WASM worker).

import { useEffect, useState } from 'react';
import { I18nextProvider, useTranslation } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import type { EngineApi } from '@kasnak/engine-api';
import { AppContext, useApp, useController } from './app/context';
import { useActions } from './app/useActions';
import { eventCombo, findAction } from './app/actions';
import { createI18n } from './i18n';
import { Controller } from './store/controller';
import { createAppStore, documentName, isDirty } from './store/store';
import { CanvasView } from './canvas/CanvasView';
import { TopBar } from './components/shell/TopBar';
import { ToolBar } from './components/shell/ToolBar';
import { StatusBar } from './components/shell/StatusBar';
import { SequencePanel } from './components/shell/SequencePanel';
import { SimulatorBar } from './components/shell/SimulatorBar';
import { BusyOverlay, Toasts } from './components/shell/Toasts';
import { PropertiesPanel } from './components/panels/PropertiesPanel';
import { AiPanel } from './components/ai/AiPanel';
import { DialogHost } from './components/dialogs/DialogHost';

export interface KasnakAppProps {
  engine: EngineApi;
}

export function KasnakApp({ engine }: KasnakAppProps) {
  const [ctx] = useState(() => {
    const store = createAppStore();
    const i18n = createI18n('en');
    const controller = new Controller(engine, store, i18n);
    return { store, i18n, controller, engine };
  });

  useEffect(() => {
    void ctx.controller.init();
    return () => ctx.controller.dispose();
  }, [ctx]);

  return (
    <I18nextProvider i18n={ctx.i18n}>
      <AppContext.Provider value={ctx}>
        <Tooltip.Provider delayDuration={350} skipDelayDuration={200}>
          <Shell />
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

/** Shortcuts that also work while typing in a field. */
const GLOBAL_WHILE_TYPING = new Set(['mod+s', 'mod+shift+s', 'mod+o', 'mod+n', 'mod+e', 'mod+k', 'mod+shift+e']);

function Shell() {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions();
  const theme = useApp((s) => s.theme);
  const language = useApp((s) => s.language);
  const aiOpen = useApp((s) => s.aiOpen);
  const title = useApp((s) => `${isDirty(s) ? '• ' : ''}${documentName(s, t('app.untitled'))} — Kasnak`);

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
  }, [language]);

  useEffect(() => {
    document.title = title;
  }, [title]);

  // unsaved changes guard when the page/window closes
  useEffect(() => {
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      if (isDirty(c.store.getState())) {
        e.preventDefault();
        e.returnValue = '';
      }
    };
    window.addEventListener('beforeunload', onBeforeUnload);
    return () => window.removeEventListener('beforeunload', onBeforeUnload);
  }, [c]);

  // keyboard shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = c.store.getState();
      if (e.defaultPrevented) return;
      const typing = isTypingTarget(e.target);
      const combo = eventCombo(e);
      if (s.dialog) {
        // Dialogs handle their own keys; still allow the palette toggle.
        if (combo === 'mod+k' && s.dialog.kind === 'commandPalette') {
          e.preventDefault();
          c.closeDialog();
        }
        return;
      }
      if (typing && !GLOBAL_WHILE_TYPING.has(combo)) return;
      const tool = c.activeTool;
      if (!typing && tool?.key?.(e)) {
        e.preventDefault();
        return;
      }
      if (e.key === 'Escape' && !typing) {
        if (s.toolPreview || s.dragTransform || s.dragAngle !== null) tool?.cancel();
        else if (s.simulator.open) c.store.setState({ simulator: { ...s.simulator, open: false, playing: false } });
        else if (s.tool !== 'select') c.setTool('select');
        else c.select([]);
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

  return (
    <div className={`kasnak-app${aiOpen && c.engine.ai ? ' ai-open' : ''}`} data-platform={c.engine.platform}>
      <TopBar />
      <ToolBar />
      <main className="k-main">
        <div className="k-canvas-wrap">
          <CanvasView />
          <SimulatorBar />
        </div>
        <SequencePanel />
      </main>
      <aside className="k-right" aria-label={t('props.title')}>
        <PropertiesPanel />
        {aiOpen && c.engine.ai && <AiPanel />}
      </aside>
      <StatusBar />
      <DialogHost />
      <Toasts />
      <BusyOverlay />
    </div>
  );
}
