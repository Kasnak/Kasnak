import { lazy, Suspense } from 'react';
import type { EngineApi } from '@kasnak/engine-api';
import { KasnakApp } from '@kasnak/ui';
import '@kasnak/ui/styles.css';

/** Engine test bench (`?bench`): exercises every EngineApi call without the full UI. */
const TestBench = lazy(() => import('./TestBench').then((m) => ({ default: m.TestBench })));
/** Personalisation mode (`?personalise`, LT-23): names on a ready design. */
const PersonaliseApp = lazy(() => import('./personalise/PersonaliseApp').then((m) => ({ default: m.PersonaliseApp })));

function hasParam(...names: string[]): boolean {
  try {
    const params = new URLSearchParams(window.location.search);
    return names.some((n) => params.has(n));
  } catch {
    return false;
  }
}

const wantsBench = () => hasParam('bench');
const wantsPersonalise = () => hasParam('personalise', 'personalize');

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
  if (wantsPersonalise()) {
    return (
      <Suspense fallback={null}>
        <PersonaliseApp engine={engine} />
      </Suspense>
    );
  }
  return <KasnakApp engine={engine} />;
}
