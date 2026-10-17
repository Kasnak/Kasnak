import { lazy, Suspense } from 'react';
import type { EngineApi } from '@kasnak/engine-api';
import { KasnakApp } from '@kasnak/ui';
import '@kasnak/ui/styles.css';

/** Engine test bench (`?bench`): exercises every EngineApi call without the full UI. */
const TestBench = lazy(() => import('./TestBench').then((m) => ({ default: m.TestBench })));

function wantsBench(): boolean {
  try {
    return new URLSearchParams(window.location.search).has('bench');
  } catch {
    return false;
  }
}

/**
 * Kasnak Web: the shared editor UI on the WASM engine. Document changes made outside the UI
 * (WebMCP tool calls, the document restored after an engine crash) reach it through
 * `engine.onDocumentChanged`; it resyncs in place and tells the user.
 */
export function App({ engine }: { engine: EngineApi }) {
  if (wantsBench()) {
    return (
      <Suspense fallback={null}>
        <TestBench engine={engine} />
      </Suspense>
    );
  }
  return <KasnakApp engine={engine} />;
}
