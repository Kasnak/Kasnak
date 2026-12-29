import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { KasnakApp } from '@kasnak/ui';
import '@kasnak/ui/styles.css';
import type { EngineApi } from '@kasnak/engine-api';
import { createDesktopEngine } from './engine';

// The Rust side owns the documents (tabs); attach to the active one (survives page reloads).
const engine = await createDesktopEngine();

/** Dev builds: prove the IPC round trip at startup (also logged by the Rust side). */
async function devSelfCheck(api: EngineApi): Promise<void> {
  try {
    const [state, stats, pattern] = await Promise.all([api.state(), api.stats(), api.pattern()]);
    console.info('[kasnak] engine ready', {
      revision: state.revision,
      stitches: stats.stitch_count,
      patternBytes: pattern.buffer.byteLength,
    });
  } catch (error) {
    console.error('[kasnak] engine self-check failed', error);
  }
}

/** Keep the WebView's own context menu (Reload, Print…) out of the app, except in text fields. */
function suppressNativeContextMenu(): void {
  document.addEventListener('contextmenu', (event) => {
    const target = event.target as HTMLElement | null;
    const editable = target?.closest('input, textarea, [contenteditable="true"]');
    if (!editable) event.preventDefault();
  });
}

if (import.meta.env.DEV) {
  void devSelfCheck(engine);
} else {
  suppressNativeContextMenu();
}

if (/iPhone/.test(navigator.userAgent)) {
  const sideways = window.matchMedia('(orientation: landscape)');
  const hide = () => void invoke('hide_status_bar', { hide: sideways.matches });
  sideways.addEventListener('change', hide);
  hide();
}

const root = document.getElementById('root');
if (!root) throw new Error('missing #root element');
createRoot(root).render(<KasnakApp engine={engine} />);
