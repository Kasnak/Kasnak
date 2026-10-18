// ui-production (K3) runtime glue, installed by <KasnakApp/> next to the shell (callable from
// tests): loads the stored preferences, keeps the user's charts in every chart picker and in the
// engine, keeps the viewed colourway valid and the shown fabric colour in step with the design /
// colourway, and reloads after a library backup restore (LB-09).

import type { ThreadChart } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { onLibraryRestored } from '../library/backup';
import { mergeCharts, pushUserCharts } from './charts';
import { effectiveFabric } from './colorways';
import {
  PROD_SETTINGS,
  sanitizeCharts,
  sanitizeExportSets,
  sanitizeHistory,
  sanitizeNeedleLoads,
  sanitizeNewDefaults,
  sanitizeReportSettings,
  sanitizeUsagePrefs,
} from './state';

/** Read every production preference from the host into the store. */
export async function loadProductionPrefs(c: Controller): Promise<void> {
  const host = c.root.host;
  const load = async (key: string): Promise<unknown> => {
    try {
      return await host.loadSetting<unknown>(key);
    } catch {
      return null;
    }
  };
  const [charts, report, sets, loads, defaults, history, usage] = await Promise.all([
    load(PROD_SETTINGS.userCharts),
    load(PROD_SETTINGS.report),
    load(PROD_SETTINGS.exportSets),
    load(PROD_SETTINGS.needleLoads),
    load(PROD_SETTINGS.newDefaults),
    load(PROD_SETTINGS.history),
    load(PROD_SETTINGS.usage),
  ]);
  const s = c.store.getState();
  c.store.setState({
    production: {
      ...s.production,
      loaded: true,
      userCharts: sanitizeCharts(charts),
      report: sanitizeReportSettings(report),
      exportSets: sanitizeExportSets(sets),
      needleLoads: sanitizeNeedleLoads(loads),
      newDefaults: sanitizeNewDefaults(defaults),
      history: sanitizeHistory(history),
      usagePrefs: sanitizeUsagePrefs(usage),
    },
  });
  await pushUserCharts(c);
}

export function installProduction(c: Controller): () => void {
  const store = c.store;
  let engineCharts: ThreadChart[] = store.getState().charts;
  let merged: ThreadChart[] | null = null;
  const pushed = new WeakSet<object>();

  const syncCharts = () => {
    const s = store.getState();
    if (s.charts !== merged) engineCharts = s.charts;
    const next = mergeCharts(engineCharts, s.production.userCharts);
    const same = next.length === s.charts.length && next.every((ch, i) => ch === s.charts[i]);
    merged = same ? s.charts : next;
    if (!same) store.setState({ charts: next });
  };

  const syncFabric = () => {
    const s = store.getState();
    const f = effectiveFabric(s);
    if (f !== s.fabricColor) store.setState({ fabricColor: f });
  };

  const syncColorway = () => {
    const s = store.getState();
    const i = s.productionDoc.colorway;
    if (i !== null && !(s.design?.colorways && i < s.design.colorways.length)) {
      store.setState({ productionDoc: { ...s.productionDoc, colorway: null } });
      c.refreshPattern();
    }
  };

  const unsub = store.subscribe((s, prev) => {
    if (s.charts !== prev.charts || s.production.userCharts !== prev.production.userCharts) syncCharts();
    if (s.design !== prev.design && s.ready) syncColorway();
    if (s.design !== prev.design || s.productionDoc !== prev.productionDoc || s.fabricDefault !== prev.fabricDefault || s.fabricColor !== prev.fabricColor) syncFabric();
    if (s.activeTab !== prev.activeTab && !pushed.has(c.engine)) {
      pushed.add(c.engine);
      void pushUserCharts(c);
    }
  });
  const unRestore = onLibraryRestored(c, (keys) => {
    if (keys.some((k) => (Object.values(PROD_SETTINGS) as string[]).includes(k))) void loadProductionPrefs(c);
  });
  if (!store.getState().production.loaded) void loadProductionPrefs(c);
  syncCharts();
  syncFabric();
  return () => {
    unsub();
    unRestore();
  };
}
