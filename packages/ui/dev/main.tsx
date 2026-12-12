// Dev harness: the full editor on the in-memory mock engine.
// Query flags: ?web (web lite features), ?fresh (first-launch wizard), ?recovery (crash prompt),
// ?latency=20 (slow engine), ?demo (start with a sample design).
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { KasnakApp } from '../src';
import { createMockEngine } from '../src/testing/mockEngine';
import { buildDemoDesign } from './demo';
import '../src/styles/kasnak.css';

const q = new URLSearchParams(location.search);
const web = q.has('web');
const settings: Record<string, unknown> = q.has('fresh') ? {} : { 'ui.firstRunDone': true };
const engine = createMockEngine({
  platform: web ? 'web' : 'desktop',
  latencyMs: Number(q.get('latency') ?? 2),
  settings,
  design: q.has('demo') ? buildDemoDesign() : undefined,
  recovery: q.has('recovery')
    ? { savedAt: new Date(Date.now() - 5 * 60_000).toISOString(), name: 'Recovered demo', bytes: new TextEncoder().encode(JSON.stringify(buildDemoDesign())) }
    : null,
});
(window as unknown as { kasnakEngine: typeof engine }).kasnakEngine = engine;

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <KasnakApp engine={engine} />
  </StrictMode>,
);
