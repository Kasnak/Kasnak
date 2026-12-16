import { createRoot } from 'react-dom/client';
import { createWasmEngine, DESKTOP_APP_URL, type WasmEngineApi } from '@kasnak/engine-wasm';
import { App } from './App';
import { registerServiceWorker } from './pwa';
import { webUpdates } from './updates';
import { countVisit } from './visits';

declare global {
  interface Window {
    /** Dev builds only: the engine, for debugging from the console and browser tests. */
    __kasnak?: WasmEngineApi;
  }
}

function StartupError({ error }: { error: unknown }) {
  const message = error instanceof Error ? error.message : String(error);
  return (
    <div className="kasnak-boot" role="alert">
      <img src="./icons/icon.svg" alt="" />
      <p>
        <strong>Kasnak could not start.</strong>
      </p>
      <p>{message}</p>
      <p>
        Kasnak Web needs a current browser with WebAssembly and module workers (Chrome, Edge, Firefox 115+ or
        Safari 16+). You can also <a href={DESKTOP_APP_URL}>get the free desktop app</a>.
      </p>
      {import.meta.env.DEV && (
        <p>
          Dev hint: build the engine with <code>pnpm --filter @kasnak/engine-wasm build:wasm</code>.
        </p>
      )}
    </div>
  );
}

function InsecureAddress() {
  const href = window.location.href.replace(/^http:/, 'https:');
  return (
    <div className="kasnak-boot" role="alert">
      <img src="./icons/icon.svg" alt="" />
      <p>
        <strong>Kasnak needs a secure address.</strong>
      </p>
      <p>
        Open it here: <a href={href}>{href}</a>
      </p>
    </div>
  );
}

async function boot(): Promise<void> {
  const container = document.getElementById('root');
  if (!container) throw new Error('missing #root element');
  const root = createRoot(container);
  // Over plain http browsers leave out what Kasnak builds on: object ids, the offline copy, locks between tabs.
  if (!window.isSecureContext) {
    root.render(<InsecureAddress />);
    return;
  }
  let engine: WasmEngineApi | null = null;
  // Dev: when HMR re-runs this module, unmount and stop the old worker first.
  import.meta.hot?.dispose(() => {
    root.unmount();
    void engine?.dispose();
  });
  try {
    engine = await createWasmEngine({
      onRestart: (info) => {
        console.error(
          `[kasnak] engine restarted after a crash (crash ${info.crashes} in the last minute; document ${
            info.source ? `restored from ${info.source} state of ${info.savedAt}` : 'not restored'
          })`,
          info.error,
        );
      },
    });
    if (import.meta.env.DEV) {
      window.__kasnak = engine;
      console.info(`[kasnak] wasm engine ${engine.version} ready`);
    }
    engine.host.buildInfo = __KASNAK_BUILD__; // D-65
    if (import.meta.env.PROD) engine.host.updates = webUpdates(__KASNAK_BUILD__.version);
    root.render(<App engine={engine} />);
  } catch (error) {
    console.error('[kasnak] engine failed to start', error);
    root.render(<StartupError error={error} />);
  }
}

registerServiceWorker();
countVisit();
void boot();
