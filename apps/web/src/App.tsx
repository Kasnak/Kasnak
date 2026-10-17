import { lazy, Suspense, useEffect, useMemo, useState } from 'react';
import type { EngineApi } from '@kasnak/engine-api';
import type { RestartInfo } from '@kasnak/engine-wasm';
import { KasnakApp } from '@kasnak/ui';
import '@kasnak/ui/styles.css';
import { RestartNotice } from './RestartNotice';
import { engineAfterRestart, type RestartChannel } from './restart';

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
 * Kasnak Web: the shared editor UI on the WASM engine. After an engine crash the engine
 * adapter restarts the worker and restores the document; the UI is then remounted (its store
 * would still show the pre-crash state and history) and a notice tells the user what happened.
 */
export function App({ engine, restarts }: { engine: EngineApi; restarts: RestartChannel }) {
  const [generation, setGeneration] = useState(0);
  const [notice, setNotice] = useState<RestartInfo | null>(null);

  useEffect(
    () =>
      restarts.subscribe((info) => {
        setNotice(info);
        setGeneration((g) => g + 1);
      }),
    [restarts],
  );

  const appEngine = useMemo(() => (generation === 0 ? engine : engineAfterRestart(engine)), [engine, generation]);

  return (
    <>
      {wantsBench() ? (
        <Suspense fallback={null}>
          <TestBench key={generation} engine={appEngine} />
        </Suspense>
      ) : (
        <KasnakApp key={generation} engine={appEngine} />
      )}
      {notice && <RestartNotice info={notice} host={engine.host} onDismiss={() => setNotice(null)} />}
    </>
  );
}
